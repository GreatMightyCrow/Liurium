use std::{fs, path::Path};

use serde_json::{Value, json};

use super::CommandError;
use super::editor::SaveState;
use super::meeting_tests::{House, house};
use super::note_trash::RestoreOutcome;
use super::notes::NotesView;
use super::tests::added;
use crate::domain::projects::posts::{About, AgentChange, ChangeKind};
use crate::meeting::{guests::Place, tools};
use crate::storage::db::Kind;
use crate::test_support::{current, junction, project, read_only};

impl House {
    fn path(&self, note: &str) -> std::path::PathBuf {
        self.garden.root.join(note)
    }

    fn file(&self, note: &str) -> String {
        fs::read_to_string(self.path(note)).expect("note")
    }

    fn version(&self, agent: &Place, note: &str) -> Value {
        self.done(agent, "read_note", json!({ "path": note }))["version"].clone()
    }

    /// Replaces a note's whole text with the version read just before.
    fn rewrite(&self, agent: &Place, note: &str, text: &str) -> Value {
        let version = self.version(agent, note);
        let change = json!({ "path": note, "version": version, "text": text });
        self.done(agent, "change_note", change)
    }

    /// Newest first.
    fn lines(&self) -> Vec<AgentChange> {
        let workspace = &self.reception.workspace;
        workspace
            .with_open_project(|open| Ok(open.agent_changes(About::Anything, 100)?))
            .expect("changes")
    }

    fn restore(&self, change: &AgentChange) -> Result<String, CommandError> {
        let workspace = &self.reception.workspace;
        workspace.restore_note(&self.garden.id, change.id)
    }

    fn listed(&self) -> Vec<String> {
        match self.reception.workspace.notes().expect("notes") {
            NotesView::Ready { notes, .. } => notes.into_iter().map(|note| note.path).collect(),
            NotesView::NoProject => panic!("no project"),
        }
    }

    fn kept(&self) -> usize {
        files_below(&self.path(".liurium/agent"))
    }
}

fn files_below(folder: &Path) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .map(|entry| entry.expect("entry").path())
        .map(|path| {
            // Not into links, which would count what is elsewhere.
            if fs::symlink_metadata(&path).expect("item").is_dir() {
                files_below(&path)
            } else {
                1
            }
        })
        .sum()
}

#[test]
fn an_agent_adds_changes_moves_and_trashes_notes_and_the_list_says_so() {
    let house = house();
    let codex = house.agent("Codex");
    let new = house.done(
        &codex,
        "create_note",
        json!({ "path": "Log/2027/March.md", "text": "# March\nSeeds.\n" }),
    );
    assert_eq!(new["path"], "Log/2027/March.md");
    assert_eq!(house.file("Log/2027/March.md"), "# March\nSeeds.\n");

    let changed = house.done(
        &codex,
        "change_note",
        json!({
            "path": "Log/2027/March.md", "version": new["version"],
            "replace": [
                { "old": "Seeds.", "new": "Seeds and soil." },
                { "old": "soil", "new": "compost" },
            ],
        }),
    );
    assert_eq!(
        house.file("Log/2027/March.md"),
        "# March\nSeeds and compost.\n"
    );
    assert_eq!(
        changed["version"],
        house.version(&codex, "Log/2027/March.md")
    );

    let moved = house.done(
        &codex,
        "move_note",
        json!({ "path": "Log/2027/March.md", "to": "Archive/Spring.md" }),
    );
    assert!(!house.path("Log/2027/March.md").exists());
    assert_eq!(moved["path"], "Archive/Spring.md");
    // The text is the same, so what was read still counts.
    house.done(
        &codex,
        "trash_note",
        json!({ "path": "Archive/Spring.md", "version": moved["version"] }),
    );
    assert!(!house.path("Archive/Spring.md").exists());
    assert_eq!(files_below(&house.path(".liurium/trash")), 1);

    let march = "Log/2027/March.md".to_owned();
    let spring = "Archive/Spring.md".to_owned();
    let lines: Vec<_> = house
        .lines()
        .into_iter()
        .rev()
        .map(|one| {
            (
                one.agent,
                one.what,
                one.subject,
                one.target,
                one.can_restore,
            )
        })
        .collect();
    let codex = "Codex".to_owned();
    assert_eq!(
        lines,
        [
            (
                codex.clone(),
                ChangeKind::NoteAdded,
                march.clone(),
                None,
                false
            ),
            (
                codex.clone(),
                ChangeKind::NoteChanged,
                march.clone(),
                None,
                true
            ),
            (
                codex.clone(),
                ChangeKind::NoteMoved,
                march,
                Some(spring.clone()),
                false
            ),
            (codex, ChangeKind::NoteTrashed, spring, None, true),
        ]
    );
}

