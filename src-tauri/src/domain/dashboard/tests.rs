use std::path::Path;

use rusqlite::Connection;

use super::*;
use crate::domain::settings;
use crate::storage::db::{self, Kind, OpenMode};
use crate::test_support::{app_data, read_only, temp_dir};

fn open(path: &Path) -> Connection {
    db::open(path, Kind::App, OpenMode::Existing).expect("app.db")
}

/// Stores raw text, as another version or a broken write could have left it.
fn store(path: &Path, value: &str) {
    Connection::open(path)
        .expect("database")
        .execute(
            "INSERT INTO settings (key, value) VALUES ('dashboard', ?1)",
            [value],
        )
        .expect("layout");
}

fn place(id: &str, shown: bool) -> WidgetPlace {
    WidgetPlace {
        id: id.to_owned(),
        shown,
    }
}

fn chosen() -> DashboardLayout {
    DashboardLayout {
        widgets: vec![
            place("dueTasks", true),
            place("recentNotes", false),
            place("aWidgetFromANewerVersion2", true),
        ],
    }
}

#[test]
fn nothing_stored_is_the_pages_own_order() {
    let dir = temp_dir();
    let path = app_data(dir.path(), &[]);

    let view = load(&open(&path)).expect("load");

    assert_eq!(view, DashboardLayoutView::default());
    assert!(view.layout.widgets.is_empty());
    assert!(!view.fell_back);
}

#[test]
fn a_saved_layout_comes_back_in_its_order_and_replaces_the_last() {
    let dir = temp_dir();
    let path = app_data(dir.path(), &[]);
    let conn = open(&path);

    save(&conn, &DashboardLayout::default()).expect("first save");
    save(&conn, &chosen()).expect("second save");
    drop(conn);

    let view = load(&open(&path)).expect("load");
    assert_eq!(view.layout, chosen());
    assert!(!view.fell_back);
    // Stored as plain JSON next to the other settings, which stay as they were.
    let text: String = open(&path)
        .query_row(
            "SELECT value FROM settings WHERE key = 'dashboard'",
            [],
            |row| row.get(0),
        )
        .expect("row");
    assert_eq!(
        text,
        r#"{"widgets":[{"id":"dueTasks","shown":true},{"id":"recentNotes","shown":false},{"id":"aWidgetFromANewerVersion2","shown":true}]}"#
    );
    assert_eq!(
        settings::load(&open(&path)).expect("settings"),
        settings::Loaded::default()
    );
}

#[test]
fn a_stored_value_outside_the_rules_falls_back_and_says_so() {
    let too_many = format!(
        r#"{{"widgets":[{}]}}"#,
        (0..=MAX_WIDGETS)
            .map(|at| format!(r#"{{"id":"w{at}","shown":true}}"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    let too_long = format!(
        r#"{{"widgets":[{{"id":"{}","shown":true}}]}}"#,
        "a".repeat(MAX_ID_CHARS + 1)
    );
    let cases = [
        "not json",
        "",
        "null",
        "[]",
        r#"{"widgets":"recentNotes"}"#,
        r#"{"widgets":[{"id":"recentNotes"}]}"#,
        r#"{"widgets":[{"id":"recentNotes","shown":"yes"}]}"#,
        r#"{"widgets":[{"id":"recentNotes","shown":true,"size":"wide"}]}"#,
        r#"{"widgets":[],"columns":2}"#,
        r#"{"widgets":[{"id":"","shown":true}]}"#,
        r#"{"widgets":[{"id":"recent notes","shown":true}]}"#,
        r#"{"widgets":[{"id":"../x","shown":true}]}"#,
        r#"{"widgets":[{"id":"notizenÄ","shown":true}]}"#,
        r#"{"widgets":[{"id":"a","shown":true},{"id":"a","shown":false}]}"#,
        too_long.as_str(),
        too_many.as_str(),
    ];
    for stored in cases {
        let dir = temp_dir();
        let path = app_data(dir.path(), &[]);
        store(&path, stored);

        let view = load(&open(&path)).expect("load");

        assert_eq!(
            view,
            DashboardLayoutView {
                layout: DashboardLayout::default(),
                fell_back: true,
            },
            "{stored:?} must fall back"
        );
    }
}

#[test]
fn the_limits_themselves_are_accepted() {
    let longest = "a".repeat(MAX_ID_CHARS);
    let full: Vec<WidgetPlace> = (0..MAX_WIDGETS)
        .map(|at| place(&format!("w{at}"), at % 2 == 0))
        .collect();
    assert_eq!(check(&full), Ok(()));
    assert_eq!(check(&[place(&longest, true)]), Ok(()));
    assert_eq!(check(&[]), Ok(()));

    let dir = temp_dir();
    let path = app_data(dir.path(), &[]);
    let layout = DashboardLayout { widgets: full };
    save(&open(&path), &layout).expect("save");
    assert_eq!(load(&open(&path)).expect("load").layout, layout);
}

#[test]
fn what_the_page_sends_is_checked_while_it_is_read() {
    let ok: DashboardLayout =
        serde_json::from_str(r#"{"widgets":[{"id":"recentProjects","shown":false}]}"#)
            .expect("valid");
    assert_eq!(ok.widgets, vec![place("recentProjects", false)]);
    for refused in [
        r#"{"widgets":[{"id":"x y","shown":true}]}"#,
        r#"{"widgets":[{"id":"a","shown":true},{"id":"a","shown":true}]}"#,
        r#"{"widgets":[],"extra":1}"#,
    ] {
        assert!(
            serde_json::from_str::<DashboardLayout>(refused).is_err(),
            "{refused} must be refused"
        );
    }
}

#[test]
fn the_reason_never_holds_the_stored_value() {
    let secret = "secretNoteTitle";
    let error = check(&[place(secret, true), place(secret, true)]).expect_err("twice");
    assert!(!error.contains(secret));
    let error = check(&[place("secret note", true)]).expect_err("space");
    assert!(!error.contains("secret"));
}

#[test]
fn a_write_protected_database_reports_read_only_and_keeps_the_old_layout() {
    let dir = temp_dir();
    let path = app_data(dir.path(), &[]);
    store(&path, r#"{"widgets":[{"id":"recentNotes","shown":false}]}"#);
    // Opened after the file is protected; an earlier handle could still write.
    read_only(&path);
    let conn = Connection::open(&path).expect("database");

    assert!(matches!(save(&conn, &chosen()), Err(DbError::ReadOnly)));
    assert_eq!(
        load(&conn).expect("load").layout.widgets,
        vec![place("recentNotes", false)]
    );
}
