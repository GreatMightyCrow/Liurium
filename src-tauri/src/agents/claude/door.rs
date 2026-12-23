//! How Claude Code reaches Liurium's tools: it starts `liurium.exe --session-helper`,
//! which passes each call through a named pipe made for this one session (T17). The
//! helper decides nothing; only Liurium reads, and writes after the session allowed it.

use std::{
    env, io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use tokio::{
    io::BufReader,
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
    runtime::{Builder, Runtime},
    sync::{Mutex, Semaphore, oneshot, watch},
    time::timeout,
};

use crate::agents::{
    provider::{self, AgentEvent, Reply, Tool},
    reading::{self, Reader},
    session::EventSink,
    writing::{self, Done, Writer},
};
use crate::meeting::{
    helper::{self, Link, Voice},
    protocol::{self, Answer, Call, Door, Hello, Welcome},
    server::{random_hex, same},
};

/// The argument that makes `liurium.exe` the helper of a session.
pub const ARGUMENT: &str = "--session-helper";
/// After `ARGUMENT`, for a session that may change files: the helper offers those tools too.
pub const EDIT_ARGUMENT: &str = "--may-edit";
/// Holds the pipe and its key for the helper. Not on the command line, which other
/// programs can read.
pub const PIPE_VARIABLE: &str = "LIURIUM_PIPE";
/// What Claude Code calls the helper.
pub const SERVER: &str = "liurium";

/// A change holds up to two texts of 1 MiB, escaped.
const MAX_LINE: usize = 6 * 1024 * 1024;
const MAX_HELLO: usize = 64 * 1024;
/// Shorter than the helper tries to get in, so a silent stranger cannot keep it out.
const HELLO_WITHIN: Duration = Duration::from_secs(1);
/// How long a call may wait for the first event to be checked.
const CHECKED_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });
/// Calls at once; more wait.
const MAX_CALLS: usize = 4;

const NOT_NOW: &str = "Liurium could not do this.";
const SAID_NO: &str = "Nothing was written: the user said no, or this session may not change \
this file. Do not try the same change again unless the user asks for it.";

/// The tools by the names Claude Code gives them.
pub fn tool_names(edit: bool) -> Vec<String> {
    let reading = [reading::READ, reading::LIST, reading::SEARCH];
    let writing: &[&str] = if edit {
        &[writing::WRITE, writing::EDIT]
    } else {
        &[]
    };
    reading
        .iter()
        .chain(writing)
        .map(|tool| format!("mcp__{SERVER}__{tool}"))
        .collect()
}

/// Liurium's side of one session's pipe. Closes when dropped.
pub struct Doorway {
    /// For `PIPE_VARIABLE`.
    pub address: String,
    asked: Arc<AtomicUsize>,
    checked: watch::Sender<bool>,
    _open: oneshot::Sender<()>,
}

impl Doorway {
    /// With a writer, calls that change files are answered too.
    pub fn open(
        reader: Arc<Reader>,
        writer: Option<Arc<Writer>>,
        events: EventSink,
    ) -> io::Result<Self> {
        let door = Door {
            pipe: format!(r"\\.\pipe\liurium-session-{}", random_hex()?),
            key: random_hex()?,
        };
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let pipe = {
            let _inside = runtime.enter();
            instance(&door.pipe, true)?
        };
        let address = format!("{} {}", door.pipe, door.key);
        let asked = Arc::new(AtomicUsize::new(0));
        let (checked, is_checked) = watch::channel(false);
        let (open, closed) = oneshot::channel();
        let serving = Serving {
            door,
            reader,
            writer,
            events,
            asked: asked.clone(),
            checked: is_checked,
        };
        std::thread::spawn(move || run(runtime, pipe, serving, closed));
        Ok(Self {
            address,
            asked,
            checked,
            _open: open,
        })
    }

    /// Calls that have arrived, answered or not.
    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    /// The program runs as it was told, so its calls are answered from now on.
    pub fn program_checked(&self) {
        self.checked.send_replace(true);
    }
}

/// Two at most: the next one opens before the last one closes, so the name is never free
/// for another program.
fn instance(pipe: &str, first: bool) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(first)
        .max_instances(2)
        .reject_remote_clients(true)
        .create(pipe)
}

struct Serving {
    door: Door,
    reader: Arc<Reader>,
    writer: Option<Arc<Writer>>,
    events: EventSink,
    asked: Arc<AtomicUsize>,
    checked: watch::Receiver<bool>,
}

fn run(runtime: Runtime, pipe: NamedPipeServer, serving: Serving, closed: oneshot::Receiver<()>) {
    runtime.block_on(async move {
        let serving = tokio::spawn(serve(pipe, serving));
        // Also comes when the sender is dropped. How serving ended says nothing the user
        // could act on.
        closed.await.ok();
        serving.abort();
    });
    // A search still running ends by its own limit; nobody waits for it.
    runtime.shutdown_background();
}

