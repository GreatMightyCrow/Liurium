use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use serde_json::{Value, json};

use super::meeting::{Meeting, MeetingView, Reception};
use super::tests::{added, workspace};
use super::*;
use crate::domain::projects::tasks::{Priority, TaskFields};
use crate::meeting::{Guest, Guests, Host, guests::Place, protocol::Who, tools};
use crate::storage::db::Kind;
use crate::test_support::{ProjectFixture, current, junction, project, temp_dir};

pub(super) struct House {
    pub reception: Reception,
    pub garden: ProjectFixture,
    pub dir: tempfile::TempDir,
}

/// A project with notes and tasks, open and switched on.
pub(super) fn house() -> House {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    for (path, text) in [
        (
            "Plan.md",
            "# Plan\r\n\r\n[[Ideas/Beds]] #spring [site](https://example.org)\r\n",
        ),
        ("Ideas/Beds.md", "Tomatoes by the wall. #spring #food\n"),
        ("Ideas/Empty.md", ""),
    ] {
        let file = garden.root.join(path);
        fs::create_dir_all(file.parent().expect("folder")).expect("folder");
        fs::write(file, text).expect("note");
    }
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &garden.root);
    workspace
        .allow_agents(&garden.id, true)
        .expect("switched on");
    House {
        reception: Reception {
            workspace,
            guests: Guests::default(),
            patience: Duration::from_secs(10),
        },
        garden,
        dir,
    }
}

impl House {
    pub fn enter(&self, name: &str, folder: &Path) -> Place {
        let who = Who {
            folder: folder.to_owned(),
            name: name.to_owned(),
            version: "1.2".to_owned(),
            program: name.to_lowercase().replace(' ', "-"),
        };
        self.reception.guests.enter(who).expect("a place")
    }

    pub fn ask(&self, guest: &Guest, tool: &str, arguments: Value) -> Result<Value, String> {
        self.reception
            .call(guest, tool, arguments)
            .map(|text| serde_json::from_str(&text).expect("json"))
    }

    pub fn view(&self) -> Value {
        let meeting = Meeting {
            guests: self.reception.guests.clone(),
            helper: Some(r"C:\liurium.exe".to_owned()),
        };
        let view = self.reception.workspace.meeting_view(&meeting);
        serde_json::to_value(view.expect("view")).expect("json")
    }

    pub fn task(&self, title: &str, description: &str) -> String {
        let fields = TaskFields {
            title: title.to_owned(),
            description: description.to_owned(),
            priority: Priority::High,
            due: Some("2027-03-01".to_owned()),
            tags: vec!["spring".to_owned()],
            notes: vec!["Plan.md".to_owned()],
        };
        let board = self.reception.workspace.create_task("todo", fields);
        let board = board.expect("created");
        let tasks = &board.columns[0].tasks;
        let task = tasks.iter().find(|task| task.title == title);
        task.expect("the new task").id.clone()
    }
}

#[test]
fn an_agent_in_the_project_folder_or_below_is_let_in() {
    let house = house();
    for folder in [house.garden.root.clone(), house.garden.root.join("Ideas")] {
        let agent = house.enter("Codex", &folder);
        assert_eq!(
            house.ask(&agent.guest, "project_info", json!({})),
            Ok(json!({
                "project": "Garden",
                "agents": [
                    { "name": "Codex", "you": true, "task": null, "saysItIsDoing": null },
                ],
            }))
        );
    }
}

#[test]
fn an_agent_from_another_folder_learns_nothing() {
    let house = house();
    let elsewhere = house.dir.path().join("Garden 2");
    fs::create_dir(&elsewhere).expect("folder");
    let out = house.garden.root.join("Out");
    junction(&out, &elsewhere);
    let folders = [
        elsewhere,
        house.dir.path().to_owned(),
        // Looks like inside, but leads outside.
        out,
        house.garden.root.join(".liurium"),
        house.garden.root.join("gone"),
        "".into(),
    ];
    for allowed in [true, false] {
        let workspace = &house.reception.workspace;
        workspace
            .allow_agents(&house.garden.id, allowed)
            .expect("switch");
        for folder in &folders {
            let agent = house.enter("Stranger", folder);
            for tool in tools::list() {
                let name = tool["name"].as_str().expect("name");
                let why = house.ask(&agent.guest, name, json!({})).unwrap_err();
                // The same words whether the switch is on or off, and not the name.
                assert!(why.contains("another project open"), "{folder:?}: {why}");
                assert!(!why.contains("Garden"), "{why}");
            }
            assert_eq!(house.view()["agents"], json!([]), "{folder:?}");
        }
    }
}

