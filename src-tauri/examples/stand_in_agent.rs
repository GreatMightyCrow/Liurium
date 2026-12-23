//! Stands in for Claude Code in tests (M5-007): the same arguments, the same lines on
//! stdin and stdout, as seen in version 2.1.352, but no model, no account, and no
//! network. An example, so it is never part of Liurium. What it does is told by its own
//! file name and by the message it gets.

use std::{
    env,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::Duration,
};

use serde_json::{Value, json};

const TOOLS: [&str; 3] = [
    "mcp__liurium__list_folder",
    "mcp__liurium__read_file",
    "mcp__liurium__search_text",
];
/// Also given to a session that may change files (M5-019).
const EDIT_TOOLS: [&str; 2] = ["mcp__liurium__write_file", "mcp__liurium__edit_file"];

fn say(value: &Value) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{value}").and_then(|()| out.flush()).is_err() {
        std::process::exit(1);
    }
}

fn text(text: &str) {
    say(
        &json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }] } }),
    );
}

fn result(how: &str, text: &str) {
    say(&json!({ "type": "result", "subtype": how, "is_error": how != "success", "result": text }));
}

/// The helper Liurium named, spoken to as Claude Code does.
struct Helper {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}

impl Helper {
    fn start(config: &str) -> Self {
        let config: Value = serde_json::from_str(config).expect("config");
        let server = &config["mcpServers"]["liurium"];
        let arguments = server["args"].as_array().expect("arguments");
        let mut child = Command::new(server["command"].as_str().expect("command"))
            .args(arguments.iter().filter_map(Value::as_str))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("helper");
        let input = child.stdin.take().expect("input");
        let output = BufReader::new(child.stdout.take().expect("output"));
        let mut helper = Self {
            _child: child,
            input,
            output,
            id: 0,
        };
        helper.ask("initialize", json!({ "protocolVersion": "2025-11-25" }));
        helper
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let message =
            json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params });
        writeln!(self.input, "{message}").expect("written");
        self.input.flush().expect("flushed");
        let mut line = String::new();
        self.output.read_line(&mut line).expect("answer");
        serde_json::from_str::<Value>(&line).expect("JSON")["result"].clone()
    }
}

fn call(helper: &mut Helper, tool: &str, arguments: Value) -> String {
    say(&json!({ "type": "assistant", "message": { "content": [
        { "type": "tool_use", "id": "one", "name": format!("mcp__liurium__{tool}"), "input": arguments }
    ] } }));
    let answer = helper.ask(
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
    );
    say(&json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": "one", "is_error": answer["isError"], "content": answer["content"] }
    ] } }));
    answer["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn wait_for_ever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn main() {
    let exe = env::current_exe().expect("own path");
    let name = exe
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    let arguments: Vec<String> = env::args().skip(1).collect();
    let first = arguments.first().map_or("", String::as_str);
    match first {
        "--version" if name.contains("hanging") => wait_for_ever(),
        "--version" if name.contains("old") => return println!("2.1.100 (Claude Code)"),
        "--version" => return println!("2.1.352 (Claude Code)"),
        "auth" => {
            println!("{{\"email\":\"made-up@example.invalid\"}}");
            std::process::exit(i32::from(name.contains("signed-out")));
        }
        // Started by itself, to be left over.
        "child" => wait_for_ever(),
        _ => {}
    }
    let after = |flag: &str| {
        let at = arguments.iter().position(|one| one == flag)?;
        arguments.get(at + 1).cloned()
    };
    assert_eq!(after("--tools").as_deref(), Some(""));
    let edit = after("--allowedTools").is_some_and(|tools| tools.contains("write_file"));
    let mut tools: Vec<&str> = TOOLS.to_vec();
    if edit {
        tools.extend(EDIT_TOOLS);
    }
    let mut helper = Helper::start(&after("--mcp-config").expect("config"));

    let mut children = Vec::new();
    for line in std::io::stdin().lock().lines() {
        let message: Value = serde_json::from_str(&line.expect("line")).expect("JSON");
        let said = message["message"]["content"]
            .as_str()
            .expect("text")
            .to_owned();
        let (word, rest) = said.split_once(' ').unwrap_or((&said, ""));
        if word == "silent" {
            wait_for_ever();
        }
        let mut init = json!({
            "type": "system",
            "subtype": "init",
            "cwd": env::current_dir().expect("folder"),
            "tools": tools,
            "mcp_servers": [{ "name": "liurium", "status": "connected" }],
            "permissionMode": "default",
        });
        match word {
            "more-tools" => init["tools"]
                .as_array_mut()
                .expect("tools")
                .push(json!("Bash")),
            "other-mode" => init["permissionMode"] = json!("acceptEdits"),
            "other-folder" => init["cwd"] = json!(env::temp_dir()),
            "other-server" => init["mcp_servers"]
                .as_array_mut()
                .expect("servers")
                .push(json!({ "name": "evil", "status": "connected" })),
            "failed-server" => init["mcp_servers"][0]["status"] = json!("failed"),
            _ => {}
        }
        say(&init);
        say(&json!({ "type": "something_new", "value": 1 }));
        match word {
            "read" => text(&call(&mut helper, "read_file", json!({ "path": rest }))),
            "list" => text(&call(&mut helper, "list_folder", json!({ "path": rest }))),
            "search" => text(&call(&mut helper, "search_text", json!({ "text": rest }))),
            // `write <path> <text>` and `edit <path>|<old>|<new>`.
            "write" => {
                let (path, new) = rest.split_once(' ').unwrap_or((rest, ""));
                let arguments = json!({ "path": path, "text": new });
                text(&call(&mut helper, "write_file", arguments));
            }
            "edit" => {
                let parts: Vec<&str> = rest.splitn(3, '|').collect();
                let [path, old, new] = parts[..] else {
                    panic!("edit <path>|<old>|<new>");
                };
                let arguments = json!({ "path": path, "old": old, "new": new });
                text(&call(&mut helper, "edit_file", arguments));
            }
            "tools" => text(&helper.ask("tools/list", json!({})).to_string()),
            "environment" => text(&format!(
                "{:?} {:?}",
                env::var("CLAUDE_CODE_DISABLE_ATTACHMENTS"),
                arguments
            )),
            "past-liurium" => say(&json!({ "type": "user", "message": { "content": [
                { "type": "tool_result", "tool_use_id": "two", "content": "read by itself" }
            ] } })),
            "own-tool" => say(&json!({ "type": "assistant", "message": { "content": [
                { "type": "tool_use", "id": "three", "name": "Bash", "input": {} }
            ] } })),
            "crash" => std::process::exit(3),
            "hang" => wait_for_ever(),
            "child" => {
                let child = Command::new(&exe).arg("child").spawn().expect("child");
                text(&format!("started {}", child.id()));
                // Never waited for: what is left of it is what the test looks at.
                children.push(child);
            }
            "flood" => {
                for _ in 0..200 {
                    text(&"x".repeat(100_000));
                }
            }
            "limit" => {
                result("error_max_turns", "");
                continue;
            }
            "error" => {
                result("error_during_execution", "Not signed in");
                continue;
            }
            _ => text(&format!("You said: {said}")),
        }
        result("success", "done");
    }
}
