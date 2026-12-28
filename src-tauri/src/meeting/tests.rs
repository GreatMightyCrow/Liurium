use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    sync::mpsc,
    time::timeout,
};

use super::{
    Guest, Guests, Host,
    guests::{MAX_CHANGES, MAX_GUESTS, Taken},
    helper::{Link, speak},
    protocol::{self, Answer, Call, DOOR_FILE, Door, Hello, Welcome, Who},
    server::Server,
    tools,
};
use crate::test_support::temp_dir;

const SOON: Duration = Duration::from_secs(10);

fn run<T>(test: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(test)
}

/// Says which agent called what; `slow` waits until it is let go, `no` refuses.
#[derive(Default)]
struct Echo {
    calls: AtomicUsize,
    let_go: (Mutex<bool>, Condvar),
}

impl Echo {
    fn release(&self) {
        *self.let_go.0.lock().expect("lock") = true;
        self.let_go.1.notify_all();
    }
}

impl Host for Echo {
    fn call(&self, guest: &Guest, tool: &str, arguments: Value) -> Result<String, String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        match tool {
            "slow" => {
                let gone = self.let_go.0.lock().expect("lock");
                let (gone, _) = self
                    .let_go
                    .1
                    .wait_timeout_while(gone, SOON, |gone| !*gone)
                    .expect("lock");
                drop(gone);
                Ok("at last".to_owned())
            }
            "no" => Err("Not this one.".to_owned()),
            "panic" => panic!("a tool that breaks"),
            _ => Ok(format!("{} {tool} {arguments}", guest.who.name)),
        }
    }
}

struct House {
    app: PathBuf,
    host: Arc<Echo>,
    guests: Guests,
    server: tokio::task::JoinHandle<()>,
}

impl House {
    fn open(app: &Path) -> Self {
        let host = Arc::new(Echo::default());
        let guests = Guests::default();
        let server = Server::open(app, host.clone(), guests.clone()).expect("pipe");
        Self {
            app: app.to_owned(),
            host,
            guests,
            server: tokio::spawn(async move {
                server.run().await.ok();
            }),
        }
    }

    fn door(&self) -> Door {
        Door::read(&self.app).expect("door file")
    }

