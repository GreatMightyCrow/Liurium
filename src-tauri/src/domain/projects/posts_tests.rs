use std::fs;

use super::posts::{
    About, Change, ChangeKind, MAX_POST_BYTES, MAX_POSTS, Part, PostAuthor, PostError, PostKind,
    Writer,
};
use super::tasks::{Priority, TaskError, TaskFields};
use super::*;
use crate::storage::db;
use crate::test_support::{junction, temp_dir};

const ME: Writer<'static> = Writer::User("my-key");
const CODEX: Writer<'static> = Writer::Agent("Codex");

fn app(dir: &Path) -> Connection {
    db::open_app(&dir.join("app"))
        .expect("app database")
        .connection
}

fn fresh(dir: &Path, app: &Connection) -> Project {
    let folder = dir.join("Work");
    fs::create_dir(&folder).expect("folder");
    add(app, &folder).expect("added")
}

fn task(project: &Project, title: &str) -> String {
    let fields = TaskFields {
        title: title.to_owned(),
        description: String::new(),
        priority: Priority::None,
        due: None,
        tags: Vec::new(),
        notes: Vec::new(),
    };
    project.add_task("todo", fields).expect("task")
}

fn say(project: &Project, writer: Writer<'_>, text: &str) -> i64 {
    project
        .write_post(writer, PostKind::Comment, text, None)
        .expect("post")
        .id
}

fn texts(project: &Project, part: Part, about: About<'_>, most: usize) -> (Vec<String>, bool) {
    let (posts, more) = project.posts(part, about, most, None).expect("posts");
    (posts.into_iter().map(|post| post.text).collect(), more)
}

fn added(subject: &str) -> Change {
    Change {
        what: ChangeKind::Added,
        task: None,
        subject: subject.to_owned(),
        target: None,
        kept: None,
    }
}

#[test]
fn posts_come_back_as_they_were_written() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let limiter = task(&project, "Rate limiter");

    let review = project
        .write_post(
            CODEX,
            PostKind::Review,
            " Two points:\n1. a\t2. b ",
            Some(&limiter),
        )
        .expect("review");
    assert_eq!(review.text, "Two points:\n1. a\t2. b");
    assert_eq!(review.author, PostAuthor::Agent);
    assert_eq!(review.writer, "Codex");
    assert_eq!(review.task.as_ref().expect("task").title, "Rate limiter");
    let mine = project
        .write_post(ME, PostKind::Comment, "Thanks", None)
        .expect("comment");
    assert!(mine.id > review.id);

    let (posts, more) = project
        .posts(Part::Newest, About::Anything, 10, Some("my-key"))
        .expect("posts");
    assert_eq!(posts, [review.clone(), mine]);
    assert!(!more);

    // Renamed and even deleted for good, the post still says what it was about.
    project.trash_task(&limiter).expect("trashed");
    project.delete_task(&limiter).expect("deleted");
    let (posts, _) = project
        .posts(Part::Newest, About::Task(&limiter), 10, None)
        .expect("posts");
    assert_eq!(posts, [review]);
}

#[test]
fn only_a_post_with_this_computers_key_is_the_users() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    say(&project, ME, "mine");
    say(&project, Writer::User("another-key"), "planted");
    say(&project, Writer::Agent("You"), "an agent");
    let authors = |key| -> Vec<PostAuthor> {
        let (posts, _) = project
            .posts(Part::Newest, About::Anything, 10, key)
            .expect("posts");
        posts.into_iter().map(|post| post.author).collect()
    };
    assert_eq!(
        authors(Some("my-key")),
        [PostAuthor::You, PostAuthor::OtherUser, PostAuthor::Agent]
    );
    // The user has not written here on this computer yet.
    assert_eq!(
        authors(None),
        [
            PostAuthor::OtherUser,
            PostAuthor::OtherUser,
            PostAuthor::Agent
        ]
    );
}