#[test]
fn switched_off_every_call_is_refused_and_nobody_is_listed() {
    let house = house();
    let agent = house.enter("Claude Code", &house.garden.root);
    assert_eq!(house.view()["agents"].as_array().map(Vec::len), Some(1));

    let workspace = &house.reception.workspace;
    workspace
        .allow_agents(&house.garden.id, false)
        .expect("off");
    for tool in tools::list() {
        let name = tool["name"].as_str().expect("name");
        let why = house.ask(&agent.guest, name, json!({})).unwrap_err();
        assert!(why.contains("switched off"), "{name}: {why}");
    }
    let view = house.view();
    assert_eq!(view["allowed"], false);
    assert_eq!(view["agents"], json!([]));
}

#[test]
fn an_answer_stays_in_when_the_project_or_the_switch_changed_meanwhile() {
    let house = house();
    let workspace = &house.reception.workspace;
    let garden = &house.garden;
    let hand_over = |project: &str, folder: &Path| {
        let answer = "from Garden".to_owned();
        house.reception.hand_over(project, folder, answer)
    };
    assert!(hand_over(&garden.id, &garden.root).is_ok());

    // A project inside the project, so the agent's folder lies in both.
    let inner = project(&garden.root, "Inner", current(Kind::Project));
    added(workspace, &inner.root);
    workspace.allow_agents(&inner.id, true).expect("on");
    assert!(hand_over(&garden.id, &inner.root).is_err());
    assert!(hand_over(&inner.id, &inner.root).is_ok());

    workspace.open(&garden.id).expect("open");
    workspace.allow_agents(&garden.id, false).expect("off");
    assert!(hand_over(&garden.id, &garden.root).is_err());
}

#[test]
fn a_project_is_switched_off_until_the_user_switches_it_on() {
    let house = house();
    let shed = project(house.dir.path(), "Shed", current(Kind::Project));
    let workspace = &house.reception.workspace;
    added(workspace, &shed.root);
    assert_eq!(house.view()["allowed"], false);

    let in_garden = house.enter("Codex", &house.garden.root);
    let in_shed = house.enter("Codex", &shed.root);
    let why = house.ask(&in_garden.guest, "project_info", json!({}));
    assert!(why.unwrap_err().contains("another project open"));
    let why = house.ask(&in_shed.guest, "project_info", json!({}));
    assert!(why.unwrap_err().contains("switched off"));

    // A click meant for the project before does not reach this one.
    assert_eq!(
        workspace.allow_agents(&house.garden.id, false),
        Err(CommandError::OtherProject)
    );
    workspace.allow_agents(&shed.id, true).expect("on");
    assert!(house.ask(&in_shed.guest, "project_info", json!({})).is_ok());
}

#[test]
fn without_a_project_there_is_nothing_to_see() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));
    let guests = Guests::default();
    let who = Who {
        folder: dir.path().to_owned(),
        ..Who::default()
    };
    let agent = guests.enter(who).expect("a place");
    assert_eq!(
        workspace.meeting_view(&Meeting::default()),
        Ok(MeetingView::NoProject)
    );
    assert_eq!(
        workspace.allow_agents("x", true),
        Err(CommandError::NoProject)
    );
    let reception = Reception {
        workspace,
        guests,
        patience: Duration::ZERO,
    };
    let why = reception.call(&agent.guest, "list_tasks", json!({}));
    assert!(why.unwrap_err().starts_with("No project is open"));
}

#[test]
fn the_page_sees_who_is_there_and_what_they_did_last() {
    let house = house();
    let agent = house.enter("Claude Code", &house.garden.root);
    let view = house.view();
    assert_eq!(view["state"], "ready");
    assert_eq!(view["project"], house.garden.id);
    assert_eq!(view["name"], "Garden");
    assert_eq!(view["helper"], r"C:\liurium.exe");
    let shown = &view["agents"][0];
    assert_eq!(shown["name"], "Claude Code");
    assert_eq!(shown["version"], "1.2");
    assert!(shown["sinceMs"].as_i64().expect("time") > 0);
    assert_eq!(shown["lastTool"], Value::Null);
    assert_eq!(shown["lastMs"], Value::Null);

    house.reception.guests.used(agent.guest.id, "list_tasks");
    let after = house.view();
    assert_eq!(after["agents"][0]["lastTool"], "list_tasks");
    assert!(after["agents"][0]["lastMs"].as_i64().expect("time") > 0);
    assert_ne!(after["revision"], view["revision"]);
}

