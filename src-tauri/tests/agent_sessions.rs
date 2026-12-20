//! Sessions with a real process, pipe, and job object (M5-007). `examples/stand_in_agent`
//! plays Claude Code: no account, no network, no window.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

use liurium_lib::{
    agents::{
        Availability, Provider, Sessions,
        claude::{ClaudeCode, process},
        provider::{Level, Look, Outcome, Request, Turn},
        reading::Reader,
        session::{End, Entry, Failure, Patience, Phase, Session, StartRefused, View},
    },
    storage::fs::ProjectRoot,
};
use tempfile::TempDir;

const LONG: Duration = Duration::from_secs(40);

/// Cargo builds examples with the tests and puts them beside this file's folder.
fn stand_in() -> PathBuf {
    let here = std::env::current_exe().expect("test program");
    let built = here.parent().and_then(Path::parent).expect("target folder");
    let exe = built.join("examples").join("stand_in_agent.exe");
    assert!(
        exe.is_file(),
        "not built: a run with a filter needs --examples as well"
    );
    exe
}

struct Fixture {
    _dir: TempDir,
    project: PathBuf,
    claude: ClaudeCode,
    sessions: Sessions,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("temp folder");
    let project = dir.path().join("project");
    fs::create_dir(&project).expect("project");
    fs::write(project.join("n.md"), "an open note").expect("note");
    fs::write(project.join(".env"), "SECRET=needle").expect("secret");
    let root = ProjectRoot::open(&project).expect("root");
    let room = process::room(dir.path()).expect("room");
    Fixture {
        project,
        claude: ClaudeCode {
            exe: Some(stand_in()),
            helper: PathBuf::from(env!("CARGO_BIN_EXE_liurium")),
            room,
            reader: Arc::new(Reader::new(root, Box::new(|| Some(Vec::new())))),
        },
        sessions: Sessions::default(),
        _dir: dir,
    }
}

impl Fixture {
    fn start(&self, prompt: &str) -> Session {
        self.try_start(prompt, Level::ReadOnly).expect("started")
    }

    fn try_start(&self, prompt: &str, level: Level) -> Result<Session, StartRefused> {
        self.sessions.start(
            &self.claude,
            &Request {
                project: "made-up".to_owned(),
                folder: self.project.clone(),
                level,
                prompt: prompt.to_owned(),
            },
        )
    }

    /// Runs one message to the end of its answer.
    fn ask(&self, prompt: &str) -> View {
        let session = self.start(prompt);
        let view = until(&session, |view| view.phase == Phase::YourTurn);
        session.stop();
        until_ended(&session);
        view
    }
}

fn until(session: &Session, what: impl Fn(&View) -> bool) -> View {
    let started = Instant::now();
    loop {
        let view = session.view(0);
        if what(&view) {
            return view;
        }
        assert!(
            started.elapsed() < LONG && !matches!(view.phase, Phase::Ended(_)),
            "stuck in {:?}: {:?}",
            view.phase,
            view.entries
        );
        session.wait(view.revision, Duration::from_secs(1));
    }
}

fn until_ended(session: &Session) -> End {
    let view = until(session, |view| matches!(view.phase, Phase::Ended(_)));
    match view.phase {
        Phase::Ended(end) => end,
        _ => unreachable!("waited for it"),
    }
}