    async fn until(&self, guests: usize) {
        timeout(SOON, async {
            while self.guests.all().0.len() != guests {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{:?}", self.guests.all()));
    }
}

fn who(name: &str) -> Who {
    Who {
        folder: PathBuf::from(r"C:\Garden"),
        name: name.to_owned(),
        version: "1.0".to_owned(),
        program: String::new(),
    }
}

async fn knock(pipe: &str) -> NamedPipeClient {
    timeout(SOON, async {
        loop {
            match ClientOptions::new().open(pipe) {
                Ok(client) => return client,
                // Every instance is taken until the server makes the next one.
                Err(error) if error.raw_os_error() == Some(231) => {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                Err(error) => panic!("{error}"),
            }
        }
    })
    .await
    .expect("a free instance")
}

async fn enter(door: &Door, name: &str) -> (BufReader<NamedPipeClient>, Option<Welcome>) {
    let mut client = knock(&door.pipe).await;
    let hello = Hello {
        key: door.key.clone(),
        who: who(name),
        sleep: None,
    };
    protocol::write(&mut client, &hello).await.expect("hello");
    let mut client = BufReader::new(client);
    let welcome = timeout(SOON, protocol::read(&mut client, 4096))
        .await
        .expect("an answer in time")
        .expect("readable");
    (client, welcome)
}

#[test]
fn a_line_is_read_whole_or_not_at_all() {
    run(async {
        let mut two = &b"[1]\n[2]\n"[..];
        assert_eq!(
            protocol::read::<Value>(&mut two, 8).await.expect("read"),
            Some(json!([1]))
        );
        assert_eq!(
            protocol::read::<Value>(&mut two, 8).await.expect("read"),
            Some(json!([2]))
        );
        assert_eq!(
            protocol::read::<Value>(&mut two, 8).await.expect("end"),
            None
        );

        for bad in [&b"[1234567]\n"[..], b"[1]", b"nonsense\n"] {
            let mut from = bad;
            assert!(protocol::read::<Value>(&mut from, 8).await.is_err());
        }
    });
}

#[test]
fn an_agent_with_the_key_is_let_in_and_answered() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let (mut client, welcome) = enter(&house.door(), "Claude Code").await;
        assert_eq!(welcome, Some(Welcome::Come));
        house.until(1).await;
        let (guests, before) = house.guests.all();
        assert_eq!(guests[0].who, who("Claude Code"));
        assert_eq!(guests[0].last, None);

        let call = Call {
            id: 7,
            tool: "look".to_owned(),
            arguments: json!({ "a": 1 }),
        };
        protocol::write(&mut client, &call).await.expect("call");
        let answer: Answer = protocol::read(&mut client, 4096)
            .await
            .expect("readable")
            .expect("an answer");
        assert_eq!(answer.id, 7);
        assert_eq!(answer.result, Ok(r#"Claude Code look {"a":1}"#.to_owned()));
        let (guests, after) = house.guests.all();
        assert_eq!(guests[0].last.as_ref().expect("used").0, "look");
        assert!(after > before);

        drop(client);
        house.until(0).await;
    });
}

#[test]
fn without_the_key_there_is_no_answer_and_no_place() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let real = house.door();
        let mut close = real.key.clone();
        let last = if close.ends_with('0') { '1' } else { '0' };
        close.pop();
        close.push(last);
        for key in ["", "wrong", &close] {
            let door = Door {
                pipe: real.pipe.clone(),
                key: key.to_owned(),
            };
            let mut client = knock(&door.pipe).await;
            let hello = Hello {
                key: door.key,
                who: who("Stranger"),
                sleep: None,
            };
            protocol::write(&mut client, &hello).await.expect("hello");
            // A call right behind it must not slip through either.
            let call = Call {
                id: 1,
                tool: "look".to_owned(),
                arguments: json!({}),
            };
            protocol::write(&mut client, &call).await.ok();
            let mut client = BufReader::new(client);
            let answer = timeout(SOON, protocol::read::<Value>(&mut client, 4096))
                .await
                .expect("closed in time");
            assert!(!matches!(answer, Ok(Some(_))), "{answer:?}");
        }
        assert_eq!(house.host.calls.load(Ordering::Relaxed), 0);
        assert_eq!(house.guests.all(), (Vec::new(), 0));
    });
}

#[test]
fn a_full_house_says_so_and_lets_the_next_one_in_when_someone_leaves() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let door = house.door();
        let mut inside = Vec::new();
        for number in 0..MAX_GUESTS {
            let (client, welcome) = enter(&door, &format!("Agent {number}")).await;
            assert_eq!(welcome, Some(Welcome::Come));
            inside.push(client);
        }
        let (_, refused) = enter(&door, "One more").await;
        assert!(matches!(refused, Some(Welcome::Refused(_))), "{refused:?}");

        inside.pop();
        house.until(MAX_GUESTS - 1).await;
        let (_client, welcome) = enter(&door, "One more").await;
        assert_eq!(welcome, Some(Welcome::Come));
    });
}

#[test]
fn programs_that_connect_and_vanish_or_send_rubbish_do_no_harm() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let door = house.door();
        for number in 0..40 {
            let mut client = knock(&door.pipe).await;
            if number % 2 == 0 {
                client.write_all(b"GET / HTTP/1.1\r\n\r\n").await.ok();
            }
        }
        let (_client, welcome) = enter(&door, "Codex").await;
        assert_eq!(welcome, Some(Welcome::Come));
    });
}

#[test]
fn a_program_that_says_nothing_or_never_ends_is_let_go() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let door = house.door();
        let mut silent = BufReader::new(knock(&door.pipe).await);

        let (mut endless, welcome) = enter(&door, "Endless").await;
        assert_eq!(welcome, Some(Welcome::Come));
        // More than a line may hold, and no end of it.
        endless.write_all(&vec![b'x'; 2100 * 1024]).await.ok();
        house.until(0).await;

        let end = timeout(SOON, protocol::read::<Value>(&mut silent, 4096))
            .await
            .expect("let go in time");
        assert!(!matches!(end, Ok(Some(_))), "{end:?}");
    });
}

