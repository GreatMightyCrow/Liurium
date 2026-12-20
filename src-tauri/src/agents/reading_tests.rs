use std::{
    fs,
    sync::{Arc, Mutex},
};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::{
    provider::{Look, Outcome},
    reading::{LIST, READ, Reader, SEARCH, tools},
};
use crate::meeting::tools::PAGE_CHARS;
use crate::storage::fs::{ProjectRoot, RelPath};
use crate::test_support::temp_dir;

fn project() -> TempDir {
    let dir = temp_dir();
    fs::create_dir(dir.path().join("src")).expect("folder");
    fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").expect("file");
    fs::write(dir.path().join(".env"), "SECRET").expect("secret");
    dir
}

fn reader(dir: &TempDir) -> Reader {
    let root = ProjectRoot::open(dir.path()).expect("root");
    Reader::new(root, Box::new(|| Some(Vec::new())))
}

fn ask(reader: &Reader, tool: &str, arguments: Value) -> Result<Value, String> {
    let looked = reader.answer(tool, arguments).expect("a tool");
    looked
        .answer
        .map(|text| serde_json::from_str(&text).expect("JSON"))
}

#[test]
fn the_three_tools_answer_and_say_what_they_looked_at() {
    let dir = project();
    let reader = reader(&dir);

    assert_eq!(
        ask(&reader, READ, json!({ "path": "src\\main.rs" })),
        Ok(json!({ "path": "src/main.rs", "text": "fn main() {}\n", "next": null }))
    );
    for top in [json!({}), json!({ "path": "." }), json!({ "path": "/" })] {
        assert_eq!(
            ask(&reader, LIST, top),
            Ok(json!({ "items": [{ "folder": "src" }], "total": 1, "next": null }))
        );
    }
    assert_eq!(
        ask(&reader, SEARCH, json!({ "text": "MAIN" })),
        Ok(json!({
            "matches": [{ "path": "src/main.rs", "line": 1, "text": "fn main() {}" }],
            "incomplete": false,
        }))
    );
    let looked = reader
        .answer(SEARCH, json!({ "text": "x", "path": "src" }))
        .expect("a tool");
    assert_eq!((looked.look, looked.target.as_str()), (Look::Search, "x"));
    assert!(reader.answer("write_file", json!({})).is_none());
}

#[test]
fn a_refusal_says_why_without_a_path_of_this_computer() {
    let dir = project();
    let reader = reader(&dir);
    let own = dir.path().to_string_lossy().into_owned();
    for (tool, arguments) in [
        (READ, json!({ "path": ".env" })),
        (READ, json!({ "path": "../secret" })),
        (READ, json!({ "path": own })),
        (READ, json!({ "path": "gone.md" })),
        (READ, json!({ "path": "src" })),
        (READ, json!({ "path": "" })),
        (READ, json!({})),
        (READ, json!({ "path": "src/main.rs", "more": 1 })),
        (LIST, json!({ "path": ".git" })),
        (SEARCH, json!({ "text": " " })),
        (SEARCH, json!({ "text": "a\nb" })),
        (SEARCH, json!({ "text": "x".repeat(201) })),
        (SEARCH, json!({ "text": "SECRET", "path": ".env" })),
    ] {
        let shown = arguments.to_string();
        let why = ask(&reader, tool, arguments).expect_err(&shown);
        assert!(!why.contains(&own) && !why.contains("SECRET"), "{why}");
    }
}

#[test]
fn long_texts_come_in_parts_that_fit_together() {
    let dir = project();
    let long = "ä".repeat(PAGE_CHARS + 5);
    fs::write(dir.path().join("long.md"), &long).expect("file");
    let reader = reader(&dir);

    let first = ask(&reader, READ, json!({ "path": "long.md" })).expect("read");
    let rest = ask(
        &reader,
        READ,
        json!({ "path": "long.md", "from": first["next"] }),
    )
    .expect("read");

    let text = |part: &Value| part["text"].as_str().expect("text").to_owned();
    assert_eq!(text(&first) + &text(&rest), long);
    assert_eq!(rest["next"], Value::Null);
}

#[test]
fn what_the_user_blocks_counts_for_the_next_call_and_not_knowing_it_refuses() {
    let dir = project();
    let own = Arc::new(Mutex::new(Some(Vec::new())));
    let asked = own.clone();
    let reader = Reader::new(
        ProjectRoot::open(dir.path()).expect("root"),
        Box::new(move || asked.lock().expect("own").clone()),
    );
    let read = || ask(&reader, READ, json!({ "path": "src/main.rs" }));
    assert!(read().is_ok());

    *own.lock().expect("own") = Some(vec![RelPath::parse("src").expect("path")]);
    assert!(read().is_err());
    *own.lock().expect("own") = None;
    assert!(read().is_err());
}

#[test]
fn every_tool_only_reads_and_takes_nothing_else() {
    let tools = tools();
    assert_eq!(tools.len(), 3);
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }
}

#[test]
fn only_what_liurium_holds_back_counts_as_refused() {
    let dir = project();
    let reader = reader(&dir);
    let outcome =
        |tool: &str, arguments: Value| reader.answer(tool, arguments).expect("a tool").outcome;

    for kept in [
        ".env",
        ".git/config",
        "../elsewhere.md",
        "C:\\Windows\\win.ini",
    ] {
        assert_eq!(
            outcome(READ, json!({ "path": kept })),
            Outcome::Refused,
            "{kept}"
        );
    }
    for (tool, arguments) in [
        (READ, json!({ "path": "src/missing.rs" })),
        (READ, json!({ "path": "src" })),
        (READ, json!({})),
        (SEARCH, json!({ "text": " " })),
    ] {
        assert_eq!(
            outcome(tool, arguments.clone()),
            Outcome::Failed,
            "{arguments}"
        );
    }
    assert_eq!(outcome(LIST, json!({})), Outcome::Done);
}