#[test]
fn every_listed_tool_is_there_and_takes_only_its_own_arguments() {
    /// A number nobody had yet, for a name.
    fn fresh() -> usize {
        static LAST: AtomicUsize = AtomicUsize::new(0);
        LAST.fetch_add(1, Ordering::Relaxed)
    }
    /// Something that fits this argument of this tool, in a house as it is now.
    fn fitting(house: &House, tool: &str, argument: &str, schema: &Value) -> Value {
        let workspace = &house.reception.workspace;
        match (tool, argument) {
            ("restore_task", "id") => {
                let old = house.task("Old", "");
                workspace.trash_task(&old).expect("trashed");
                json!(old)
            }
            ("delete_column", "column") => {
                let board = workspace.create_column("Empty").expect("column");
                json!(board.columns.last().expect("column").id)
            }
            ("read_task" | "change_task" | "move_task" | "trash_task" | "take_task", "id")
            | ("write_post" | "read_posts", "task") => json!(house.task("Dig", "")),
            ("create_note", "path") | ("move_note", "to") => json!(format!("New/{}.md", fresh())),
            ("move_note" | "trash_note", "path") => {
                let path = format!("{}.md", fresh());
                fs::write(house.garden.root.join(&path), "old").expect("note");
                json!(path)
            }
            (_, "replace") => json!([{ "old": "# Plan", "new": "# A plan" }]),
            // The real one is filled in below.
            (_, "version") => json!(0),
            (_, "column") => json!("todo"),
            (_, "path") => json!("Plan.md"),
            (_, "notes") => json!(["Plan.md"]),
            (_, "folder") => json!("Ideas"),
            (_, "due") => json!("2027-03-31"),
            (_, "query" | "tag" | "title" | "name" | "text" | "description") => json!("spring"),
            _ => match (schema["type"].as_str(), &schema["enum"][0]) {
                (Some("integer"), _) => json!(0),
                (Some("boolean"), _) => json!(false),
                (Some("array"), _) => json!(["spring"]),
                (_, one) if one.is_string() => one.clone(),
                other => panic!("{tool} {argument}: {other:?}"),
            },
        }
    }
    let mut house = house();
    house.reception.patience = Duration::ZERO;
    for tool in tools::list() {
        let name = tool["name"].as_str().expect("name");
        // A new one for each tool, so none runs into the limit for changes.
        let agent = house.enter("Codex", &house.garden.root);
        let described = tool["inputSchema"]["properties"]
            .as_object()
            .expect("properties");
        let needed: Vec<&str> = tool["inputSchema"]["required"]
            .as_array()
            .expect("list")
            .iter()
            .map(|one| one.as_str().expect("name"))
            .collect();
        let given = |more: Option<&str>| {
            if name == "give_back_task" {
                let task = fitting(&house, "take_task", "id", &Value::Null);
                let taken = house.ask(&agent.guest, "take_task", json!({ "id": task }));
                taken.expect("taken");
            }
            let mut given = serde_json::Map::new();
            for argument in needed.iter().copied().chain(more) {
                let value = fitting(&house, name, argument, &described[argument]);
                given.insert(argument.to_owned(), value);
            }
            if let (true, Some(id)) = (given.contains_key("version"), given.get("id")) {
                let id = id.as_str().expect("id");
                let detail = house.reception.workspace.task_detail(id).expect("detail");
                given.insert("version".to_owned(), json!(detail.task.updated_ms));
            }
            if let (true, Some(path)) = (given.contains_key("version"), given.get("path")) {
                let read = house.ask(&agent.guest, "read_note", json!({ "path": path }));
                given.insert("version".to_owned(), read.expect("note")["version"].clone());
            }
            // One of the two has to be there.
            if name == "change_note" && more != Some("replace") {
                given.insert("text".to_owned(), json!("# Plan"));
            }
            given
        };
        let ask = |given| house.ask(&agent.guest, name, Value::Object(given));
        // Each needed argument is really needed.
        for one in &needed {
            let mut given = given(None);
            given.remove(*one);
            let why = ask(given).expect_err(name);
            assert!(why.contains(one), "{name} {one}: {why}");
        }
        let answer = ask(given(None));
        assert!(answer.is_ok(), "{name}: {answer:?}");
        // Every described argument exists under this name.
        for argument in described.keys() {
            let answer = ask(given(Some(argument)));
            assert!(answer.is_ok(), "{name} {argument}: {answer:?}");
        }
        let mut more = given(None);
        more.insert("force".to_owned(), json!(true));
        assert!(ask(more).expect_err(name).contains("force"), "{name}");
    }
    let agent = house.enter("Codex", &house.garden.root);
    assert!(
        house
            .ask(&agent.guest, "delete_everything", json!({}))
            .is_err()
    );
}