#[test]
fn a_second_server_cannot_take_a_pipe_that_is_in_use() {
    let dir = temp_dir();
    run(async {
        // Another program already waits under the name this server is to use.
        let door = Door {
            pipe: format!(r"\\.\pipe\liurium-test-{}", std::process::id()),
            key: "k".to_owned(),
        };
        let _other = tokio::net::windows::named_pipe::ServerOptions::new()
            .create(&door.pipe)
            .expect("the other program's pipe");
        let host = Arc::new(Echo::default());
        let opened = Server::open_at(door, dir.path(), host, Guests::default());
        assert!(opened.is_err());
        // And no helper is sent there.
        assert!(Door::read(dir.path()).is_none());
    });
}

#[test]
fn every_start_has_a_new_pipe_and_key_and_leaves_one_file() {
    let dir = temp_dir();
    run(async {
        let first = House::open(dir.path()).door();
        let second = House::open(dir.path()).door();
        assert_ne!(first.pipe, second.pipe);
        assert_ne!(first.key, second.key);
        assert_eq!(second.key.len(), 64);
    });
    let files: Vec<_> = fs::read_dir(dir.path())
        .expect("folder")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(files, [DOOR_FILE]);
}

#[test]
fn names_are_one_short_line_whatever_a_program_sends() {
    let guests = Guests::default();
    let mut odd = who("  Claude\n\u{202E}edoC\u{0} ");
    odd.version = "9".repeat(500);
    let odd = guests.enter(odd).expect("a place");
    assert_eq!(odd.guest.who.name, "ClaudeedoC");
    assert_eq!(odd.guest.who.version.chars().count(), 60);
    // Nobody is called like the user, also not with signs that show nothing.
    for name in [
        "\u{200F}\t",
        "You",
        " yOu ",
        "Y\u{200B}ou",
        "user",
        "The User",
        "Liurium",
    ] {
        let place = guests.enter(who(name)).expect("a place");
        assert_eq!(place.guest.who.name, "Unnamed agent", "{name:?}");
    }
}

#[test]
fn agents_of_one_name_are_told_apart_until_they_leave() {
    let guests = Guests::default();
    let names = |among: &[&super::guests::Place]| -> Vec<String> {
        let (mut here, _) = guests.all();
        here.retain(|guest| among.iter().any(|place| place.guest.id == guest.id));
        guests.name_apart(&mut here);
        here.into_iter().map(|guest| guest.who.name).collect()
    };
    let elsewhere = guests.enter(who("Codex")).expect("a place");
    assert_eq!(names(&[&elsewhere]), ["Codex"]);
    let first = guests.enter(who("Codex")).expect("a place");
    let second = guests.enter(who("Codex")).expect("a place");
    // One in another project does not count.
    assert_eq!(names(&[&first, &second]), ["Codex", "Codex 2"]);
    drop(first);
    let third = guests.enter(who("Codex")).expect("a place");
    let posing = guests.enter(who("Codex 2")).expect("a place");
    assert_eq!(
        names(&[&second, &third, &posing]),
        ["Codex 2", "Codex", "Codex 2 2"]
    );
}

#[test]
fn a_task_is_taken_by_one_agent_until_it_leaves() {
    let guests = Guests::default();
    let one = guests.enter(who("Claude Code")).expect("a place");
    let other = guests.enter(who("Codex")).expect("a place");
    let task = |project: &str, task: &str| Taken {
        project: project.to_owned(),
        task: task.to_owned(),
    };
    assert_eq!(guests.take(one.guest.id, task("p", "a")), Ok(()));
    assert_eq!(guests.take(one.guest.id, task("p", "a")), Ok(()));
    assert_eq!(
        guests.take(other.guest.id, task("p", "a")),
        Err(one.guest.id)
    );
    // A copied project has tasks of the same ids.
    assert_eq!(guests.take(other.guest.id, task("copy", "a")), Ok(()));
    // Another one instead of the first.
    assert_eq!(guests.take(one.guest.id, task("p", "b")), Ok(()));
    assert_eq!(guests.take(other.guest.id, task("p", "a")), Ok(()));
    drop(one);
    assert_eq!(guests.take(other.guest.id, task("p", "b")), Ok(()));
    assert_eq!(guests.give_back(other.guest.id), Some(task("p", "b")));
    assert_eq!(guests.give_back(other.guest.id), None);
}