#[test]
fn nothing_offered_deletes_a_note_for_good_or_restores_one() {
    let names: Vec<String> = tools::list()
        .iter()
        .map(|tool| tool["name"].as_str().expect("name").to_owned())
        .filter(|name| name.contains("note"))
        .collect();
    assert_eq!(
        names,
        [
            "list_notes",
            "read_note",
            "search_notes",
            "note_links",
            "create_note",
            "change_note",
            "move_note",
            "trash_note",
        ]
    );
    let house = house();
    let codex = house.agent("Codex");
    for tool in ["delete_note", "restore_note"] {
        let why = house.refused(&codex, tool, json!({ "path": "Plan.md" }));
        assert!(why.contains("no such tool"), "{why}");
    }
}

#[test]
fn the_next_tool_already_sees_the_change() {
    let house = house();
    let codex = house.agent("Codex");
    house.done(
        &codex,
        "create_note",
        json!({ "path": "Frost.md", "text": "Cover the beds. #winter" }),
    );
    let found = house.done(&codex, "search_notes", json!({ "query": "cover" }));
    assert_eq!(found["notes"][0]["path"], "Frost.md");
    let tagged = house.done(&codex, "list_tags", json!({ "tag": "winter" }));
    assert_eq!(tagged["items"], json!(["Frost.md"]));
    house.done(
        &codex,
        "move_note",
        json!({ "path": "Frost.md", "to": "Ideas/Frost.md" }),
    );
    assert_eq!(
        house.listed(),
        [
            "Ideas/Beds.md",
            "Ideas/Empty.md",
            "Ideas/Frost.md",
            "Plan.md"
        ]
    );
    // And a waiting page hears of it without Windows.
    let seen = house
        .reception
        .workspace
        .changes()
        .wait(0, std::time::Duration::ZERO);
    assert!(seen.expect("count") >= 2);
}

#[test]
fn line_breaks_and_the_mark_at_the_start_stay_as_the_file_has_them() {
    let house = house();
    let codex = house.agent("Codex");
    fs::write(house.path("Mark.md"), "\u{FEFF}one\r\ntwo\r\n").expect("note");
    let version = house.version(&codex, "Mark.md");
    house.done(
        &codex,
        "change_note",
        json!({
            "path": "Mark.md", "version": version,
            "replace": [{ "old": "one\ntwo", "new": "one\nand\ntwo" }],
        }),
    );
    assert_eq!(house.file("Mark.md"), "\u{FEFF}one\r\nand\r\ntwo\r\n");
    house.rewrite(&codex, "Mark.md", "all\nnew\n");
    assert_eq!(house.file("Mark.md"), "\u{FEFF}all\r\nnew\r\n");

    fs::write(house.path("Mixed.md"), "one\r\ntwo\n").expect("note");
    let version = house.version(&codex, "Mixed.md");
    let why = house.refused(
        &codex,
        "change_note",
        json!({ "path": "Mixed.md", "version": version, "text": "x" }),
    );
    assert!(why.contains("mixes line endings"), "{why}");
    assert_eq!(house.file("Mixed.md"), "one\r\ntwo\n");
}

