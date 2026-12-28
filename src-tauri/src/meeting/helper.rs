//! `liurium.exe --agent-helper`: speaks MCP with an agent's program over stdin and
//! stdout. It answers what is the same everywhere (its name, the list of tools) by
//! itself and passes every call to the running Liurium. It logs nothing and passes on
//! nothing from its environment, where agents' programs keep keys.

use std::{
    collections::HashMap,
    io::{BufRead, Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tokio::{
    io::{BufReader, ReadHalf, WriteHalf},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    sync::{mpsc, oneshot},
    time::{sleep, timeout},
};

use super::{
    protocol::{self, Answer, Call, Door, Hello, Welcome, Who},
    tools,
};

/// The argument that makes `liurium.exe` a helper instead of the app.
pub const ARGUMENT: &str = "--agent-helper";

/// Versions of MCP whose messages used here are the same. An agent's program that asks
/// for another one is offered the newest.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const MAX_LINE: usize = 2 * 1024 * 1024;
const MAX_ANSWER: usize = 4 * 1024 * 1024;
const CONNECT_WITHIN: Duration = Duration::from_secs(5);
/// Windows: every instance of the pipe is taken for the moment.
const PIPE_BUSY: i32 = 231;

const NOT_RUNNING: &str =
    "Liurium is not running. Ask the user to start it and to open this project.";
const CLOSED: &str = "Liurium was closed before it answered.";

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Answer>>>>;

struct Wire {
    write: WriteHalf<NamedPipeClient>,
    waiting: Waiting,
    /// Ends the reading task with the wire.
    reading: tokio::task::JoinHandle<()>,
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.reading.abort();
    }
}

/// Where the running Liurium is.
enum Place {
    /// In the file it writes at every start, in this app data folder.
    Written(Option<PathBuf>),
    /// Told by the Liurium that started the agent itself (M5-007).
    Told(Door),
}

/// What the helper says of itself and offers.
#[derive(Clone, Copy)]
pub struct Voice {
    pub tools: fn() -> Vec<Value>,
    pub instructions: &'static str,
}

/// The connection to the running Liurium, made when it is first needed and again after
/// Liurium was restarted.
pub struct Link {
    place: Place,
    voice: Voice,
    who: Mutex<Who>,
    wire: tokio::sync::Mutex<Option<Wire>>,
    last_id: AtomicU64,
}

impl Link {
    pub fn new(app_dir: Option<PathBuf>, folder: PathBuf) -> Self {
        let voice = Voice {
            tools: tools::list,
            instructions: tools::INSTRUCTIONS,
        };
        Self::at(Place::Written(app_dir), voice, folder)
    }

    /// For an agent that Liurium itself started.
    pub fn told(door: Door, voice: Voice, folder: PathBuf) -> Self {
        Self::at(Place::Told(door), voice, folder)
    }

    fn at(place: Place, voice: Voice, folder: PathBuf) -> Self {
        Self {
            place,
            voice,
            who: Mutex::new(Who {
                folder,
                ..Who::default()
            }),
            wire: tokio::sync::Mutex::new(None),
            last_id: AtomicU64::new(0),
        }
    }

    fn introduce(&self, client: &Value) {
        let text = |key: &str| client[key].as_str().map(str::to_owned);
        let mut who = self.who.lock().unwrap_or_else(PoisonError::into_inner);
        who.name = text("title").or_else(|| text("name")).unwrap_or_default();
        who.version = text("version").unwrap_or_default();
        who.program = text("name").unwrap_or_default();
    }

    async fn connect(&self) -> Result<Wire, String> {
        let not_running = || NOT_RUNNING.to_owned();
        let door = match &self.place {
            Place::Written(app_dir) => app_dir.as_deref().and_then(Door::read),
            Place::Told(door) => Some(door.clone()),
        }
        .ok_or_else(not_running)?;
        let pipe = loop {
            match ClientOptions::new().open(&door.pipe) {
                Ok(pipe) => break pipe,
                Err(error) if error.raw_os_error() == Some(PIPE_BUSY) => {
                    sleep(Duration::from_millis(50)).await;
                }
                Err(_) => return Err(not_running()),
            }
        };
        let (read, mut write) = tokio::io::split(pipe);
        let mut read = BufReader::new(read);
        let who = self
            .who
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let hello = Hello {
            key: door.key,
            who,
            sleep: None,
        };
        protocol::write(&mut write, &hello)
            .await
            .map_err(|_| not_running())?;
        match protocol::read(&mut read, MAX_ANSWER).await {
            Ok(Some(Welcome::Come)) => {}
            Ok(Some(Welcome::Refused(why))) => return Err(why),
            _ => return Err(not_running()),
        }
        let waiting = Waiting::default();
        let reading = tokio::spawn(listen(read, waiting.clone()));
        Ok(Wire {
            write,
            waiting,
            reading,
        })
    }

    /// Connects without a call, so the user sees the agent as soon as it starts.
    async fn greet(&self) {
        let mut wire = self.wire.lock().await;
        if wire.is_none()
            && let Ok(Ok(new)) = timeout(CONNECT_WITHIN, self.connect()).await
        {
            *wire = Some(new);
        }
    }

    async fn call(&self, tool: String, arguments: Value) -> Result<String, String> {
        let id = self.last_id.fetch_add(1, Ordering::Relaxed);
        let (send, answer) = oneshot::channel();
        {
            let mut slot = self.wire.lock().await;
            if slot.as_ref().is_some_and(|wire| wire.reading.is_finished()) {
                *slot = None;
            }
            if slot.is_none() {
                *slot = Some(
                    timeout(CONNECT_WITHIN, self.connect())
                        .await
                        .map_err(|_| NOT_RUNNING.to_owned())??,
                );
            }
            let Some(wire) = slot.as_mut() else {
                return Err(NOT_RUNNING.to_owned());
            };
            wire.waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, send);
            let call = Call {
                id,
                tool,
                arguments,
            };
            if protocol::write(&mut wire.write, &call).await.is_err() {
                *slot = None;
                return Err(CLOSED.to_owned());
            }
            // It may have ended, and emptied the list, before this call was in it.
            if wire.reading.is_finished() {
                *slot = None;
                return Err(CLOSED.to_owned());
            }
        }
        answer.await.map_err(|_| CLOSED.to_owned())?.result
    }
}