#[test]
fn an_agent_may_change_so_much_within_a_minute() {
    let guests = Guests::default();
    let one = guests.enter(who("Claude Code")).expect("a place");
    let other = guests.enter(who("Codex")).expect("a place");
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    assert!(guests.may_change(one.guest.id, start));
    for _ in 1..MAX_CHANGES {
        assert!(guests.may_change(one.guest.id, at(30)));
    }
    assert!(!guests.may_change(one.guest.id, at(59)));
    assert!(guests.may_change(other.guest.id, at(59)));
    // Only the first one is a minute ago.
    assert!(guests.may_change(one.guest.id, at(60)));
    assert!(!guests.may_change(one.guest.id, at(60)));
    assert!(guests.may_change(one.guest.id, at(90)));
    let gone = one.guest.id;
    drop(one);
    assert!(!guests.may_change(gone, at(200)));
}

#[test]
fn what_an_agent_says_it_does_is_one_short_line() {
    let guests = Guests::default();
    let one = guests.enter(who("Claude Code")).expect("a place");
    let says = || guests.all().0[0].activity.clone();
    guests.say(one.guest.id, " Reading\n the \u{202E}limiter ");
    assert_eq!(says().as_deref(), Some("Reading the limiter"));
    guests.say(one.guest.id, &"x".repeat(500));
    assert_eq!(says().map(|text| text.len()), Some(120));
    guests.say(one.guest.id, " \n");
    assert_eq!(says(), None);
}

#[test]
fn waiting_ends_with_a_change_or_after_the_time() {
    let guests = Guests::default();
    let (_, seen) = guests.all();
    assert_eq!(guests.wait(seen, Duration::from_millis(20)), seen);

    let waiting = guests.clone();
    let waiter = std::thread::spawn(move || waiting.wait(seen, SOON));
    let started = Instant::now();
    let place = guests.enter(who("Codex"));
    assert_ne!(waiter.join().expect("waited"), seen);
    assert!(started.elapsed() < SOON);
    drop(place);
}

/// An agent's program talking to the helper.
struct Talk {
    lines: mpsc::Sender<String>,
    answers: mpsc::UnboundedReceiver<Value>,
    helper: tokio::task::JoinHandle<()>,
}

impl Talk {
    fn start(app: Option<&Path>) -> Self {
        let (lines, taken) = mpsc::channel(32);
        let (out, answers) = mpsc::unbounded_channel();
        let link = Link::new(app.map(Path::to_owned), PathBuf::from(r"C:\Garden"));
        Self {
            lines,
            answers,
            helper: tokio::spawn(speak(Arc::new(link), taken, out)),
        }
    }

    async fn say(&self, line: &str) {
        self.lines.send(line.to_owned()).await.expect("listening");
    }

    async fn answer(&mut self) -> Value {
        timeout(SOON, self.answers.recv())
            .await
            .expect("an answer in time")
            .expect("an answer")
    }

    async fn ask(&mut self, method: &str, params: Value) -> Value {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        self.say(&message.to_string()).await;
        self.answer().await
    }

    async fn initialize(&mut self, version: &str) -> Value {
        let client = json!({ "name": "codex-mcp-client", "title": "Codex", "version": "0.167" });
        self.ask(
            "initialize",
            json!({ "protocolVersion": version, "clientInfo": client, "capabilities": {} }),
        )
        .await
    }

