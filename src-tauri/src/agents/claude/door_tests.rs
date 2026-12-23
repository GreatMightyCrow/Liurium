//! The pipe of one session: only with its key, only once, only after the check (T17).

use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    sync::Arc,
    time::Duration,
};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::door::Doorway;
use crate::agents::{
    fake::{Fake, request},
    provider::Level,
    reading::Reader,
    session::{EventSink, Sessions},
};
use crate::storage::fs::ProjectRoot;
use crate::test_support::temp_dir;

/// A doorway whose events go to a session that ends with the test.
fn doorway(dir: &TempDir) -> Doorway {
    std::fs::write(dir.path().join("n.md"), "hello").expect("note");
    let root = ProjectRoot::open(dir.path()).expect("root");
    let reader = Arc::new(Reader::new(root, Box::new(|| Some(Vec::new()))));
    let (send, sink) = std::sync::mpsc::channel::<EventSink>();
    let fake = Fake::new(move |agent| {
        agent.started();
        send.send(agent.sink()).ok();
    });
    Sessions::default()
        .start(&fake, &request(Level::ReadOnly))
        .expect("started");
    let events = sink
        .recv_timeout(Duration::from_secs(20))
        .expect("the session's sink");
    Doorway::open(reader, None, events).expect("pipe")
}

fn knock(pipe: &str) -> Option<File> {
    for _ in 0..100 {
        if let Ok(file) = OpenOptions::new().read(true).write(true).open(pipe) {
            return Some(file);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

fn send(file: &mut File, value: &Value) {
    writeln!(file, "{value}").expect("written");
}

fn line(file: &File) -> Option<Value> {
    let mut text = String::new();
    BufReader::with_capacity(1, file)
        .read_line(&mut text)
        .ok()?;
    serde_json::from_str(&text).ok()
}

fn hello(key: &str) -> Value {
    json!({ "key": key, "who": { "folder": "", "name": "", "version": "" } })
}

#[test]
fn only_the_key_opens_it_and_only_for_one() {
    let dir = temp_dir();
    let door = doorway(&dir);
    let (pipe, key) = door.address.split_once(' ').expect("pipe and key");
    let mut stranger = knock(pipe).expect("open");
    send(&mut stranger, &hello("0000"));
    assert_eq!(line(&stranger), None, "not even an answer");
    drop(stranger);

    let mut helper = knock(pipe).expect("open again");
    send(&mut helper, &hello(key));
    assert_eq!(line(&helper), Some(json!("come")));

    let second = OpenOptions::new().read(true).write(true).open(pipe);
    assert!(second.is_err(), "one connection only");
    door.program_checked();
    send(
        &mut helper,
        &json!({ "id": 1, "tool": "read_file", "arguments": { "path": "n.md" } }),
    );
    let answer = line(&helper).expect("answer");
    assert!(
        answer["result"]["Ok"]
            .as_str()
            .expect("text")
            .contains("hello")
    );
    assert_eq!(door.asked(), 1);
}

#[test]
fn a_call_waits_until_the_program_was_checked() {
    let dir = temp_dir();
    let door = doorway(&dir);
    let (pipe, key) = door.address.split_once(' ').expect("pipe and key");
    let mut helper = knock(pipe).expect("open");
    send(&mut helper, &hello(key));
    line(&helper).expect("welcome");
    send(
        &mut helper,
        &json!({ "id": 1, "tool": "read_file", "arguments": { "path": "n.md" } }),
    );
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || tell.send(line(&helper)).ok());

    assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
    door.program_checked();

    let answer = told
        .recv_timeout(Duration::from_secs(20))
        .expect("in time")
        .expect("answer");
    assert!(answer["result"]["Ok"].is_string());
}

#[test]
fn a_program_that_was_never_checked_gets_nothing() {
    let dir = temp_dir();
    let door = doorway(&dir);
    let (pipe, key) = door.address.split_once(' ').expect("pipe and key");
    let mut helper = knock(pipe).expect("open");
    send(&mut helper, &hello(key));
    line(&helper).expect("welcome");
    send(
        &mut helper,
        &json!({ "id": 1, "tool": "read_file", "arguments": { "path": "n.md" } }),
    );

    let answer = line(&helper).expect("answer");

    assert!(answer["result"]["Err"].is_string(), "{answer}");
}

#[test]
fn it_closes_when_it_is_dropped() {
    let dir = temp_dir();
    let door = doorway(&dir);
    let pipe = door.address.split_once(' ').expect("pipe").0.to_owned();
    assert!(knock(&pipe).is_some());
    drop(door);
    for _ in 0..200 {
        if !std::path::Path::new(&pipe).exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the pipe is still there");
}
