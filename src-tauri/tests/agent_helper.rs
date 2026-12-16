//! `liurium.exe --agent-helper` as an agent's program starts it (M5-012). Only what it
//! answers by itself: `initialize` and calls would reach for a running Liurium, and
//! this must not be the user's own.

use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn the_program_speaks_mcp_over_stdin_and_stdout_and_ends_with_its_input() {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_liurium"))
        .arg("--agent-helper")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .expect("started");
    let mut input = helper.stdin.take().expect("input");
    input
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\r\n\n\
              {\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n",
        )
        .expect("written");
    drop(input);

    let started = Instant::now();
    let status = loop {
        if let Some(status) = helper.try_wait().expect("status") {
            break status;
        }
        if started.elapsed() > Duration::from_secs(20) {
            helper.kill().expect("killed");
            panic!("still running after its input ended");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success());

    let mut said = String::new();
    helper
        .stdout
        .take()
        .expect("output")
        .read_to_string(&mut said)
        .expect("text");
    let answers: Vec<serde_json::Value> = said
        .lines()
        .map(|line| serde_json::from_str(line).expect("one JSON value per line"))
        .collect();
    assert_eq!(answers.len(), 2, "{said}");
    assert_eq!(answers[0]["id"], 1);
    assert_eq!(answers[1]["id"], 2);
    assert!(answers[1]["result"]["tools"].is_array());

    let mut errors = String::new();
    helper
        .stderr
        .take()
        .expect("errors")
        .read_to_string(&mut errors)
        .expect("text");
    assert_eq!(errors, "", "nothing is logged");
}