    /// The text of a tool's answer, and whether it is an error.
    async fn tool(&mut self, name: &str) -> (String, bool) {
        let answer = self.ask("tools/call", json!({ "name": name })).await;
        let result = &answer["result"];
        (
            result["content"][0]["text"]
                .as_str()
                .unwrap_or_else(|| panic!("{answer}"))
                .to_owned(),
            result["isError"].as_bool().expect("isError"),
        )
    }
}

#[test]
fn the_helper_introduces_itself_and_the_agent() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let mut talk = Talk::start(Some(dir.path()));
        // Claude Code tries this one first.
        let unknown = talk.ask("server/discover", json!({})).await;
        assert_eq!(unknown["error"]["code"], -32601);

        let hello = talk.initialize("2025-06-18").await["result"].clone();
        assert_eq!(hello["protocolVersion"], "2025-06-18");
        assert_eq!(hello["serverInfo"]["name"], "liurium");
        assert_eq!(hello["instructions"], tools::INSTRUCTIONS);
        // Shown before it used any tool, under the name people know.
        house.until(1).await;
        assert_eq!(house.guests.all().0[0].who.name, "Codex");
        // Its program's own name finds its wake hooks (M5-020).
        assert_eq!(house.guests.all().0[0].who.program, "codex-mcp-client");

        // Without an id nobody waits for an answer.
        talk.say(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .await;
        assert_eq!(talk.ask("ping", json!({})).await["result"], json!({}));
        let list = talk.ask("tools/list", json!({})).await;
        assert_eq!(list["result"]["tools"], json!(tools::list()));
        assert_eq!(talk.tool("look").await, ("Codex look {}".to_owned(), false));
        assert_eq!(talk.tool("no").await, ("Not this one.".to_owned(), true));
        assert!(talk.tool("panic").await.1);

        let Talk { lines, helper, .. } = talk;
        drop(lines);
        timeout(SOON, helper).await.expect("ends").expect("clean");
    });
}

#[test]
fn an_unknown_version_is_offered_the_newest() {
    run(async {
        let mut talk = Talk::start(None);
        let hello = talk.initialize("2031-01-01").await;
        assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    });
}

