//! Sessions as the page sees them, with a made-up agent (M5-007). The real start, pipe,
//! and process are in `tests/agent_sessions.rs`.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use serde_json::json;

use super::{
    CommandError, Workspace,
    closing::{CloseChoice, CloseOutcome, CloseQuestion},
    projects::ProjectInfo,
    sessions::{
        SessionAnswer, SessionEntry, SessionLevel, SessionLook, SessionOutcome, SessionPhase,
        SessionStart, SessionView,
    },
    tests::{added, workspace},
};
use crate::agents::{
    Availability,
    fake::{Control, Fake, change},
    provider::{AgentEvent, Answer, Level, Look, Outcome, Request, Turn, Written},
    writing::{EDIT, Writer},
};
use crate::test_support::temp_dir;

const LONG: Duration = Duration::from_secs(20);

struct Fixture {
    _dir: tempfile::TempDir,
    parent: PathBuf,
    workspace: Workspace,
    project: ProjectInfo,
}

fn folder(parent: &Path, name: &str) -> PathBuf {
    let folder = parent.join(name);
    fs::create_dir_all(&folder).expect("folder");
    folder
}

fn fixture() -> Fixture {
    let dir = temp_dir();
    let parent = dir.path().to_owned();
    let workspace = workspace(&folder(&parent, "app"));
    let project = added(&workspace, &folder(&parent, "garden"));
    Fixture {
        _dir: dir,
        parent,
        workspace,
        project,
    }
}

impl Fixture {
    fn start(&self, fake: &Fake, prompt: &str) -> Result<SessionStart, CommandError> {
        self.workspace.start_with(
            fake,
            &Request {
                project: self.project.id.clone(),
                folder: PathBuf::from(&self.project.folder),
                level: Level::ReadOnly,
                prompt: prompt.to_owned(),
                writer: None,
            },
        )
    }

    fn started(&self, script: impl Fn(Control) + Send + Sync + 'static) -> u64 {
        match self.start(&Fake::new(script), "Look around\nand tell me") {
            Ok(SessionStart::Started { id }) => id,
            other => panic!("{other:?}"),
        }
    }

    /// A session that may edit, with the writer the door would use.
    fn editing(
        &self,
        level: Level,
        script: impl Fn(Control) + Send + Sync + 'static,
    ) -> Result<(u64, Arc<Writer>), CommandError> {
        let root = self.workspace.named_root(&self.project.id).expect("root");
        let writer = self.workspace.session_writer(&self.project.id, &root);
        let started = self.workspace.start_with(
            &Fake::new(script),
            &Request {
                project: self.project.id.clone(),
                folder: PathBuf::from(&self.project.folder),
                level,
                prompt: "Change the plan".to_owned(),
                writer: Some(writer.clone()),
            },
        )?;
        match started {
            SessionStart::Started { id } => Ok((id, writer)),
            other => panic!("{other:?}"),
        }
    }

    fn file(&self, rel: &str) -> PathBuf {
        PathBuf::from(&self.project.folder).join(rel)
    }

    fn idle(&self) -> u64 {
        self.started(|agent| {
            agent.started();
            agent.until_stopped();
        })
    }

    fn until(&self, id: u64, phase: SessionPhase) -> SessionView {
        let begun = Instant::now();
        loop {
            let seen = self
                .workspace
                .session_list(&self.project.id)
                .expect("list")
                .revision;
            let view = self.workspace.session_view(id, 0).expect("view");
            if view.info.phase == phase {
                return view;
            }
            assert!(begun.elapsed() < LONG, "stuck in {:?}", view.info.phase);
            self.workspace.sessions().wait(seen, Duration::from_secs(1));
        }
    }
}