#[test]
fn a_replacement_has_to_fit_exactly_once_and_all_of_them_or_none() {
    let house = house();
    let codex = house.agent("Codex");
    fs::write(house.path("Beds.md"), "a bed, a bed, aaa").expect("note");
    let version = house.version(&codex, "Beds.md");
    for (parts, words) in [
        (
            json!([{ "old": "aaa", "new": "b" }, { "old": "gone", "new": "x" }]),
            "replacement 2 is not in the note",
        ),
        (json!([{ "old": "a bed", "new": "x" }]), "more than once"),
        // Overlapping counts as more than once too.
        (json!([{ "old": "aa", "new": "x" }]), "more than once"),
        (json!([{ "old": "", "new": "x" }]), "is not in the note"),
        (json!([]), "either text or replace"),
    ] {
        let change = json!({ "path": "Beds.md", "version": version, "replace": parts });
        let why = house.refused(&codex, "change_note", change);
        assert!(why.contains(words), "{why}");
    }
    for both in [
        json!({ "path": "Beds.md", "version": version }),
        json!({
            "path": "Beds.md", "version": version, "text": "x",
            "replace": [{ "old": "aaa", "new": "b" }],
        }),
    ] {
        let why = house.refused(&codex, "change_note", both);
        assert!(why.contains("either text or replace"), "{why}");
    }
    assert_eq!(house.file("Beds.md"), "a bed, a bed, aaa");
    assert_eq!(house.kept(), 0);
    assert!(house.lines().is_empty());

    // The same text again is no change.
    let same = house.rewrite(&codex, "Beds.md", "a bed, a bed, aaa");
    assert_eq!(same["version"], version);
    assert!(house.lines().is_empty());
}

#[test]
fn a_note_changed_since_it_was_read_is_not_overwritten_or_trashed() {
    let house = house();
    let (codex, claude) = (house.agent("Codex"), house.agent("Claude Code"));
    let seen = house.version(&codex, "Ideas/Beds.md");
    house.rewrite(&claude, "Ideas/Beds.md", "By Claude");
    for (tool, arguments) in [
        (
            "change_note",
            json!({ "path": "Ideas/Beds.md", "version": seen, "text": "By Codex" }),
        ),
        (
            "trash_note",
            json!({ "path": "Ideas/Beds.md", "version": seen }),
        ),
    ] {
        let why = house.refused(&codex, tool, arguments);
        assert!(why.contains("changed meanwhile"), "{why}");
    }
    assert_eq!(house.file("Ideas/Beds.md"), "By Claude");
    assert_eq!(house.lines().len(), 1);
    assert_eq!(house.kept(), 1);
    // Without a version there is nothing to compare.
    for tool in ["change_note", "trash_note"] {
        let why = house.refused(&codex, tool, json!({ "path": "Ideas/Beds.md" }));
        assert!(why.contains("version"), "{why}");
    }
}

#[test]
fn a_note_the_user_is_writing_in_is_left_alone() {
    let house = house();
    let codex = house.agent("Codex");
    let workspace = &house.reception.workspace;
    let open = workspace.open_note("Ideas/Beds.md", false).expect("opened");
    let version = house.version(&codex, "Ideas/Beds.md");
    let saved = workspace.update_note("Ideas/Beds.md", "My words", false, open.revision);
    assert_eq!(saved, Ok(SaveState::Draft));
    for (tool, arguments) in [
        (
            "change_note",
            // Windows does not care about case, and neither may this.
            json!({ "path": "ideas/beds.md", "version": version, "text": "x" }),
        ),
        (
            "trash_note",
            json!({ "path": "Ideas/Beds.md", "version": version }),
        ),
        (
            "move_note",
            json!({ "path": "Ideas/Beds.md", "to": "Beds.md" }),
        ),
    ] {
        let why = house.refused(&codex, tool, arguments);
        assert!(why.contains("The user is writing in this note"), "{why}");
    }
    assert_eq!(
        house.file("Ideas/Beds.md"),
        "Tomatoes by the wall. #spring #food\n"
    );
    assert!(house.lines().is_empty());
    assert_eq!(house.kept(), 0);
    // Another note is not affected.
    house.rewrite(&codex, "Plan.md", "# New plan");

    let saved = workspace.update_note("Ideas/Beds.md", "My words", true, open.revision);
    assert_eq!(saved, Ok(SaveState::Saved));
    house.rewrite(&codex, "Ideas/Beds.md", "My words and yours");
    // The open note takes the new text; what was typed before that asks first.
    let found = workspace.reconcile_note("Ideas/Beds.md").expect("looked");
    assert_eq!(found.note.text, "My words and yours");
    let late = workspace.update_note("Ideas/Beds.md", "Late words", true, open.revision);
    assert_eq!(late, Ok(SaveState::Conflict));
    assert_eq!(house.file("Ideas/Beds.md"), "My words and yours");
    let version = house.version(&codex, "Ideas/Beds.md");
    let change = json!({ "path": "Ideas/Beds.md", "version": version, "text": "x" });
    let why = house.refused(&codex, "change_note", change);
    assert!(why.contains("The user is writing in this note"), "{why}");
}