async fn serve(mut pipe: NamedPipeServer, serving: Serving) -> io::Result<()> {
    // One connection, and only with the key; whoever comes without it is sent away.
    loop {
        pipe.connect().await?;
        let mut first = BufReader::with_capacity(1, &mut pipe);
        let hello = timeout(HELLO_WITHIN, protocol::read::<Hello>(&mut first, MAX_HELLO)).await;
        if matches!(&hello, Ok(Ok(Some(hello))) if same(&hello.key, &serving.door.key)) {
            break;
        }
        // A new one, as a pipe used again answers its next reader with the last error.
        pipe = instance(&serving.door.pipe, false)?;
    }
    let (read, mut write) = tokio::io::split(pipe);
    let mut read = BufReader::new(read);
    protocol::write(&mut write, &Welcome::Come).await?;
    let write = Arc::new(Mutex::new(write));
    let turns = Arc::new(Semaphore::new(MAX_CALLS));
    while let Some(call) = protocol::read::<Call>(&mut read, MAX_LINE).await? {
        serving.asked.fetch_add(1, Ordering::SeqCst);
        let Ok(turn) = turns.clone().acquire_owned().await else {
            break;
        };
        let (reader, events) = (serving.reader.clone(), serving.events.clone());
        let writer = serving.writer.clone();
        let (mut checked, write) = (serving.checked.clone(), write.clone());
        tokio::spawn(async move {
            let may = matches!(
                timeout(CHECKED_WITHIN, checked.wait_for(|checked| *checked)).await,
                Ok(Ok(_))
            );
            let changes = matches!(call.tool.as_str(), writing::WRITE | writing::EDIT);
            let result = match (may, writer) {
                (false, _) => Err(NOT_NOW.to_owned()),
                (true, Some(writer)) if changes => {
                    change(writer, events, call.tool, call.arguments).await
                }
                (true, _) => answer(reader, events, call.tool, call.arguments).await,
            };
            let answer = Answer {
                id: call.id,
                result,
            };
            // The program may be gone by now.
            protocol::write(&mut *write.lock().await, &answer)
                .await
                .ok();
            drop(turn);
        });
    }
    Ok(())
}

async fn answer(
    reader: Arc<Reader>,
    events: EventSink,
    tool: String,
    arguments: serde_json::Value,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let looked = reader
            .answer(&tool, arguments)
            .ok_or_else(|| "There is no such tool.".to_owned())?;
        // Shown before the agent has it.
        events.send(AgentEvent::Looked {
            look: looked.look,
            target: looked.target,
            outcome: looked.outcome,
        });
        looked.answer
    })
    .await
    .unwrap_or_else(|_| Err(NOT_NOW.to_owned()))
}

/// A change: prepared, asked about or allowed by the session, then written. Waits as long
/// as the question is open; the session ends it after a while (D2).
async fn change(
    writer: Arc<Writer>,
    events: EventSink,
    tool: String,
    arguments: serde_json::Value,
) -> Result<String, String> {
    let ready = {
        let writer = writer.clone();
        tokio::task::spawn_blocking(move || writer.prepare(&tool, arguments)).await
    };
    let prepared = match ready {
        Ok(Some(Ok(prepared))) => prepared,
        Ok(Some(Err(done))) => return tell(&events, done),
        Ok(None) | Err(_) => return Err(NOT_NOW.to_owned()),
    };
    let (sent, answered) = oneshot::channel();
    events.send(AgentEvent::ToolCall {
        tool: Tool::Change(prepared.change.clone()),
        reply: Reply::new(move |answer| {
            // Nobody waits any more when the program is gone.
            sent.send(answer).ok();
        }),
    });
    if matches!(answered.await, Ok(provider::Answer::No) | Err(_)) {
        return Err(SAID_NO.to_owned());
    }
    let done = tokio::task::spawn_blocking(move || writer.apply(prepared)).await;
    done.map_or_else(|_| Err(NOT_NOW.to_owned()), |done| tell(&events, done))
}

/// Shown before the agent has it.
fn tell(events: &EventSink, done: Done) -> Result<String, String> {
    if let Some(written) = done.written {
        events.send(AgentEvent::Wrote {
            target: done.target,
            written,
        });
    }
    done.answer
}

/// `liurium.exe --session-helper`, started by the agent's program.
pub fn help() {
    let Ok(address) = env::var(PIPE_VARIABLE) else {
        return;
    };
    let Some((pipe, key)) = address.split_once(' ') else {
        return;
    };
    let door = Door {
        pipe: pipe.to_owned(),
        key: key.to_owned(),
    };
    let edit = env::args_os()
        .nth(2)
        .is_some_and(|argument| argument == EDIT_ARGUMENT);
    let voice = if edit {
        Voice {
            tools: writing::tools,
            instructions: writing::INSTRUCTIONS,
        }
    } else {
        Voice {
            tools: reading::tools,
            instructions: reading::INSTRUCTIONS,
        }
    };
    // Where it runs says nothing here: the pipe belongs to one session.
    helper::run_with(Link::told(door, voice, std::path::PathBuf::new()));
}