async fn listen(mut read: BufReader<ReadHalf<NamedPipeClient>>, waiting: Waiting) {
    while let Ok(Some(answer)) = protocol::read::<Answer>(&mut read, MAX_ANSWER).await {
        let asked = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&answer.id);
        if let Some(asked) = asked {
            asked.send(answer).ok();
        }
    }
    // Dropping the senders tells every waiting call that no answer comes.
    waiting
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

fn result(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Answers one message. Calls answer later, through `out`.
fn take(link: &Arc<Link>, line: &str, out: &mpsc::UnboundedSender<Value>) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(error(&Value::Null, -32700, "not JSON"));
    };
    let Some(method) = message["method"].as_str() else {
        // An answer to something never asked, or no message at all.
        return None;
    };
    // Without an id nobody waits for an answer.
    let id = message.get("id")?.clone();
    let params = &message["params"];
    Some(match method {
        "initialize" => {
            link.introduce(&params["clientInfo"]);
            let greeter = link.clone();
            tokio::spawn(async move { greeter.greet().await });
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .into_iter()
                .find(|version| *version == asked)
                .unwrap_or(VERSIONS[0]);
            result(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "liurium",
                        "title": "Liurium",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": link.voice.instructions,
                }),
            )
        }
        "ping" => result(&id, json!({})),
        "tools/list" => result(&id, json!({ "tools": (link.voice.tools)() })),
        "tools/call" => {
            let Some(tool) = params["name"].as_str().map(str::to_owned) else {
                return Some(error(&id, -32602, "no tool named"));
            };
            let arguments = match &params["arguments"] {
                Value::Null => json!({}),
                arguments => arguments.clone(),
            };
            let (link, out) = (link.clone(), out.clone());
            tokio::spawn(async move {
                let (text, failed) = match link.call(tool, arguments).await {
                    Ok(text) => (text, false),
                    Err(why) => (why, true),
                };
                let content = json!([{ "type": "text", "text": text }]);
                // Nobody listens any more once the agent's program is gone.
                out.send(result(
                    &id,
                    json!({ "content": content, "isError": failed }),
                ))
                .ok();
            });
            return None;
        }
        _ => error(&id, -32601, "unknown method"),
    })
}

/// Answers messages until the agent's program closes its side.
pub async fn speak(
    link: Arc<Link>,
    mut lines: mpsc::Receiver<String>,
    out: mpsc::UnboundedSender<Value>,
) {
    while let Some(line) = lines.recv().await {
        if let Some(answer) = take(&link, &line, &out)
            && out.send(answer).is_err()
        {
            return;
        }
    }
}

/// Reads whole lines until the end, or a line that is too long or no text.
fn read_lines(mut from: impl BufRead, lines: &mpsc::Sender<String>) {
    loop {
        let mut line = String::new();
        let most = u64::try_from(MAX_LINE).unwrap_or(u64::MAX);
        match from.by_ref().take(most).read_line(&mut line) {
            Ok(read) if read > 0 && (line.ends_with('\n') || read < MAX_LINE) => {}
            _ => return,
        }
        if !line.trim().is_empty() && lines.blocking_send(line).is_err() {
            return;
        }
    }
}

/// Runs the helper until the agent's program ends it.
pub fn run(app_dir: Option<PathBuf>) {
    if let Ok(folder) = std::env::current_dir() {
        run_with(Link::new(app_dir, folder));
    }
}

pub fn run_with(link: Link) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let (send, lines) = mpsc::channel(32);
    std::thread::spawn(move || read_lines(std::io::stdin().lock(), &send));
    let (out, mut answers) = mpsc::unbounded_channel::<Value>();
    let writer = std::thread::spawn(move || {
        let mut stdout = std::io::stdout().lock();
        while let Some(answer) = answers.blocking_recv() {
            if writeln!(stdout, "{answer}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                return;
            }
        }
    });
    runtime.block_on(speak(Arc::new(link), lines, out));
    // Ends the calls still waiting, and with them the last sender.
    drop(runtime);
    writer.join().ok();
}