#[test]
fn an_open_note_follows_where_an_agent_moves_it() {
    let house = house();
    let codex = house.agent("Codex");
    let workspace = &house.reception.workspace;
    workspace.open_note("Ideas/Beds.md", false).expect("opened");
    house.done(
        &codex,
        "move_note",
        json!({ "path": "Ideas/Beds.md", "to": "Beds.md" }),
    );
    let found = workspace.reconcile_note("Ideas/Beds.md").expect("looked");
    assert_eq!(found.note.path, "Beds.md");
    assert!(!found.note.gone);
}

#[test]
fn a_note_can_change_only_the_case_of_its_name() {
    let house = house();
    let codex = house.agent("Codex");
    house.done(
        &codex,
        "move_note",
        json!({ "path": "Plan.md", "to": "PLAN.md" }),
    );
    assert!(house.listed().contains(&"PLAN.md".to_owned()));
    assert!(house.file("PLAN.md").starts_with("# Plan"));
    // The same name is no change.
    house.done(
        &codex,
        "move_note",
        json!({ "path": "PLAN.md", "to": "PLAN.md" }),
    );
    assert_eq!(house.lines().len(), 1);
}

#[test]
fn tasks_follow_a_note_that_an_agent_moves() {
    let house = house();
    let codex = house.agent("Codex");
    let id = house.task("Dig", "");
    house.done(
        &codex,
        "move_note",
        json!({ "path": "Plan.md", "to": "Archive/Plan.md" }),
    );
    let task = house.done(&codex, "read_task", json!({ "id": id }));
    assert_eq!(task["task"]["notes"], json!(["Archive/Plan.md"]));
    // Refused: neither the file nor the task changes.
    house.refused(
        &codex,
        "move_note",
        json!({ "path": "Archive/Plan.md", "to": "Ideas/Beds.md" }),
    );
    let task = house.done(&codex, "read_task", json!({ "id": id }));
    assert_eq!(task["task"]["notes"], json!(["Archive/Plan.md"]));
    assert!(house.path("Archive/Plan.md").exists());
    assert_eq!(house.lines().len(), 1);
}