#[test]
fn the_key_is_made_once_per_project_and_stays_out_of_the_folder() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    assert_eq!(user_key(&app, &project.id, false).expect("none"), None);
    let key = user_key(&app, &project.id, true).expect("made");
    assert!(key.is_some());
    assert_eq!(user_key(&app, &project.id, true).expect("known"), key);
    assert_eq!(user_key(&app, &project.id, false).expect("known"), key);
    assert!(matches!(
        user_key(&app, "nope", true),
        Err(ProjectError::Unknown)
    ));
}

#[test]
fn posts_outside_the_rules_are_refused() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let long = "x".repeat(MAX_POST_BYTES + 1);
    for text in ["", " \n ", "bell\u{7}", "nul\0", &long] {
        let refused = project.write_post(CODEX, PostKind::Comment, text, None);
        assert!(matches!(refused, Err(PostError::Invalid)), "{refused:?}");
    }
    let refused = project.write_post(CODEX, PostKind::Comment, "x", Some("nope"));
    assert!(matches!(refused, Err(PostError::NoTask)), "{refused:?}");
    assert_eq!(
        texts(&project, Part::Newest, About::Anything, 10).0.len(),
        0
    );
    say(&project, CODEX, &"x".repeat(MAX_POST_BYTES));
}

#[test]
fn posts_are_read_in_parts_from_either_side() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let ids: Vec<i64> = (0..5)
        .map(|number| say(&project, CODEX, &number.to_string()))
        .collect();
    let read = |part, most| texts(&project, part, About::Anything, most);
    let want = |texts: &[&str], more| (texts.iter().map(|&text| text.to_owned()).collect(), more);

    assert_eq!(read(Part::Newest, 2), want(&["3", "4"], true));
    assert_eq!(read(Part::Before(ids[3]), 2), want(&["1", "2"], true));
    assert_eq!(read(Part::Before(ids[1]), 2), want(&["0"], false));
    assert_eq!(read(Part::After(ids[0]), 2), want(&["1", "2"], true));
    assert_eq!(read(Part::After(ids[2]), 2), want(&["3", "4"], false));
    assert_eq!(read(Part::After(ids[4]), 2), want(&[], false));
}

#[test]
fn agents_stop_at_the_limit_and_the_user_does_not() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    project
        .connection()
        .execute(
            "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
             INSERT INTO posts (at_ms, writer, kind, text) SELECT i, 'Codex', 'comment', 'x' FROM n",
            [MAX_POSTS - 1],
        )
        .expect("filled");
    say(&project, CODEX, "the last");
    let refused = project.write_post(CODEX, PostKind::Comment, "one more", None);
    assert!(matches!(refused, Err(PostError::Full)), "{refused:?}");
    say(&project, ME, "still here");
}

#[test]
fn an_agents_change_and_its_line_are_kept_together() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let done: Result<(), TaskError> = project.by_agent("Codex", |project| {
        let id = task(project, "Kept");
        project.move_task(&id, "doing", 0)?;
        Ok(((), added("Kept")))
    });
    done.expect("kept");

    let failed: Result<(), TaskError> = project.by_agent("Codex", |project| {
        task(project, "Lost");
        project.move_task("nope", "doing", 0)?;
        Ok(((), added("Lost")))
    });
    assert!(matches!(failed, Err(TaskError::NotFound)), "{failed:?}");

    let board = project.task_board().expect("board");
    let titles: Vec<&str> = board
        .columns
        .iter()
        .flat_map(|column| &column.tasks)
        .map(|task| task.title.as_str())
        .collect();
    assert_eq!(titles, ["Kept"]);
    let changes = project.agent_changes(About::Anything, 10).expect("changes");
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].agent, "Codex");
    assert_eq!(changes[0].what, ChangeKind::Added);
    assert_eq!(changes[0].subject, "Kept");
    assert!(changes[0].at_ms > 0);
}