#[test]
fn the_page_sees_a_conversation_and_takes_part_in_it() {
    let fixture = fixture();
    let id = fixture.started(|agent| {
        agent.started();
        agent.send(AgentEvent::Looked {
            look: Look::Read,
            target: ".env".to_owned(),
            outcome: Outcome::Refused,
        });
        agent.text("<b>one</b>");
        agent.turn(Turn::Done);
        let heard = agent.heard();
        agent.text(&format!("heard {heard}"));
        agent.turn(Turn::Limit);
        agent.until_stopped();
    });

    let view = fixture.until(id, SessionPhase::YourTurn);
    assert_eq!(view.info.title, "Look around");
    assert_eq!(view.info.ended_ms, None);
    assert_eq!(
        view.entries,
        [
            SessionEntry::You {
                text: "Look around\nand tell me".to_owned()
            },
            SessionEntry::Looked {
                look: SessionLook::Read,
                target: ".env".to_owned(),
                outcome: SessionOutcome::Refused,
            },
            SessionEntry::Agent {
                text: "<b>one</b>".to_owned(),
                cut: false,
            },
        ]
    );
    let ended = fixture.workspace.say_to_session(id, "  ");
    assert_eq!(ended, Err(CommandError::InvalidMessage));
    fixture
        .workspace
        .say_to_session(id, "and now?")
        .expect("said");
    let begun = Instant::now();
    let more = loop {
        let more = fixture.workspace.session_view(id, view.seen).expect("view");
        if more.entries.len() == 3 {
            break more;
        }
        assert!(begun.elapsed() < LONG, "{:?}", more.entries);
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(
        more.entries,
        [
            SessionEntry::You {
                text: "and now?".to_owned()
            },
            SessionEntry::Agent {
                text: "heard and now?".to_owned(),
                cut: false,
            },
            SessionEntry::StepLimit,
        ]
    );

    fixture.workspace.stop_session(id).expect("stop");
    let view = fixture.until(id, SessionPhase::Stopped);
    assert!(view.info.ended_ms.is_some());
    assert_eq!(
        fixture.workspace.say_to_session(id, "more"),
        Err(CommandError::NotYourTurn)
    );
}

#[test]
fn what_is_missing_reaches_the_page_by_its_name_and_nothing_starts() {
    let fixture = fixture();
    let missing = fixture.start(&Fake::missing(Availability::NotSignedIn), "hello");
    assert_eq!(
        serde_json::to_value(missing.expect("answer")).expect("json"),
        json!({ "state": "unavailable", "availability": "notSignedIn" })
    );
    assert_eq!(
        fixture.start(&Fake::unstartable(), "hello"),
        Err(CommandError::AgentNotStarted)
    );
    assert_eq!(
        fixture.start(&Fake::idle(), " \n"),
        Err(CommandError::InvalidMessage)
    );
    let list = fixture.workspace.session_list(&fixture.project.id);
    assert!(list.expect("list").sessions.is_empty());
}

#[test]
fn the_project_stays_open_while_a_session_runs() {
    let fixture = fixture();
    let workspace = &fixture.workspace;
    let other = added(workspace, &folder(&fixture.parent, "other"));
    workspace.open(&fixture.project.id).expect("back");
    let id = fixture.idle();
    let busy = Some(CommandError::SessionsRunning);

    assert_eq!(workspace.open(&other.id).err(), busy);
    assert_eq!(workspace.add(&folder(&fixture.parent, "new")).err(), busy);
    assert!(
        !fixture.parent.join("new").join(".liurium").exists(),
        "refused before anything is written"
    );
    assert_eq!(workspace.remove(&fixture.project.id).err(), busy);
    assert_eq!(workspace.separate_copy().err(), busy);
    assert_eq!(
        workspace
            .locate(&other.id, &fixture.parent.join("other"))
            .err(),
        busy
    );
    // None of these leaves the project.
    workspace.open(&fixture.project.id).expect("the same one");
    workspace.rename(&fixture.project.id, "Yard").expect("name");
    workspace.remove(&other.id).expect("another one");

    workspace.stop_sessions().expect("stopped");
    fixture.until(id, SessionPhase::Stopped);
    workspace.remove(&fixture.project.id).expect("removed");
}

#[test]
fn another_project_neither_lists_nor_reaches_the_session() {
    let fixture = fixture();
    let workspace = &fixture.workspace;
    let id = fixture.idle();
    workspace.stop_sessions().expect("stopped");
    let other = added(workspace, &folder(&fixture.parent, "other"));

    assert!(
        workspace
            .session_list(&other.id)
            .expect("list")
            .sessions
            .is_empty()
    );
    assert_eq!(
        workspace.session_list(&fixture.project.id),
        Err(CommandError::NoProject)
    );
    assert_eq!(workspace.session_view(id, 0), Err(CommandError::NotFound));
    assert_eq!(workspace.stop_session(id), Err(CommandError::NotFound));
    assert_eq!(
        workspace.say_to_session(id, "hi"),
        Err(CommandError::NotFound)
    );
    // Asked for by a page that still shows the first project.
    assert_eq!(
        fixture.start(&Fake::idle(), "hello"),
        Err(CommandError::NoProject)
    );
    assert_eq!(
        workspace.start_session(
            &fixture.project.id,
            "hello".to_owned(),
            SessionLevel::ReadOnly
        ),
        Err(CommandError::NoProject)
    );
    workspace.stop_sessions().expect("the late one too");
}

#[test]
fn only_stop_and_close_ends_the_sessions_when_the_window_closes() {
    let fixture = fixture();
    let workspace = &fixture.workspace;
    let id = fixture.idle();
    fixture.until(id, SessionPhase::Running);
    for choice in [
        CloseChoice::Stay,
        CloseChoice::Discard,
        CloseChoice::KeepBoth,
    ] {
        workspace
            .close_questions()
            .ask(CloseQuestion::Sessions { count: 1 });
        assert_eq!(
            workspace.answer_close_question(choice),
            Ok(CloseOutcome::Stays)
        );
        fixture.until(id, SessionPhase::Running);
    }
    // Without a question it does nothing either.
    assert_eq!(
        workspace.answer_close_question(CloseChoice::StopSessions),
        Ok(CloseOutcome::Stays)
    );
    fixture.until(id, SessionPhase::Running);

    workspace
        .close_questions()
        .ask(CloseQuestion::Sessions { count: 1 });
    assert_eq!(
        workspace.answer_close_question(CloseChoice::StopSessions),
        Ok(CloseOutcome::AsksAgain)
    );
    assert!(workspace.sessions().running().is_empty());
}

#[test]
fn a_project_keeps_its_own_list_of_blocked_paths() {
    let fixture = fixture();
    let workspace = &fixture.workspace;
    let id = &fixture.project.id;
    let garden = fixture.parent.join("garden");
    folder(&garden, "Private/Deep");
    fs::write(garden.join("n.md"), "note").expect("note");

    workspace.block_path(id, r"Private\Deep\").expect("folder");
    workspace.block_path(id, "n.md").expect("file");
    for (path, error) in [
        ("missing.md", CommandError::NotFound),
        ("../other", CommandError::InvalidPath),
        (".", CommandError::InvalidPath),
        ("", CommandError::InvalidPath),
        (r"C:\Windows", CommandError::InvalidPath),
    ] {
        assert_eq!(workspace.block_path(id, path), Err(error), "{path}");
    }

    let blocked = workspace.blocked_paths(id).expect("list");
    assert_eq!(blocked.own, ["Private/Deep", "n.md"]);
    for always in [".env", ".git", ".env.*", "*.pem"] {
        assert!(blocked.always.iter().any(|name| name == always));
    }

    // Also when it is gone by now.
    fs::remove_file(garden.join("n.md")).expect("gone");
    workspace.unblock_path(id, "n.md").expect("unblocked");
    assert_eq!(
        workspace.blocked_paths(id).expect("list").own,
        ["Private/Deep"]
    );
    assert_eq!(
        workspace.blocked_paths("another"),
        Err(CommandError::NoProject)
    );
}

#[test]
fn a_program_inside_the_project_is_neither_taken_nor_started() {
    let fixture = fixture();
    let workspace = &fixture.workspace;
    let inside = fixture.parent.join("garden").join("claude.exe");
    let outside = folder(&fixture.parent, "tools").join("claude.exe");
    let script = fixture.parent.join("tools").join("claude.cmd");
    for file in [&inside, &outside, &script] {
        fs::write(file, b"not a program").expect("file");
    }

    for refused in [&inside, &script, &fixture.parent.join("missing.exe")] {
        assert_eq!(
            workspace.choose_program(refused),
            Err(CommandError::UnsuitableProgram)
        );
    }
    assert!(!workspace.agent_program().expect("usual").chosen);

    workspace.choose_program(&outside).expect("chosen");
    let program = workspace.agent_program().expect("program");
    assert!(program.chosen);
    assert_eq!(program.path.as_deref(), outside.to_str());
    assert_eq!(
        workspace.startable_program().expect("program"),
        Some(outside)
    );
    // Chosen earlier, and then the folder around it became the project.
    let tools = added(workspace, &fixture.parent.join("tools"));
    assert_eq!(workspace.startable_program().expect("none"), None);
    assert_eq!(
        workspace.start_session(&tools.id, "hello".to_owned(), SessionLevel::ReadOnly),
        Ok(SessionStart::Unavailable {
            availability: Availability::NotInstalled
        })
    );

    workspace.forget_program().expect("forgotten");
    assert!(!workspace.agent_program().expect("usual").chosen);
}

#[test]
fn the_page_answers_a_sessions_question_once_and_brings_back_what_it_changed() {
    let fixture = fixture();
    fs::write(fixture.file("Plan.md"), "Old plan\n").expect("note");
    let (report, heard) = mpsc::channel();
    let report = std::sync::Mutex::new(report);
    let (id, writer) = fixture
        .editing(Level::EditWithApproval, move |agent| {
            agent.started();
            let answer = agent.call(change("Plan.md")).recv();
            report.lock().expect("report").send(answer).expect("sent");
            agent.until_stopped();
        })
        .expect("started");

    let view = fixture.until(id, SessionPhase::Waiting);
    assert_eq!(view.info.level, SessionLevel::EditWithApproval);
    assert_eq!(view.questions.len(), 1);
    assert_eq!(view.questions[0].target, "Plan.md");
    assert!(view.questions[0].restorable && !view.questions[0].sensitive);
    let question = view.questions[0].id;
    let workspace = &fixture.workspace;
    assert_eq!(
        workspace.answer_session(id, question, SessionAnswer::YesForFile),
        Ok(())
    );
    assert_eq!(heard.recv_timeout(LONG), Ok(Ok(Answer::YesForFile)));
    assert_eq!(
        workspace.answer_session(id, question, SessionAnswer::No),
        Err(CommandError::QuestionClosed)
    );
    assert_eq!(
        workspace.answer_session(id + 100, question, SessionAnswer::Yes),
        Err(CommandError::NotFound)
    );

    // What the door does once it is allowed.
    let prepared = writer
        .prepare(
            EDIT,
            json!({ "path": "Plan.md", "old": "Old", "new": "New" }),
        )
        .expect("a tool")
        .expect("prepared");
    assert_eq!(writer.apply(prepared).written, Some(Written::Changed));
    // Its old text stays while it runs, whatever outside agents keep (D3).
    let folder = writer.kept_folder().expect("kept");
    assert!(workspace.kept_in_use(&fixture.project.id).contains(&folder));

    let view = workspace.session_view(id, 0).expect("view");
    assert_eq!(view.changed.len(), 1);
    assert!(view.changed[0].restorable && !view.changed[0].created);
    let key = view.changed[0].key.clone();
    assert_eq!(
        workspace.restore_session_file(id, &key),
        Ok("Plan.md".to_owned())
    );
    assert_eq!(
        fs::read_to_string(fixture.file("Plan.md")).expect("file"),
        "Old plan\n"
    );
    assert_eq!(
        workspace.restore_session_file(id, &key),
        Err(CommandError::NotFound)
    );
    workspace.stop_session(id).expect("stopped");
    fixture.until(id, SessionPhase::Stopped);
}

#[test]
fn a_session_never_writes_over_text_the_user_has_not_saved() {
    let fixture = fixture();
    fs::write(fixture.file("Plan.md"), "Old plan\n").expect("note");
    let (id, writer) = fixture
        .editing(Level::EditFreely, |agent| {
            agent.started();
            agent.until_stopped();
        })
        .expect("started");
    let workspace = &fixture.workspace;
    let open = workspace.open_note("Plan.md", false).expect("opened");
    workspace
        .update_note("Plan.md", "Mine", false, open.revision)
        .expect("draft");

    let done = writer
        .prepare(
            EDIT,
            json!({ "path": "plan.md", "old": "Old", "new": "New" }),
        )
        .expect("a tool")
        .err()
        .expect("refused");

    assert_eq!(done.written, Some(Written::Unsaved));
    assert_eq!(
        fs::read_to_string(fixture.file("Plan.md")).expect("file"),
        "Old plan\n"
    );
    workspace.stop_session(id).expect("stopped");
    fixture.until(id, SessionPhase::Stopped);
}

#[test]
fn only_one_session_may_edit_and_a_level_only_goes_down() {
    let fixture = fixture();
    let idle = |agent: Control| {
        agent.started();
        agent.until_stopped();
    };
    let (id, _) = fixture.editing(Level::EditFreely, idle).expect("started");

    assert_eq!(
        fixture.editing(Level::EditWithApproval, idle).err(),
        Some(CommandError::AlreadyEditing)
    );
    let workspace = &fixture.workspace;
    assert_eq!(
        workspace.lower_session(id, SessionLevel::EditWithApproval),
        Ok(())
    );
    assert_eq!(
        workspace.lower_session(id, SessionLevel::EditFreely),
        Err(CommandError::OnlyDown)
    );
    let view = workspace.session_view(id, 0).expect("view");
    assert_eq!(view.info.level, SessionLevel::EditWithApproval);
    workspace.stop_session(id).expect("stopped");
    fixture.until(id, SessionPhase::Stopped);
}
