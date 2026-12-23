//! What Claude Code prints, one JSON value per line. Reads only what Liurium needs and
//! ignores every event it does not know (ADR-0024). It is also the third layer of the
//! Agent Threat Model: a program that does not run as it was told ends the session.

use std::path::PathBuf;

use serde_json::Value;

use super::door::{SERVER, tool_names};
use crate::agents::{
    provider::{AgentEvent, Turn},
    session::Failure,
};
use crate::storage::fs::same_path;

pub struct Watch {
    /// The empty folder it was started in.
    room: PathBuf,
    /// It was given the tools that change files (M5-019).
    edit: bool,
    started: bool,
    /// Tool calls that came back with an answer.
    answered: usize,
    /// The last text, which the end of an answer repeats.
    last: String,
}

impl Watch {
    pub fn new(room: PathBuf, edit: bool) -> Self {
        Self {
            room,
            edit,
            started: false,
            answered: 0,
            last: String::new(),
        }
    }

    /// The events in one line. `asked`: how many calls have reached Liurium so far.
    pub fn line(&mut self, line: &str, asked: usize) -> Vec<AgentEvent> {
        // Not JSON: a message of the program's own, which nobody asked for.
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let kind = event["type"].as_str().unwrap_or_default();
        match (kind, event["subtype"].as_str().unwrap_or_default()) {
            ("system", "init") => {
                if !self.as_asked(&event) {
                    return vec![AgentEvent::Failed(Failure::NotAsAsked)];
                }
                // It comes again with every message.
                if std::mem::replace(&mut self.started, true) {
                    Vec::new()
                } else {
                    vec![AgentEvent::Started]
                }
            }
            ("assistant", _) => self.assistant(&event),
            ("user", _) => {
                self.answered += blocks(&event)
                    .filter(|block| block["type"] == "tool_result" && block["is_error"] != true)
                    .count();
                if self.answered > asked {
                    return vec![AgentEvent::Failed(Failure::NotAsAsked)];
                }
                Vec::new()
            }
            ("result", how) => {
                let turn = match how {
                    "success" if event["is_error"] != true => Turn::Done,
                    "error_max_turns" => Turn::Limit,
                    _ => Turn::Failed,
                };
                let mut events = Vec::new();
                // With an error, the reason may stand only here.
                if let Some(text) = event["result"].as_str()
                    && turn == Turn::Failed
                    && !text.trim().is_empty()
                    && text != self.last
                {
                    events.push(AgentEvent::Text(text.to_owned()));
                }
                self.last.clear();
                events.push(AgentEvent::Turn(turn));
                events
            }
            _ => Vec::new(),
        }
    }

    fn assistant(&mut self, event: &Value) -> Vec<AgentEvent> {
        let names = tool_names(self.edit);
        let mut events = Vec::new();
        for block in blocks(event) {
            match block["type"].as_str() {
                Some("text") => {
                    let text = block["text"].as_str().unwrap_or_default();
                    if !text.trim().is_empty() {
                        text.clone_into(&mut self.last);
                        events.push(AgentEvent::Text(text.to_owned()));
                    }
                }
                Some("tool_use") if !names.iter().any(|name| block["name"] == name.as_str()) => {
                    events.push(AgentEvent::Failed(Failure::NotAsAsked));
                }
                _ => {}
            }
        }
        events
    }

    /// Exactly Liurium's tools and server, asking for everything, in the empty folder.
    fn as_asked(&self, event: &Value) -> bool {
        let mut tools: Vec<&str> = list(&event["tools"]).filter_map(Value::as_str).collect();
        let mut wanted = tool_names(self.edit);
        tools.sort_unstable();
        wanted.sort_unstable();
        let servers: Vec<&Value> = list(&event["mcp_servers"]).collect();
        let folder = event["cwd"].as_str().map(PathBuf::from);
        tools == wanted
            && event["permissionMode"] == "default"
            && matches!(servers[..], [one] if one["name"] == SERVER && one["status"] == "connected")
            && folder.is_some_and(|folder| same_path(&folder, &self.room).unwrap_or(false))
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn blocks(event: &Value) -> impl Iterator<Item = &Value> {
    list(&event["message"]["content"])
}