#[test]
fn places_that_hold_no_notes_are_refused_for_every_tool() {
    let house = house();
    let codex = house.agent("Codex");
    let outside = house.dir.path().join("Outside");
    fs::create_dir(&outside).expect("folder");
    fs::write(outside.join("Far.md"), "far").expect("file");
    junction(&house.path("Out"), &outside);
    junction(&house.path("Inner"), &house.path(".liurium"));
    fs::write(house.path(".liurium/Own.md"), "own").expect("file");
    fs::write(house.path("code.rs"), "fn main() {}").expect("file");
    fs::create_dir(house.path(".git")).expect("folder");
    let before = files_below(&house.garden.root);

    for path in [
        "",
        "code.rs",
        "New",
        "new.txt",
        "../Up.md",
        "/Root.md",
        "C:/Windows/New.md",
        "Plan.md:stream.md",
        "CON.md",
        ".hidden.md",
        ".liurium/Own.md",
        ".git/Hook.md",
        "node_modules/a/README.md",
        "Out/Far.md",
        "Out/New.md",
        "Inner/Own.md",
        "Inner/New.md",
    ] {
        for (tool, arguments) in [
            ("create_note", json!({ "path": path, "text": "x" })),
            (
                "change_note",
                json!({ "path": path, "version": "1-1", "text": "x" }),
            ),
            ("trash_note", json!({ "path": path, "version": "1-1" })),
            ("move_note", json!({ "path": path, "to": "Here.md" })),
            ("move_note", json!({ "path": "Plan.md", "to": path })),
        ] {
            house.refused(&codex, tool, arguments);
        }
    }
    // Only the copy of project.db, made before the first try, came along.
    assert_eq!(files_below(&house.garden.root), before + house.copies());
    assert_eq!(files_below(&outside), 1);
    assert_eq!(
        fs::read_to_string(outside.join("Far.md")).expect("file"),
        "far"
    );
    assert!(house.lines().is_empty());
}

#[test]
fn a_new_note_never_replaces_one() {
    let house = house();
    let codex = house.agent("Codex");
    for path in ["Plan.md", "plan.MD"] {
        let why = house.refused(&codex, "create_note", json!({ "path": path, "text": "x" }));
        assert!(why.contains("already something"), "{why}");
    }
    assert!(house.file("Plan.md").starts_with("# Plan"));
    assert!(house.lines().is_empty());
}

#[test]
fn without_a_copy_of_the_old_text_nothing_is_changed() {
    let house = house();
    let codex = house.agent("Codex");
    fs::write(house.path(".liurium/agent"), "in the way").expect("file");
    let old = house.file("Plan.md");
    let version = house.version(&codex, "Plan.md");
    for (tool, arguments) in [
        (
            "change_note",
            json!({ "path": "Plan.md", "version": version, "text": "x" }),
        ),
        (
            "trash_note",
            json!({ "path": "Plan.md", "version": version }),
        ),
    ] {
        let why = house.refused(&codex, tool, arguments);
        assert!(why.contains("could not keep the old text"), "{why}");
    }
    assert_eq!(house.file("Plan.md"), old);
    assert!(house.lines().is_empty());
}

#[test]
fn a_change_that_fails_leaves_no_line_and_no_copy() {
    let house = house();
    let codex = house.agent("Codex");
    let version = house.version(&codex, "Plan.md");
    read_only(&house.path("Plan.md"));
    let change = json!({ "path": "Plan.md", "version": version, "text": "x" });
    let why = house.refused(&codex, "change_note", change);
    assert!(why.contains("write-protected"), "{why}");
    assert!(house.lines().is_empty());
    assert_eq!(house.kept(), 0);
}

#[test]
fn the_old_text_stays_when_only_the_list_could_not_be_saved() {
    let house = house();
    let codex = house.agent("Codex");
    let old = house.file("Plan.md");
    let version = house.version(&codex, "Plan.md");
    // Lets the line in and refuses it at the very end, after the file was written.
    let workspace = &house.reception.workspace;
    workspace
        .with_open_project(|open| {
            let planted = open.connection().execute_batch(
                "CREATE TABLE one (id INTEGER PRIMARY KEY);
                 CREATE TABLE two (one INTEGER REFERENCES one (id) DEFERRABLE INITIALLY DEFERRED);
                 CREATE TRIGGER late AFTER INSERT ON agent_changes
                 BEGIN INSERT INTO two VALUES (1); END;",
            );
            planted.expect("planted");
            Ok(())
        })
        .expect("project");
    let change = json!({ "path": "Plan.md", "version": version, "text": "x" });
    house.refused(&codex, "change_note", change);
    assert_eq!(house.file("Plan.md"), "x");
    assert!(house.lines().is_empty());
    assert_eq!(house.kept(), 1);
    let folder = fs::read_dir(house.path(".liurium/agent")).expect("folder");
    let folder = folder.map(|one| one.expect("entry").path()).next();
    let kept = fs::read_to_string(folder.expect("one").join("1.md")).expect("kept");
    assert_eq!(kept, old);
}