#[test]
fn the_list_of_changes_keeps_the_newest_thousand() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    project
        .connection()
        .execute_batch(
            "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1000)
             INSERT INTO agent_changes (at_ms, agent, what, subject)
             SELECT i, 'Codex', 'added', 'old ' || i FROM n;
             UPDATE agent_changes SET what = 'exploded' WHERE id = 1000;",
        )
        .expect("filled");
    project
        .by_agent("Codex", |_| Ok(((), added("new"))))
        .expect("change");
    let changes = project
        .agent_changes(About::Anything, 2000)
        .expect("changes");
    assert_eq!(changes[0].subject, "new");
    // A word this version does not know is left out.
    assert_eq!(changes[1].subject, "old 999");
    assert_eq!(changes.last().expect("oldest").subject, "old 2");
}

#[test]
fn the_copy_before_an_agent_opens_and_ten_of_them_stay() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    task(&project, "Before");
    let backups = project.root.path().join(".liurium/backups");
    fs::create_dir_all(&backups).expect("folder");
    let others = [
        "project-v1-20200101T000000Z.db",
        "project-agents-mine.db",
        "agents.db",
    ];
    for name in others {
        fs::write(backups.join(name), "mine").expect("file");
    }
    for day in 10..22 {
        let name = format!("project-agents-202001{day}T000000Z.db");
        fs::write(backups.join(name), "old").expect("file");
    }

    project.copy_before_agent().expect("copied");
    let mut names: Vec<String> = fs::read_dir(&backups)
        .expect("folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .into_string()
                .expect("name")
        })
        .filter(|name| !others.contains(&name.as_str()))
        .collect();
    names.sort();
    assert_eq!(names.len(), 10);
    assert_eq!(names[0], "project-agents-20200113T000000Z.db");
    for name in others {
        assert!(backups.join(name).exists(), "{name}");
    }

    let newest = backups.join(names.last().expect("newest"));
    let copy = db::open(&newest, Kind::Project, OpenMode::Existing).expect("opens");
    let title: String = copy
        .query_row("SELECT title FROM tasks", [], |row| row.get(0))
        .expect("task");
    assert_eq!(title, "Before");
}

#[test]
fn a_backups_folder_that_leads_elsewhere_is_not_followed() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let elsewhere = dir.path().join("Elsewhere");
    fs::create_dir(&elsewhere).expect("folder");
    let planted = elsewhere.join("project-agents-20200101T000000Z.db");
    fs::write(&planted, "x").expect("file");
    junction(&project.root.path().join(".liurium/backups"), &elsewhere);

    assert!(project.copy_before_agent().is_err());
    assert_eq!(fs::read_dir(&elsewhere).expect("folder").count(), 1);
}

fn about(project: &Project, writer: Writer<'_>, text: &str, task: &str) {
    project
        .write_post(writer, PostKind::Comment, text, Some(task))
        .expect("post");
}

fn line(project: &Project, agent: &str, what: ChangeKind, task: &str) {
    let change = Change {
        what,
        task: Some(task.to_owned()),
        subject: "As it was called".to_owned(),
        target: None,
        kept: None,
    };
    project
        .by_agent(agent, |_| Ok(((), change)))
        .expect("change");
}

/// Gives every post and change a time of its own: the order they were written in here.
fn at(project: &Project, table: &str, times: &[i64]) {
    for (id, time) in (1_i64..).zip(times) {
        project
            .connection()
            .execute(
                &format!("UPDATE {table} SET at_ms = ?2 WHERE id = ?1"),
                [id, *time],
            )
            .expect("time");
    }
}