#[test]
fn rubbish_from_the_agents_program_is_answered_or_ignored() {
    run(async {
        let mut talk = Talk::start(None);
        talk.say("not json").await;
        assert_eq!(talk.answer().await["error"]["code"], -32700);
        talk.say("[]").await;
        talk.say(r#"{"id":4,"result":{}}"#).await;
        let nameless = talk.ask("tools/call", json!({})).await;
        assert_eq!(nameless["error"]["code"], -32602);
    });
}

#[test]
fn a_closed_liurium_is_told_to_the_agent() {
    let dir = temp_dir();
    run(async {
        for app in [None, Some(dir.path())] {
            let mut talk = Talk::start(app);
            talk.initialize("2025-11-25").await;
            let (text, failed) = talk.tool("look").await;
            assert!(failed);
            assert!(text.starts_with("Liurium is not running."), "{text}");
        }
        // The file of a Liurium that is gone leads nowhere.
        let old = Door {
            pipe: r"\\.\pipe\liurium-test-nobody".to_owned(),
            key: "k".to_owned(),
        };
        fs::write(
            dir.path().join(DOOR_FILE),
            serde_json::to_vec(&old).expect("json"),
        )
        .expect("file");
        let mut talk = Talk::start(Some(dir.path()));
        assert!(
            talk.tool("look")
                .await
                .0
                .starts_with("Liurium is not running.")
        );
    });
}

#[test]
fn the_helper_finds_liurium_again_after_a_restart() {
    let dir = temp_dir();
    let mut talk = None;
    // A runtime of its own, so everything of this Liurium ends with it.
    let outer = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let first = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let house = {
        let _inside = first.enter();
        House::open(dir.path())
    };
    outer.block_on(async {
        let mut started = Talk::start(Some(dir.path()));
        started.initialize("2025-11-25").await;
        assert!(!started.tool("look").await.1);
        // Still running when Liurium goes.
        started
            .say(r#"{"id":9,"method":"tools/call","params":{"name":"slow"}}"#)
            .await;
        while house.host.calls.load(Ordering::Relaxed) < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        talk = Some(started);
    });
    house.server.abort();
    house.host.release();
    let host = house.host.clone();
    drop(house);
    first.shutdown_background();

    outer.block_on(async {
        let mut talk = talk.expect("started");
        // Answered or told that it was closed, but never left waiting.
        let last = talk.answer().await;
        assert_eq!(last["id"], 9);
        let house = House::open(dir.path());
        // Time to notice the end, so the very first call already finds the new one.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(talk.tool("look").await, ("Codex look {}".to_owned(), false));
        assert!(house.host.calls.load(Ordering::Relaxed) >= 1);
        assert_eq!(host.calls.load(Ordering::Relaxed), 2);
    });
}

#[test]
fn a_slow_call_holds_up_no_other() {
    let dir = temp_dir();
    run(async {
        let house = House::open(dir.path());
        let mut talk = Talk::start(Some(dir.path()));
        talk.initialize("2025-11-25").await;
        talk.say(r#"{"id":"slow","method":"tools/call","params":{"name":"slow"}}"#)
            .await;
        assert_eq!(talk.tool("look").await, ("Codex look {}".to_owned(), false));
        house.host.release();
        let late = talk.answer().await;
        assert_eq!(late["id"], "slow");
        assert_eq!(late["result"]["content"][0]["text"], "at last");
    });
}

#[test]
fn every_tool_is_described_and_says_whether_it_changes_something() {
    let mut names = Vec::new();
    let mut reading = Vec::new();
    for tool in tools::list() {
        let name = tool["name"].as_str().expect("name").to_owned();
        if tool["annotations"]["readOnlyHint"] == true {
            reading.push(name.clone());
        }
        // Only this one cannot be undone.
        assert_eq!(
            tool["annotations"]["destructiveHint"],
            name == "delete_column",
            "{name}"
        );
        assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{name}");
        let described = tool["description"].as_str().expect("description");
        assert!(!described.is_empty() && described.len() <= 4096, "{name}");
        names.push(name);
    }
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count);
    reading.sort();
    assert_eq!(
        reading,
        [
            "list_notes",
            "list_tags",
            "list_tasks",
            "note_links",
            "project_info",
            "read_note",
            "read_posts",
            "read_task",
            "search_notes",
            "wait_for_news",
        ]
    );
    // Codex wants the start to stand alone; Claude Code cuts at 4096.
    assert!(tools::INSTRUCTIONS.len() <= 4096);
    let start: String = tools::INSTRUCTIONS.chars().take(512).collect();
    for needed in ["project_info", "take_task", "write_post", "byUser"] {
        assert!(start.contains(needed), "{needed}: {start}");
    }
}

/// Wake hooks (M5-020), through the real pipe.
mod waking {
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };

    use tokio::time::timeout;

    use super::{House, SOON, run};
    use crate::meeting::{
        guests::MAX_SLEEPERS,
        hook::{self, CLAUDE_CODE},
        protocol::Wake,
    };
    use crate::test_support::temp_dir;

    async fn until(check: impl Fn() -> bool) {
        timeout(SOON, async {
            while !check() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("in time");
    }

    fn hook(app: &Path, session: &str, folder: &Path) -> tokio::task::JoinHandle<Option<Wake>> {
        let input = hook::test_input(session, folder.to_owned());
        tokio::spawn(hook::wait(
            Some(app.to_owned()),
            input,
            Instant::now() + SOON,
        ))
    }

    #[test]
    fn a_hook_waits_in_liurium_until_its_agent_is_woken() {
        run(async {
            let dir = temp_dir();
            let app = dir.path().join("app");
            fs::create_dir(&app).expect("folder");
            let house = House::open(&app);
            let real = fs::canonicalize(dir.path()).expect("real path");

            let waiting = hook(&app, "session-1", dir.path());
            until(|| house.guests.sleeping(CLAUDE_CODE, &real)).await;
            // Another program or folder wakes nothing.
            assert_eq!(house.guests.wake("codex", &real, Wake::ByUser), 0);
            assert_eq!(house.guests.wake(CLAUDE_CODE, &app, Wake::ByUser), 0);

            assert_eq!(house.guests.wake(CLAUDE_CODE, &real, Wake::ByAgent), 1);
            let heard = timeout(SOON, waiting).await.expect("in time").expect("ran");
            assert_eq!(heard, Some(Wake::ByAgent));
            assert!(!house.guests.sleeping(CLAUDE_CODE, &real));
            // A hook is no agent.
            assert!(house.guests.all().0.is_empty());
        });
    }

    #[test]
    fn a_newer_hook_of_the_same_session_replaces_the_older_one() {
        run(async {
            let dir = temp_dir();
            let app = dir.path().join("app");
            fs::create_dir(&app).expect("folder");
            let house = House::open(&app);
            let real = fs::canonicalize(dir.path()).expect("real path");

            let older = hook(&app, "session-1", dir.path());
            until(|| house.guests.sleeping(CLAUDE_CODE, &real)).await;
            let newer = hook(&app, "session-1", dir.path());
            let heard = timeout(SOON, older).await.expect("in time").expect("ran");
            assert_eq!(heard, Some(Wake::Replaced));

            until(|| house.guests.sleeping(CLAUDE_CODE, &real)).await;
            assert_eq!(house.guests.wake(CLAUDE_CODE, &real, Wake::ByUser), 1);
            let heard = timeout(SOON, newer).await.expect("in time").expect("ran");
            assert_eq!(heard, Some(Wake::ByUser));
        });
    }

    #[test]
    fn a_hook_that_ends_gives_its_place_back() {
        run(async {
            let dir = temp_dir();
            let app = dir.path().join("app");
            fs::create_dir(&app).expect("folder");
            let house = House::open(&app);
            let real = fs::canonicalize(dir.path()).expect("real path");

            let waiting = hook(&app, "session-1", dir.path());
            until(|| house.guests.sleeping(CLAUDE_CODE, &real)).await;
            waiting.abort();
            until(|| !house.guests.sleeping(CLAUDE_CODE, &real)).await;
        });
    }

    #[test]
    fn a_hook_gives_up_without_liurium_or_its_folder() {
        run(async {
            let dir = temp_dir();
            let app = dir.path().join("app");
            fs::create_dir(&app).expect("folder");

            // No Liurium: nothing to wait in, and too little time to look again.
            let input = hook::test_input("session-1", dir.path().to_owned());
            let end = Instant::now() + Duration::from_secs(1);
            let heard = timeout(SOON, hook::wait(Some(app.clone()), input, end)).await;
            assert_eq!(heard.expect("in time"), None);

            let _house = House::open(&app);
            let gone = dir.path().join("gone");
            let heard = timeout(SOON, hook(&app, "session-1", &gone)).await;
            assert_eq!(heard.expect("in time").expect("ran"), None);
        });
    }

    #[test]
    fn only_so_many_hooks_wait_at_once() {
        let guests = crate::meeting::Guests::default();
        let dir = temp_dir();
        let beds: Vec<_> = (0..MAX_SLEEPERS)
            .map(|number| {
                guests
                    .lie_down(&format!("s{number}"), CLAUDE_CODE, dir.path().to_owned())
                    .expect("a bed")
            })
            .collect();
        assert!(
            guests
                .lie_down("one more", CLAUDE_CODE, dir.path().to_owned())
                .is_none()
        );
        // A session that waits already gets its place again.
        assert!(
            guests
                .lie_down("s0", CLAUDE_CODE, dir.path().to_owned())
                .is_some()
        );
        assert!(
            guests
                .lie_down("", CLAUDE_CODE, dir.path().to_owned())
                .is_none()
        );
        let long = "x".repeat(201);
        drop(beds);
        assert!(
            guests
                .lie_down(&long, CLAUDE_CODE, dir.path().to_owned())
                .is_none()
        );
    }
}