#[test]
fn the_user_takes_back_one_change_and_keeps_what_stood_there() {
    let house = house();
    let codex = house.agent("Codex");
    let first = house.file("Ideas/Beds.md");
    house.rewrite(&codex, "Ideas/Beds.md", "Second");
    house.rewrite(&codex, "Ideas/Beds.md", "Third");
    let lines = house.lines();

    // Each line has the text from before it.
    assert_eq!(house.restore(&lines[0]), Ok("Ideas/Beds.md".to_owned()));
    assert_eq!(house.file("Ideas/Beds.md"), "Second");
    assert_eq!(house.restore(&lines[1]), Ok("Ideas/Beds.md".to_owned()));
    assert_eq!(house.file("Ideas/Beds.md"), first);
    assert_eq!(files_below(&house.path(".liurium/trash")), 2);
    // Already so: nothing to do, and nothing more in the trash.
    house.restore(&lines[1]).expect("restored");
    assert_eq!(files_below(&house.path(".liurium/trash")), 2);

    let version = house.version(&codex, "Ideas/Beds.md");
    house.done(
        &codex,
        "trash_note",
        json!({ "path": "Ideas/Beds.md", "version": version }),
    );
    fs::remove_file(house.path("Ideas/Empty.md")).expect("removed");
    fs::remove_dir(house.path("Ideas")).expect("removed");
    house.restore(&house.lines()[0]).expect("restored");
    assert_eq!(house.file("Ideas/Beds.md"), first);
    assert!(house.listed().contains(&"Ideas/Beds.md".to_owned()));
}

#[test]
fn restoring_waits_for_unsaved_text_and_stays_in_its_project() {
    let house = house();
    let codex = house.agent("Codex");
    house.rewrite(&codex, "Plan.md", "Second");
    let line = house.lines().remove(0);
    let workspace = &house.reception.workspace;
    let open = workspace.open_note("Plan.md", false).expect("opened");
    workspace
        .update_note("Plan.md", "Mine", false, open.revision)
        .expect("draft");
    assert_eq!(house.restore(&line), Err(CommandError::Unsaved));
    workspace.close_note("Plan.md", true).expect("closed");
    assert_eq!(house.file("Plan.md"), "Second");

    let other = project(house.dir.path(), "Other", current(Kind::Project));
    added(workspace, &other.root);
    assert_eq!(house.restore(&line), Err(CommandError::OtherProject));
}

#[test]
fn a_planted_line_restores_nothing_it_should_not() {
    let house = house();
    let codex = house.agent("Codex");
    house.rewrite(&codex, "Plan.md", "Second");
    let workspace = &house.reception.workspace;
    let kept = |sql: &str| {
        workspace
            .with_open_project(|open| {
                open.connection().execute_batch(sql).expect("planted");
                Ok(())
            })
            .expect("project");
    };
    let now = files_below(&house.garden.root);
    for (sql, error) in [
        (
            "UPDATE agent_changes SET subject = '.liurium/project.db'",
            CommandError::InvalidPath,
        ),
        (
            "UPDATE agent_changes SET subject = '../Up.md'",
            CommandError::InvalidPath,
        ),
        (
            "UPDATE agent_changes SET subject = 'Plan.md', kept = '../../Ideas/1'",
            CommandError::KeptGone,
        ),
        (
            "UPDATE agent_changes SET kept = '20200101T000000Z/1'",
            CommandError::KeptGone,
        ),
        (
            "UPDATE agent_changes SET kept = NULL",
            CommandError::KeptGone,
        ),
    ] {
        kept(sql);
        let line = house.lines().remove(0);
        assert_eq!(house.restore(&line), Err(error), "{sql}");
    }
    assert!(!house.lines()[0].can_restore);
    assert_eq!(house.file("Plan.md"), "Second");
    assert_eq!(files_below(&house.garden.root), now);
}

