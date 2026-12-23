//! Lines as Claude Code 2.1.352 printed them against a stand-in for the API (M5-007,
//! step 0), shortened, and what a hostile or newer program might print.

use std::path::Path;

use serde_json::{Value, json};

use super::stream::Watch;
use crate::agents::{
    provider::{AgentEvent, Turn},
    session::Failure,
};
use crate::test_support::temp_dir;

fn init(room: &Path) -> Value {
    json!({
        "type": "system", "subtype": "init", "cwd": room,
        "session_id": "d5f77fc7-dd19-44ad-b1c8-24662aa2aeb2",
        "tools": ["mcp__liurium__list_folder", "mcp__liurium__read_file", "mcp__liurium__search_text"],
        "mcp_servers": [{ "name": "liurium", "status": "connected", "source": "dynamic" }],
        "model": "claude-opus-5-5", "permissionMode": "default", "slash_commands": [],
        "claude_code_version": "2.1.352", "agents": ["claude", "Explore"], "skills": [],
    })
}

/// The events as short words, as `AgentEvent` cannot be compared.
fn words(events: Vec<AgentEvent>) -> Vec<String> {
    events
        .into_iter()
        .map(|event| match event {
            AgentEvent::Started => "started".to_owned(),
            AgentEvent::Text(text) => format!("text {text}"),
            AgentEvent::Turn(Turn::Done) => "done".to_owned(),
            AgentEvent::Turn(turn) => format!("{turn:?}"),
            AgentEvent::Failed(Failure::NotAsAsked) => "not as asked".to_owned(),
            _ => "other".to_owned(),
        })
        .collect()
}

#[test]
fn a_recorded_answer_is_read() {
    let room = temp_dir();
    let mut watch = Watch::new(room.path().to_owned(), false);
    let mut line = |event: Value, asked| words(watch.line(&event.to_string(), asked));

    assert_eq!(line(init(room.path()), 0), ["started"]);
    let call = json!({ "type": "assistant", "message": { "content": [
        { "type": "tool_use", "id": "toolu_0", "name": "mcp__liurium__read_file", "input": { "path": "n.md" } }
    ] } });
    assert!(line(call, 0).is_empty());
    let answer = json!({ "type": "user", "message": { "role": "user", "content": [
        { "tool_use_id": "toolu_0", "type": "tool_result", "content": [{ "type": "text", "text": "x" }] }
    ] } });
    assert!(line(answer.clone(), 1).is_empty());
    let text = json!({ "type": "assistant", "message": { "content": [
        { "type": "thinking", "thinking": "hm" }, { "type": "text", "text": "fine" }
    ] } });
    assert_eq!(line(text, 1), ["text fine"]);
    let end =
        json!({ "type": "result", "subtype": "success", "is_error": false, "result": "fine" });
    assert_eq!(line(end, 1), ["done"]);
    // The next message: the first event again, and nothing new in it.
    assert!(line(init(room.path()), 1).is_empty());
    // An answer for which Liurium was never asked.
    assert_eq!(line(answer, 1), ["not as asked"]);
}

#[test]
fn a_first_event_that_differs_is_noticed_also_later_on() {
    let room = temp_dir();
    let other = temp_dir();
    let changes: [(&str, Value); 9] = [
        ("tools", json!([])),
        ("tools", json!(["mcp__liurium__read_file"])),
        (
            "tools",
            json!([
                "Bash",
                "mcp__liurium__list_folder",
                "mcp__liurium__read_file",
                "mcp__liurium__search_text"
            ]),
        ),
        ("permissionMode", json!("bypassPermissions")),
        ("permissionMode", Value::Null),
        ("mcp_servers", json!([])),
        (
            "mcp_servers",
            json!([{ "name": "evil", "status": "connected" }]),
        ),
        ("cwd", json!(other.path())),
        ("cwd", Value::Null),
    ];
    for (key, value) in changes {
        let mut watch = Watch::new(room.path().to_owned(), false);
        watch.line(&init(room.path()).to_string(), 0);
        let mut event = init(room.path());
        event[key] = value;
        assert_eq!(
            words(watch.line(&event.to_string(), 0)),
            ["not as asked"],
            "{key}"
        );
    }
}

#[test]
fn errors_keep_their_reason_and_say_it_once() {
    let room = temp_dir();
    let mut watch = Watch::new(room.path().to_owned(), false);
    let mut line = |event: Value| words(watch.line(&event.to_string(), 0));
    let failed = json!({ "type": "result", "subtype": "success", "is_error": true, "result": "Not signed in" });

    assert_eq!(line(failed.clone()), ["text Not signed in", "Failed"]);
    let text = json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "Not signed in" }] } });
    assert_eq!(line(text), ["text Not signed in"]);
    assert_eq!(line(failed), ["Failed"]);
    let limit = json!({ "type": "result", "subtype": "error_max_turns", "is_error": true });
    assert_eq!(line(limit), ["Limit"]);
}

#[test]
fn anything_unknown_or_broken_is_ignored() {
    let room = temp_dir();
    let mut watch = Watch::new(room.path().to_owned(), false);
    for line in [
        "",
        "Warning: something",
        "{\"type\":\"resu",
        "[]",
        "null",
        "7",
        "{}",
        "{\"type\":7}",
        "{\"type\":\"rate_limit_event\"}",
        "{\"type\":\"system\",\"subtype\":\"api_retry\"}",
        "{\"type\":\"assistant\"}",
        "{\"type\":\"assistant\",\"message\":{\"content\":\"text\"}}",
        "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":7}]}}",
        "{\"type\":\"user\",\"message\":{\"content\":\"replayed\"}}",
    ] {
        assert!(watch.line(line, 0).is_empty(), "{line}");
    }
}
