//! Starting Claude Code and ending it with everything it started. The arguments are
//! fixed; nothing the user, a task, or the project holds is ever one of them.

use std::{
    fs, io,
    io::{BufRead, BufReader, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{ChildStdin, ChildStdout, Stdio},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
};

use process_wrap::std::{ChildWrapper, CommandWrap, CreationFlags, JobObject, KillOnDrop};
use serde_json::json;

use super::{
    door::{ARGUMENT, Doorway, EDIT_ARGUMENT, PIPE_VARIABLE, SERVER, tool_names},
    find,
    stream::Watch,
};
use crate::agents::{
    Availability, Provider,
    provider::{AgentEvent, NotStarted, Request, RunningAgent},
    reading::{self, Reader},
    session::{EventSink, Failure},
    writing::{self, Writer},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// Steps one message may take (T12).
const MAX_TURNS: &str = "100";
/// An answer of a tool comes back in one line.
const MAX_LINE: u64 = 16 * 1024 * 1024;

/// Keeps Claude Code from reading files by itself: those a message names with `@`,
/// `CLAUDE.md`, its own memory, and Git's history. Each was seen or documented; the empty
/// folder alone also holds (M5-007, step 0).
const SWITCHED_OFF: [&str; 4] = [
    "CLAUDE_CODE_DISABLE_ATTACHMENTS",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS",
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
    "CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS",
];

/// Without a window, and in a job object that ends every process in it when Liurium
/// closes it, or is gone itself (T11).
pub fn command(exe: &Path, room: &Path) -> CommandWrap {
    let mut command = CommandWrap::with_new(exe, |command| {
        command.current_dir(room).stderr(Stdio::null());
        for name in SWITCHED_OFF {
            command.env(name, "1");
        }
        // Takes keys out of the helper's environment.
        command.env("CLAUDE_CODE_SUBPROCESS_ENV_SCRUB", "1");
    });
    command
        .wrap(CreationFlags(CREATE_NO_WINDOW))
        .wrap(JobObject)
        .wrap(KillOnDrop);
    command
}

/// An empty folder of Liurium's own for the program to work in. One that holds
/// something, or is a link, is left alone, and the next name is taken.
pub fn room(app_dir: &Path) -> io::Result<PathBuf> {
    for number in 1..=9 {
        let room = app_dir.join(format!("agent-room-{number}"));
        match fs::create_dir(&room) {
            Ok(()) => return Ok(room),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let found = fs::symlink_metadata(&room)?;
        let link = found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        if found.is_dir() && !link && fs::read_dir(&room)?.next().is_none() {
            return Ok(room);
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub struct ClaudeCode {
    /// `None` when there is none at the usual place and the user chose none.
    pub exe: Option<PathBuf>,
    /// This program, as the helper between Claude Code and Liurium.
    pub helper: PathBuf,
    pub room: PathBuf,
    pub reader: Arc<Reader>,
    /// For a session that may change files (M5-019).
    pub writer: Option<Arc<Writer>>,
}

impl ClaudeCode {
    fn arguments(&self, edit: bool) -> Vec<String> {
        let helper = if edit {
            vec![ARGUMENT, EDIT_ARGUMENT]
        } else {
            vec![ARGUMENT]
        };
        let server = json!({
            "mcpServers": { SERVER: { "command": self.helper, "args": helper } }
        });
        let instructions = if edit {
            writing::INSTRUCTIONS
        } else {
            reading::INSTRUCTIONS
        };
        // It has no tool that reads or writes files. Should a later version bring one,
        // it is refused here too.
        let rules = json!({
            "permissions": { "deny": ["Read(//**)", "Read(**)", "Edit(//**)", "Edit(**)"] }
        });
        [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--restricted",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--disable-slash-commands",
            "--max-turns",
            MAX_TURNS,
            "--tools",
            "",
            "--allowedTools",
            &tool_names(edit).join(","),
            "--mcp-config",
            &server.to_string(),
            "--settings",
            &rules.to_string(),
            // Also told by the helper, but that does not reach the model while attachments
            // are switched off (seen in 2.1.352).
            "--append-system-prompt",
            instructions,
        ]
        .map(str::to_owned)
        .to_vec()
    }
}

impl Provider for ClaudeCode {
    fn availability(&self) -> Availability {
        find::check(self.exe.as_deref(), &self.room)
    }

    fn start(
        &self,
        request: &Request,
        events: EventSink,
    ) -> Result<Box<dyn RunningAgent>, NotStarted> {
        let exe = self.exe.as_deref().filter(|exe| find::startable(exe));
        let edit = request.level.may_edit();
        let writer = self.writer.clone().filter(|_| edit);
        let (Some(exe), true) = (exe, writer.is_some() == edit) else {
            return Err(NotStarted);
        };
        let doorway =
            Doorway::open(self.reader.clone(), writer, events.clone()).map_err(|_| NotStarted)?;
        let mut command = command(exe, &self.room);
        command
            .command_mut()
            .args(self.arguments(edit))
            .env(PIPE_VARIABLE, &doorway.address)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let mut child = command.spawn().map_err(|_| NotStarted)?;
        let (Some(input), Some(output)) = (child.stdin().take(), child.stdout().take()) else {
            return Err(NotStarted);
        };
        let (say, said) = mpsc::channel();
        std::thread::spawn(move || write(input, &said));
        let watch = Watch::new(self.room.clone(), edit);
        std::thread::spawn(move || listen(output, watch, &doorway, &events));
        let mut agent = Running { child, say };
        agent.say(request.prompt.clone());
        Ok(Box::new(agent))
    }
}

/// On a thread of its own, as a program that does not read would block it.
fn write(mut input: ChildStdin, said: &Receiver<String>) {
    while let Ok(text) = said.recv() {
        // A space in front: Claude Code takes a message that starts with `/` for one of
        // its own commands.
        let text = if text.trim_start().starts_with('/') {
            format!(" {}", text.trim_start())
        } else {
            text
        };
        let line = json!({
            "type": "user",
            "message": { "role": "user", "content": text },
            "parent_tool_use_id": null,
        });
        if writeln!(input, "{line}")
            .and_then(|()| input.flush())
            .is_err()
        {
            return;
        }
    }
}

/// Until the program's output ends. Dropping `events` and the doorway then tells the
/// session that it is gone.
fn listen(output: ChildStdout, mut watch: Watch, doorway: &Doorway, events: &EventSink) {
    let mut output = BufReader::new(output);
    loop {
        let mut line = Vec::new();
        match output.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(read) if read > 0 => {}
            _ => return,
        }
        if line.last() != Some(&b'\n') && u64::try_from(line.len()).is_ok_and(|len| len >= MAX_LINE)
        {
            events.send(AgentEvent::Failed(Failure::NotAsAsked));
            return;
        }
        for event in watch.line(&String::from_utf8_lossy(&line), doorway.asked()) {
            if matches!(event, AgentEvent::Started) {
                doorway.program_checked();
            }
            events.send(event);
        }
    }
}

struct Running {
    child: Box<dyn ChildWrapper>,
    say: Sender<String>,
}

impl RunningAgent for Running {
    fn say(&mut self, text: String) {
        // Fails only when the program is gone, which its output tells.
        self.say.send(text).ok();
    }

    fn gone(&mut self) -> bool {
        // Not asked of the job, which is not empty while a child runs on, but of the
        // process below the wrappers for dropping and the job. Below it is itself again.
        let process = self.child.inner_mut().inner_mut().inner_mut();
        !matches!(process.try_wait(), Ok(None))
    }

    /// Ends it at once. The gentle way is not in Claude Code's docs, and closing its
    /// input would let the answer run on.
    fn stop(&mut self) {
        self.child.start_kill().ok();
    }

    fn kill(&mut self) {
        self.child.start_kill().ok();
        self.child.wait().ok();
    }
}