#[test]
fn a_text_that_is_too_long_is_refused_and_a_long_note_changed_in_parts() {
    let house = house();
    let codex = house.agent("Codex");
    let long = "x".repeat(512 * 1024 + 1);
    for (tool, arguments) in [
        ("create_note", json!({ "path": "Long.md", "text": long })),
        (
            "change_note",
            json!({ "path": "Plan.md", "version": "1-1", "text": long }),
        ),
        (
            "create_note",
            json!({ "path": "Zero.md", "text": "a\u{0}b" }),
        ),
    ] {
        let why = house.refused(&codex, tool, arguments);
        assert!(
            why.contains("512 KiB") || why.contains("character 0"),
            "{why}"
        );
    }
    let large = format!("{}\nend\n", "y".repeat(1024 * 1024));
    fs::write(house.path("Large.md"), &large).expect("note");
    let version = house.version(&codex, "Large.md");
    house.done(
        &codex,
        "change_note",
        json!({
            "path": "Large.md", "version": version,
            "replace": [{ "old": "\nend", "new": "\nthe end" }],
        }),
    );
    assert!(house.file("Large.md").ends_with("y\nthe end\n"));
}

#[test]
fn note_changes_count_towards_the_limit_of_a_minute() {
    let house = house();
    let codex = house.agent("Codex");
    // Straight to the count: a walk after each of them would only take time.
    let now = std::time::Instant::now();
    for _ in 0..crate::meeting::guests::MAX_CHANGES {
        assert!(house.reception.guests.may_change(codex.guest.id, now));
    }
    let why = house.refused(&codex, "create_note", json!({ "path": "One.md" }));
    assert!(why.contains("Too many changes"), "{why}");
    assert!(!house.path("One.md").exists());
}

#[test]
fn a_note_an_agent_trashed_comes_back_with_its_text_links_and_search_hits() {
    let house = house();
    let codex = house.agent("Codex");
    let text = "# Frost\nCover the beds. See [[Cellar]].\n";
    for (path, text) in [
        ("Winter/Frost.md", text),
        ("Winter/Cellar.md", "Potatoes."),
        ("Todo.md", "Read [[Frost]] first."),
    ] {
        house.done(&codex, "create_note", json!({ "path": path, "text": text }));
    }
    let workspace = &house.reception.workspace;
    let hits = || -> Vec<String> {
        let found = workspace.search("cover the beds").expect("search");
        found.notes.into_iter().map(|hit| hit.path).collect()
    };
    let links_to = |path: &str| -> Vec<String> {
        let found = workspace.backlinks(path).expect("backlinks");
        found.into_iter().map(|source| source.path).collect()
    };
    assert_eq!(hits(), ["Winter/Frost.md"]);
    assert_eq!(links_to("Winter/Frost.md"), ["Todo.md"]);
    assert_eq!(links_to("Winter/Cellar.md"), ["Winter/Frost.md"]);

    let version = house.version(&codex, "Winter/Frost.md");
    house.done(
        &codex,
        "trash_note",
        json!({ "path": "Winter/Frost.md", "version": version }),
    );
    assert!(hits().is_empty());
    assert!(links_to("Winter/Cellar.md").is_empty());

    let trash = workspace.notes_trash().expect("trash");
    assert_eq!(trash.total, 1);
    let item = &trash.items[0];
    assert_eq!(item.name, "Frost.md");
    assert_eq!(item.folder_path.as_deref(), Some("Winter"));
    let back = workspace
        .restore_trashed_note(&item.id, None)
        .expect("restored");
    assert_eq!(
        back,
        RestoreOutcome::Restored {
            path: "Winter/Frost.md".to_owned()
        }
    );
    assert_eq!(house.file("Winter/Frost.md"), text);
    assert!(house.listed().contains(&"Winter/Frost.md".to_owned()));
    assert_eq!(hits(), ["Winter/Frost.md"]);
    assert_eq!(links_to("Winter/Frost.md"), ["Todo.md"]);
    assert_eq!(links_to("Winter/Cellar.md"), ["Winter/Frost.md"]);
}