fn texts(view: &View) -> Vec<&str> {
    view.entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn runs(id: u32) -> bool {
    let listed = Command::new("tasklist")
        .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {id}")])
        .output()
        .expect("tasklist");
    String::from_utf8_lossy(&listed.stdout).contains(&format!("\"{id}\""))
}

#[test]
fn a_conversation_goes_on_until_the_user_stops_it() {
    let f = fixture();
    let session = f.start("hello");
    until(&session, |view| view.phase == Phase::YourTurn);

    session.say("and again").expect("said");
    let view = until(&session, |view| {
        view.phase == Phase::YourTurn && texts(view).len() == 2
    });

    assert_eq!(texts(&view), ["You said: hello", "You said: and again"]);
    assert_eq!(
        view.entries[0],
        Entry::You {
            text: "hello".to_owned()
        }
    );
    session.stop();
    assert_eq!(until_ended(&session), End::Stopped);
}

#[test]
fn a_message_never_becomes_a_command_of_the_program() {
    let f = fixture();
    assert_eq!(texts(&f.ask("/context")), ["You said:  /context"]);
}

#[test]
fn the_agent_reads_lists_and_searches_through_liurium() {
    let f = fixture();

    let read = f.ask("read n.md");
    assert!(texts(&read)[0].contains("an open note"));
    assert!(read.entries.contains(&Entry::Looked {
        look: Look::Read,
        target: "n.md".to_owned(),
        outcome: Outcome::Done,
    }));
    let list = f.ask("list .");
    assert!(texts(&list)[0].contains("n.md") && !texts(&list)[0].contains(".env"));
    let search = f.ask("search open");
    assert!(texts(&search)[0].contains("\"line\":1"));
    let nothing = f.ask("search needle");
    assert!(texts(&nothing)[0].contains("\"matches\":[]"));
}

#[test]
fn a_secret_file_is_refused_and_the_user_sees_the_attempt() {
    let f = fixture();
    for path in [".env", "../project/.env", ".git/config"] {
        let view = f.ask(&format!("read {path}"));
        assert!(!texts(&view)[0].contains("SECRET"), "{path}");
        assert!(
            view.entries.contains(&Entry::Looked {
                look: Look::Read,
                target: path.to_owned(),
                outcome: Outcome::Refused,
            }),
            "{path}"
        );
    }
}

#[test]
fn the_program_gets_three_tools_and_its_own_reading_switched_off() {
    let f = fixture();
    let tools = f.ask("tools");
    for name in ["read_file", "list_folder", "search_text"] {
        assert!(texts(&tools)[0].contains(name));
    }
    let view = f.ask("environment");
    let told = texts(&view)[0];
    for part in [
        "Ok(\"1\")",
        "--restricted",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--disable-slash-commands",
        "Read(//**)",
        "cannot change files",
    ] {
        assert!(told.contains(part), "{part} in {told}");
    }
    // Other programs can read a command line.
    for secret in ["liurium-session-", "environment"] {
        assert!(!told.contains(secret), "{secret}");
    }
}

#[test]
fn a_program_that_does_not_run_as_told_is_stopped() {
    let f = fixture();
    for how in [
        "more-tools",
        "other-mode",
        "other-folder",
        "other-server",
        "failed-server",
        "past-liurium",
        "own-tool",
    ] {
        let session = f.start(how);
        assert_eq!(
            until_ended(&session),
            End::Failed(Failure::NotAsAsked),
            "{how}"
        );
    }
}

#[test]
fn nothing_is_left_running_after_a_stop_a_crash_or_a_hang() {
    let f = fixture();
    let session = f.start("child");
    let view = until(&session, |view| view.phase == Phase::YourTurn);
    let child: u32 = texts(&view)[0]
        .strip_prefix("started ")
        .and_then(|id| id.parse().ok())
        .expect("id");
    assert!(runs(child), "the test would prove nothing");
    session.say("crash").expect("said");
    assert_eq!(until_ended(&session), End::Failed(Failure::Crashed));
    assert!(!runs(child));

    let session = f.start("child");
    let view = until(&session, |view| view.phase == Phase::YourTurn);
    let child: u32 = texts(&view)[0]
        .strip_prefix("started ")
        .and_then(|id| id.parse().ok())
        .expect("id");
    session.say("hang").expect("said");
    until(&session, |view| view.phase == Phase::Running);
    let stopped = Instant::now();
    session.stop();
    assert_eq!(until_ended(&session), End::Stopped);
    // At once, and not only when Liurium's patience with a stop is over.
    assert!(stopped.elapsed() < Patience::default().stop);
    assert!(!runs(child));
}

#[test]
fn limits_errors_and_floods_leave_a_session_the_user_can_go_on_with() {
    let f = fixture();
    let limit = f.ask("limit");
    assert!(limit.entries.contains(&Entry::CutShort(Turn::Limit)));
    let error = f.ask("error");
    assert_eq!(texts(&error), ["Not signed in"]);
    assert!(error.entries.contains(&Entry::CutShort(Turn::Failed)));
    let flood = f.ask("flood");
    assert!(flood.dropped > 0, "20 MB were kept");
}

#[test]
fn what_is_missing_is_named_and_nothing_starts() {
    let mut f = fixture();
    for (name, missing) in [
        ("claude-old.exe", Availability::TooOld),
        ("claude-signed-out.exe", Availability::NotSignedIn),
    ] {
        let exe = f.project.join(name);
        fs::copy(stand_in(), &exe).expect("copy");
        f.claude.exe = Some(exe);
        assert_eq!(f.claude.availability(), missing);
        assert_eq!(
            f.try_start("hello", Level::ReadOnly).err(),
            Some(StartRefused::Unavailable(missing))
        );
    }
    f.claude.exe = None;
    assert_eq!(f.claude.availability(), Availability::NotInstalled);
    f.claude.exe = Some(stand_in());
    assert_eq!(f.claude.availability(), Availability::Ready);
    // Changing files is not built yet.
    assert_eq!(
        f.try_start("hello", Level::EditFreely).err(),
        Some(StartRefused::NotStarted)
    );
}

#[test]
fn the_working_folder_is_empty_and_liuriums_own() {
    let dir = tempfile::tempdir().expect("temp folder");
    let first = process::room(dir.path()).expect("room");
    assert_eq!(process::room(dir.path()).expect("again"), first);
    fs::write(first.join("CLAUDE.md"), "planted").expect("file");

    let second = process::room(dir.path()).expect("another");

    assert_ne!(second, first);
    assert_eq!(fs::read_dir(&second).expect("folder").count(), 0);
    assert!(first.join("CLAUDE.md").is_file(), "nothing is deleted");
}