#[test]
fn tasks_are_listed_by_column_and_read_with_their_description() {
    let house = house();
    let agent = house.enter("Codex", &house.garden.root);
    let dig = house.task("Dig", "Deep.");
    let old = house.task("Old", "");
    let workspace = &house.reception.workspace;
    workspace.trash_task(&old).expect("trashed");

    let listed = house
        .ask(&agent.guest, "list_tasks", json!({}))
        .expect("tasks");
    let board = workspace.task_board().expect("board");
    let columns: Vec<Value> = board
        .columns
        .iter()
        .map(|one| json!({ "id": one.id, "name": one.name }))
        .collect();
    assert_eq!(listed["columns"], json!(columns));
    let shown = json!({
        "id": dig,
        "version": board.columns[0].tasks[0].updated_ms,
        "takenBy": null,
        "title": "Dig",
        "column": "To do",
        "priority": "high",
        "due": "2027-03-01",
        "tags": ["spring"],
        "notes": ["Plan.md"],
        "hasDescription": true,
    });
    assert_eq!(
        listed["tasks"],
        json!({ "items": [shown], "total": 1, "next": null })
    );

    let trash = house
        .ask(&agent.guest, "list_tasks", json!({ "trash": true }))
        .expect("trash");
    assert_eq!(trash["tasks"]["items"][0]["title"], "Old");
    assert_eq!(trash["tasks"]["total"], 1);

    let read = house
        .ask(&agent.guest, "read_task", json!({ "id": dig }))
        .expect("task");
    assert_eq!(read["task"], shown);
    assert_eq!(read["description"], "Deep.");
    assert_eq!(read["inTrash"], false);
    let read = house
        .ask(&agent.guest, "read_task", json!({ "id": old }))
        .expect("task");
    assert_eq!(read["inTrash"], true);
    assert_eq!(
        house.ask(&agent.guest, "read_task", json!({ "id": "nope" })),
        Err("There is nothing with this id or path.".to_owned())
    );
}

#[test]
fn notes_are_listed_read_searched_and_followed() {
    let house = house();
    let agent = house.enter("Codex", &house.garden.root);
    let ask = |tool: &str, arguments: Value| {
        house
            .ask(&agent.guest, tool, arguments)
            .unwrap_or_else(|why| panic!("{tool}: {why}"))
    };

    assert_eq!(ask("list_notes", json!({}))["total"], 3);
    for folder in ["Ideas", "ideas/", r"\Ideas"] {
        let below = ask("list_notes", json!({ "folder": folder }));
        assert_eq!(
            below["items"],
            json!(["Ideas/Beds.md", "Ideas/Empty.md"]),
            "{folder}"
        );
    }
    assert_eq!(ask("list_notes", json!({ "folder": "Idea" }))["total"], 0);

    let read = ask("read_note", json!({ "path": "Ideas/Beds.md" }));
    assert!(read["version"].as_str().is_some_and(|text| text.len() > 3));
    assert_eq!(
        read,
        json!({
            "path": "Ideas/Beds.md",
            "version": read["version"],
            "text": "Tomatoes by the wall. #spring #food\n",
            "next": null,
        })
    );
    assert_eq!(
        ask("read_note", json!({ "path": "Ideas/Empty.md" }))["text"],
        ""
    );

    let found = ask("search_notes", json!({ "query": "tomatoes wall" }));
    assert_eq!(found["notes"][0]["path"], "Ideas/Beds.md");
    assert!(
        found["notes"][0]["line"]
            .as_str()
            .expect("line")
            .contains("Tomatoes")
    );

    let links = ask("note_links", json!({ "path": "Plan.md" }));
    assert_eq!(
        links["linksTo"]["items"],
        json!([{ "note": "Ideas/Beds.md" }, { "address": "https://example.org/" }])
    );
    assert_eq!(links["linkedBy"]["total"], 0);
    let links = ask("note_links", json!({ "path": "Ideas/Beds.md" }));
    assert_eq!(links["linkedBy"]["items"][0]["note"], "Plan.md");

    let tags = ask("list_tags", json!({}));
    assert_eq!(
        tags["items"],
        json!([{ "tag": "food", "notes": 1 }, { "tag": "spring", "notes": 2 }])
    );
    let tagged = ask("list_tags", json!({ "tag": "#Spring" }));
    assert_eq!(tagged["total"], 2);
}

