//! The running Liurium's side of the pipe.

use std::{
    future::{Future, poll_fn},
    io,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    task::Poll,
    time::Duration,
};

use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, BufReader, ReadHalf, WriteHalf},
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
    sync::{Mutex, Semaphore},
    time::timeout,
};

use super::{
    Guest, Guests,
    protocol::{self, Answer, Call, DOOR_FILE, Door, Hello, Welcome},
};

/// Connections at once, those that have not shown the key yet included: room for every
/// agent and every wake hook (`MAX_GUESTS`, `MAX_SLEEPERS`).
const MAX_CONNECTIONS: usize = 24;
/// Calls of one agent that run at once; more wait.
const MAX_CALLS: usize = 4;
/// Room for the longest text of a note (M5-015), also with every quote escaped.
const MAX_LINE: usize = 2 * 1024 * 1024;
/// The first line, from somebody who has not shown the key yet.
const MAX_HELLO: usize = 256 * 1024;
const HELLO_WITHIN: Duration = Duration::from_secs(5);

/// Answers the calls. Decides for every single one whether the agent may.
pub trait Host: Send + Sync + 'static {
    /// The answer, or a sentence that says why not. Runs on a thread that may block.
    fn call(&self, guest: &Guest, tool: &str, arguments: Value) -> Result<String, String>;
}

pub struct Server {
    pipe: NamedPipeServer,
    door: Door,
    host: Arc<dyn Host>,
    guests: Guests,
}

pub(crate) fn random_hex() -> io::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

impl Server {
    /// Opens the pipe and then writes where it is, so a helper that finds the file can
    /// connect. Must run inside the async runtime.
    pub fn open(app_dir: &Path, host: Arc<dyn Host>, guests: Guests) -> io::Result<Self> {
        let door = Door {
            pipe: format!(r"\\.\pipe\liurium-{}", random_hex()?),
            key: random_hex()?,
        };
        Self::open_at(door, app_dir, host, guests)
    }

    pub(super) fn open_at(
        door: Door,
        app_dir: &Path,
        host: Arc<dyn Host>,
        guests: Guests,
    ) -> io::Result<Self> {
        let pipe = ServerOptions::new()
            // Fails if another program already waits under this name.
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(&door.pipe)?;
        let file = app_dir.join(DOOR_FILE);
        let new = file.with_extension("new");
        std::fs::write(&new, serde_json::to_vec(&door)?)?;
        std::fs::rename(&new, &file)?;
        Ok(Self {
            pipe,
            door,
            host,
            guests,
        })
    }

    /// Takes connections until the pipe itself fails.
    pub async fn run(self) -> io::Result<()> {
        let room = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        let key: Arc<str> = self.door.key.into();
        let mut waiting = self.pipe;
        loop {
            // Taken before waiting, so a full house leaves the next one at the door.
            let Ok(place) = room.clone().acquire_owned().await else {
                return Ok(());
            };
            waiting.connect().await?;
            let next = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&self.door.pipe)?;
            let pipe = std::mem::replace(&mut waiting, next);
            let (key, host, guests) = (key.clone(), self.host.clone(), self.guests.clone());
            tokio::spawn(async move {
                // How a connection ended says nothing the user could act on.
                serve(pipe, &key, host, &guests).await.ok();
                drop(place);
            });
        }
    }
}

/// Compares without stopping at the first difference.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |all, (a, b)| all | (a ^ b))
            == 0
}

async fn serve(
    pipe: NamedPipeServer,
    key: &str,
    host: Arc<dyn Host>,
    guests: &Guests,
) -> io::Result<()> {
    let (read, mut write) = tokio::io::split(pipe);
    let mut read = BufReader::new(read);
    let hello = timeout(HELLO_WITHIN, protocol::read::<Hello>(&mut read, MAX_HELLO)).await??;
    // Without the key not even an answer.
    let Some(hello) = hello.filter(|hello| same(&hello.key, key)) else {
        return Ok(());
    };
    if let Some(session) = hello.sleep {
        return sleep(
            read,
            write,
            &session,
            hello.who.program,
            hello.who.folder,
            guests,
        )
        .await;
    }
    let Some(place) = guests.enter(hello.who) else {
        let full = "Too many agents are connected to Liurium.".to_owned();
        return protocol::write(&mut write, &Welcome::Refused(full)).await;
    };
    protocol::write(&mut write, &Welcome::Come).await?;

    let write = Arc::new(Mutex::new(write));
    let calls = Arc::new(Semaphore::new(MAX_CALLS));
    while let Some(call) = protocol::read::<Call>(&mut read, MAX_LINE).await? {
        let Ok(turn) = calls.clone().acquire_owned().await else {
            break;
        };
        let (host, guest, write) = (host.clone(), place.guest.clone(), write.clone());
        let guests = guests.clone();
        tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                let result = host.call(&guest, &call.tool, call.arguments);
                if result.is_ok() {
                    guests.used(guest.id, &call.tool);
                }
                result
            })
            .await
            .unwrap_or_else(|_| Err("Liurium could not do this.".to_owned()));
            let answer = Answer {
                id: call.id,
                result,
            };
            // The agent may be gone by now.
            protocol::write(&mut *write.lock().await, &answer)
                .await
                .ok();
            drop(turn);
        });
    }
    Ok(())
}

/// A wake hook (M5-020): waits until its agent is mentioned, a newer hook of its session
/// takes over, or the hook is gone. It calls nothing.
async fn sleep(
    mut read: BufReader<ReadHalf<NamedPipeServer>>,
    mut write: WriteHalf<NamedPipeServer>,
    session: &str,
    program: String,
    folder: PathBuf,
    guests: &Guests,
) -> io::Result<()> {
    // Its real path, as an agent's folder is compared by it.
    let real = tokio::task::spawn_blocking(move || std::fs::canonicalize(folder))
        .await
        .map_err(io::Error::other)?;
    let Ok(real) = real else {
        let gone = "The folder of this session cannot be found.".to_owned();
        return protocol::write(&mut write, &Welcome::Refused(gone)).await;
    };
    let Some((bed, mut woken)) = guests.lie_down(session, &program, real) else {
        let full = "Too many sessions wait for Liurium.".to_owned();
        return protocol::write(&mut write, &Welcome::Refused(full)).await;
    };
    protocol::write(&mut write, &Welcome::Come).await?;
    // A hook says nothing more; whatever comes, or the end, means it is gone.
    let mut byte = [0_u8; 1];
    let mut gone = Box::pin(read.read(&mut byte));
    let wake = poll_fn(|context| {
        if let Poll::Ready(wake) = Pin::new(&mut woken).poll(context) {
            return Poll::Ready(wake.ok());
        }
        if gone.as_mut().poll(context).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await;
    drop(bed);
    match wake {
        Some(wake) => protocol::write(&mut write, &wake).await,
        None => Ok(()),
    }
}