#[test]
fn a_task_has_a_thread_once_it_is_written_about_or_taken() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let [limiter, refresh, quiet] =
        ["Rate limiter", "Token refresh", "Quiet"].map(|title| task(&project, title));
    assert!(project.threads(10).expect("threads").is_empty());

    say(&project, ME, "Two things for today");
    about(&project, CODEX, "A review", &limiter);
    about(&project, ME, "Thanks", &limiter);
    about(&project, Writer::Agent("Claude Code"), "Fixed", &limiter);
    about(&project, CODEX, "Good", &limiter);
    at(&project, "posts", &[10, 20, 30, 40, 50]);
    line(&project, "Claude Code", ChangeKind::Added, &quiet);
    line(&project, "Claude Code", ChangeKind::Took, &refresh);
    line(&project, "Codex", ChangeKind::Moved, &refresh);
    line(&project, "Claude Code", ChangeKind::Took, &limiter);
    at(&project, "agent_changes", &[5, 60, 70, 15]);

    let threads = project.threads(10).expect("threads");
    assert_eq!(threads.len(), 2, "only added is no thread");
    let [first, second] = [&threads[0], &threads[1]];
    assert_eq!(first.task.title, "Token refresh");
    assert_eq!(first.column.as_deref(), Some("To do"));
    // Moving a task is not taking part in its thread.
    assert_eq!(first.agents, ["Claude Code"]);
    assert_eq!((first.posts, first.started_ms, first.last_ms), (0, 60, 70));
    assert_eq!(second.task.title, "Rate limiter");
    assert_eq!(second.agents, ["Claude Code", "Codex"]);
    assert_eq!(
        (second.posts, second.started_ms, second.last_ms),
        (4, 15, 50)
    );
    assert_eq!(project.threads(1).expect("threads"), threads[..1]);
}

#[test]
fn a_thread_outlives_its_task() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let [written, taken] = ["Written about", "Taken"].map(|title| task(&project, title));
    about(&project, CODEX, "x", &written);
    line(&project, "Codex", ChangeKind::Took, &taken);
    let state = || -> Vec<(String, bool, bool)> {
        let mut threads = project.threads(10).expect("threads");
        threads.sort_by_key(|one| one.task.id != written);
        threads
            .into_iter()
            .map(|one| (one.task.title, one.column.is_some(), one.in_trash))
            .collect()
    };
    let named = |title: &str, column, trash| (title.to_owned(), column, trash);
    for id in [&written, &taken] {
        project.trash_task(id).expect("trashed");
    }
    assert_eq!(
        state(),
        [
            named("Written about", true, true),
            named("Taken", true, true)
        ]
    );
    for id in [&written, &taken] {
        project.delete_task(id).expect("deleted");
    }
    assert_eq!(
        state(),
        [
            named("Written about", false, false),
            named("As it was called", false, false)
        ]
    );
}

#[test]
fn every_post_and_change_is_in_the_chat_or_in_one_thread() {
    let dir = temp_dir();
    let app = app(dir.path());
    let project = fresh(dir.path(), &app);
    let limiter = task(&project, "Rate limiter");
    say(&project, CODEX, "for everyone");
    about(&project, CODEX, "in the thread", &limiter);
    at(&project, "posts", &[10, 20]);
    line(&project, "before", ChangeKind::Changed, &limiter);
    line(&project, "after", ChangeKind::Moved, &limiter);
    project
        .by_agent("column", |_| Ok(((), added("Blocked"))))
        .expect("change");
    at(&project, "agent_changes", &[5, 30, 40]);

    let (chat, _) = texts(&project, Part::Newest, About::NoThread, 10);
    assert_eq!(chat, ["for everyone"]);
    let (thread, _) = texts(&project, Part::Newest, About::Task(&limiter), 10);
    assert_eq!(thread, ["in the thread"]);
    let agents = |about| -> Vec<String> {
        let changes = project.agent_changes(about, 10).expect("changes");
        changes.into_iter().map(|one| one.agent).collect()
    };
    assert_eq!(agents(About::NoThread), ["column", "before"]);
    // The thread tells the task's whole story, also from before it began.
    assert_eq!(agents(About::Task(&limiter)), ["after", "before"]);
}