#[test]
fn only_notes_of_the_project_can_be_read() {
    let house = house();
    let agent = house.enter("Codex", &house.garden.root);
    let outside = house.dir.path().join("Secret");
    fs::create_dir(&outside).expect("folder");
    fs::write(outside.join("Diary.md"), "private").expect("note");
    junction(&house.garden.root.join("Link"), &outside);
    junction(
        &house.garden.root.join("Data"),
        &house.garden.root.join(".liurium"),
    );
    fs::write(house.garden.root.join(".liurium/Inner.md"), "private").expect("note");
    fs::write(house.garden.root.join("key.txt"), "private").expect("file");
    for path in [
        "../Secret/Diary.md",
        "Link/Diary.md",
        "Data/Inner.md",
        ".liurium/Inner.md",
        ".liurium/project.db",
        "key.txt",
        "C:/Windows/win.ini",
        "//server/share/a.md",
        "Plan.md:stream",
        "",
        "Nope.md",
    ] {
        for tool in ["read_note", "note_links"] {
            let answer = house.ask(&agent.guest, tool, json!({ "path": path }));
            let why = answer.expect_err(path);
            assert!(!why.contains("private"), "{path}: {why}");
            assert!(!why.contains("Secret"), "{path}: {why}");
        }
    }
}

#[test]
fn a_search_names_no_other_project() {
    let house = house();
    let shed = project(house.dir.path(), "Tomatoes Inc", current(Kind::Project));
    let workspace = &house.reception.workspace;
    added(workspace, &shed.root);
    workspace.open(&house.garden.id).expect("open");
    let names = workspace.search("tomatoes").expect("search").projects;
    assert_eq!(names.len(), 1, "the page sees it");

    let agent = house.enter("Codex", &house.garden.root);
    let answer = house
        .reception
        .call(&agent.guest, "search_notes", json!({ "query": "tomatoes" }))
        .expect("found");
    assert!(answer.contains("Beds.md"));
    assert!(!answer.contains("Inc"), "{answer}");
}

#[test]
fn long_texts_and_lists_come_in_parts_that_fit_together() {
    let house = house();
    let long: String = (0..30_000).map(|number| format!("ä{number} ")).collect();
    fs::write(house.garden.root.join("Long.md"), &long).expect("note");
    let agent = house.enter("Codex", &house.garden.root);
    let mut text = String::new();
    let mut from = json!(0);
    let mut parts = 0;
    while !from.is_null() {
        let part = house
            .ask(
                &agent.guest,
                "read_note",
                json!({ "path": "Long.md", "from": from }),
            )
            .expect("part");
        let piece = part["text"].as_str().expect("text");
        assert!(piece.chars().count() <= tools::PAGE_CHARS);
        text.push_str(piece);
        from = part["next"].clone();
        parts += 1;
    }
    assert!(parts > 1);
    assert_eq!(text, long);
    let past = house
        .ask(
            &agent.guest,
            "read_note",
            json!({ "path": "Plan.md", "from": u64::MAX }),
        )
        .expect("nothing");
    assert_eq!(past["text"], "");
    assert_eq!(past["next"], Value::Null);

    for number in 0..400 {
        house.task(&format!("{number:03} {}", "x".repeat(150)), "");
    }
    let mut titles = Vec::new();
    let mut from = json!(0);
    while !from.is_null() {
        let part = house
            .ask(&agent.guest, "list_tasks", json!({ "from": from }))
            .expect("part");
        let tasks = &part["tasks"];
        assert_eq!(tasks["total"], 400);
        let items = tasks["items"].as_array().expect("items");
        assert!(!items.is_empty() && items.len() < 400);
        titles.extend(items.iter().map(|task| task["title"].to_string()));
        from = tasks["next"].clone();
    }
    assert_eq!(titles.len(), 400);
    titles.sort();
    titles.dedup();
    assert_eq!(titles.len(), 400);
}
