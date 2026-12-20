//! The page's side of agents' sessions (M5-007): start, watch, talk, stop. The page names
//! the project it means, and sees only sessions of the open one. Everything an agent
//! wrote is untrusted text.

use std::{sync::Arc, time::Duration};

use serde::Serialize;
use tauri::State;

use super::{
    CommandError, Workspace, closing::SESSIONS_END_WITHIN, meeting::millis, projects::blocking,
};
use crate::agents::{
    Availability,
    claude::{ClaudeCode, process},
    provider::{Level, Look, Outcome, Provider, Request, Turn},
    reading::Reader,
    session::{End, Entry, Failure, NotSaid, Phase, Session, SessionId, StartRefused},
};
use crate::domain::agents as chosen;

/// A waiting page asks again after this long, so a reloaded page leaves nothing behind.
const WAIT_AT_MOST: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionStart.ts"))]
pub enum SessionStart {
    Started {
        #[cfg_attr(test, ts(type = "number"))]
        id: u64,
    },
    /// Something is missing; nothing was started.
    Unavailable { availability: Availability },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionPhase.ts"))]
pub enum SessionPhase {
    Starting,
    Running,
    YourTurn,
    Stopping,
    /// Ended by the user.
    Stopped,
    Finished,
    /// It gave no sign of life in time.
    NoStart,
    Crashed,
    /// The program reported that it failed.
    Failed,
    /// The program did not run as Liurium told it to, so Liurium ended it.
    NotAsAsked,
}

impl From<Phase> for SessionPhase {
    fn from(phase: Phase) -> Self {
        match phase {
            Phase::Starting => Self::Starting,
            // Nothing is asked while sessions only read (M5-019).
            Phase::Running | Phase::Waiting => Self::Running,
            Phase::YourTurn => Self::YourTurn,
            Phase::Stopping => Self::Stopping,
            Phase::Ended(End::Stopped) => Self::Stopped,
            Phase::Ended(End::Finished) => Self::Finished,
            Phase::Ended(End::Failed(failure)) => match failure {
                Failure::NoStart => Self::NoStart,
                Failure::Crashed => Self::Crashed,
                Failure::Reported => Self::Failed,
                Failure::NotAsAsked | Failure::TooManyQuestions => Self::NotAsAsked,
            },
        }
    }
}

/// One session in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionInfo.ts"))]
pub struct SessionInfo {
    #[cfg_attr(test, ts(type = "number"))]
    pub id: u64,
    /// The first line of the first message, shortened.
    pub title: String,
    pub phase: SessionPhase,
    #[cfg_attr(test, ts(type = "number"))]
    pub since_ms: i64,
    /// `null` while something of it may still run.
    #[cfg_attr(test, ts(type = "number | null"))]
    pub ended_ms: Option<i64>,
}

impl SessionInfo {
    fn of(session: &Session) -> Self {
        let about = session.about();
        Self {
            id: session.id().0,
            title: about.title.clone(),
            phase: session.phase().into(),
            since_ms: millis(about.since),
            ended_ms: session.ended_at().map(millis),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionList.ts"))]
pub struct SessionList {
    /// The newest first.
    pub sessions: Vec<SessionInfo>,
    /// To wait with for the next change of any session.
    #[cfg_attr(test, ts(type = "number"))]
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionLook.ts"))]
pub enum SessionLook {
    Read,
    List,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionOutcome.ts"))]
pub enum SessionOutcome {
    Done,
    /// Liurium keeps it from agents, or it is outside the project.
    Refused,
    /// Nothing is there, or it cannot be read as text.
    Failed,
}

/// One thing that happened, in order. All text is plain text, never markup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "what",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionEntry.ts"))]
pub enum SessionEntry {
    You {
        text: String,
    },
    /// `cut` when the agent sent more than Liurium keeps of one piece.
    Agent {
        text: String,
        cut: bool,
    },
    /// Liurium read something for the agent, or refused to.
    Looked {
        look: SessionLook,
        target: String,
        outcome: SessionOutcome,
    },
    /// The answer stopped after as many steps as one message may take.
    StepLimit,
    /// The program reported an error in this answer and goes on.
    AnswerFailed,
}

impl SessionEntry {
    fn of(entry: Entry) -> Option<Self> {
        Some(match entry {
            Entry::You { text } => Self::You { text },
            Entry::Text { text, cut } => Self::Agent { text, cut },
            Entry::Looked {
                look,
                target,
                outcome,
            } => Self::Looked {
                look: match look {
                    Look::Read => SessionLook::Read,
                    Look::List => SessionLook::List,
                    Look::Search => SessionLook::Search,
                },
                target,
                outcome: match outcome {
                    Outcome::Done => SessionOutcome::Done,
                    Outcome::Refused => SessionOutcome::Refused,
                    Outcome::Failed => SessionOutcome::Failed,
                },
            },
            Entry::CutShort(Turn::Limit) => Self::StepLimit,
            Entry::CutShort(Turn::Failed) => Self::AnswerFailed,
            Entry::CutShort(Turn::Done) => return None,
            // Come with changes to files (M5-019). Claude Code has no tool of its own
            // here, so it reports none.
            Entry::Asked { .. } | Entry::Answered { .. } | Entry::Refused { .. } => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionView.ts"))]
pub struct SessionView {
    pub info: SessionInfo,
    /// Those after the number the page had seen.
    pub entries: Vec<SessionEntry>,
    /// To ask with next time.
    #[cfg_attr(test, ts(type = "number"))]
    pub seen: u64,
    /// The oldest ones, gone because a session keeps only so much.
    #[cfg_attr(test, ts(type = "number"))]
    pub dropped: u64,
}

impl Workspace {
    fn claude(&self, project: &str) -> Result<(ClaudeCode, Request), CommandError> {
        let root = self.named_root(project)?;
        let folder = root.path().to_owned();
        let (workspace, id) = (self.clone(), project.to_owned());
        // Asked with every call, so a new entry counts at once. A list that cannot be
        // read lets nothing through.
        let own = move || chosen::blocked(&workspace.app().ok()?, &id).ok();
        let claude = ClaudeCode {
            exe: self.startable_program()?,
            helper: std::env::current_exe().map_err(|_| CommandError::Internal)?,
            room: process::room(self.app_dir()?).map_err(|_| CommandError::Internal)?,
            reader: Arc::new(Reader::new(root, Box::new(own))),
        };
        let request = Request {
            project: project.to_owned(),
            folder,
            level: Level::ReadOnly,
            prompt: String::new(),
        };
        Ok((claude, request))
    }

    pub fn start_session(
        &self,
        project: &str,
        prompt: String,
    ) -> Result<SessionStart, CommandError> {
        let (claude, request) = self.claude(project)?;
        self.start_with(&claude, &Request { prompt, ..request })
    }

    /// Apart, so tests start a program of their own.
    pub(super) fn start_with(
        &self,
        provider: &dyn Provider,
        request: &Request,
    ) -> Result<SessionStart, CommandError> {
        let session = match self.sessions().start(provider, request) {
            Ok(session) => session,
            Err(StartRefused::Unavailable(availability)) => {
                return Ok(SessionStart::Unavailable { availability });
            }
            Err(refused) => {
                return Err(match refused {
                    StartRefused::Message => CommandError::InvalidMessage,
                    StartRefused::TooManySessions => CommandError::TooManySessions,
                    _ => CommandError::AgentNotStarted,
                });
            }
        };
        // The check took seconds, in which the project may have changed. From here on it
        // cannot: a running session keeps it open.
        if let Err(error) = self.named_root(&request.project) {
            session.stop();
            return Err(error);
        }
        Ok(SessionStart::Started { id: session.id().0 })
    }

    pub fn session_list(&self, project: &str) -> Result<SessionList, CommandError> {
        self.named_root(project)?;
        // Before the sessions: a change in between is then seen by the next wait.
        let revision = self.sessions().revision();
        let mut sessions = self.sessions().all();
        sessions.retain(|session| session.about().project == project);
        Ok(SessionList {
            sessions: sessions.iter().rev().map(SessionInfo::of).collect(),
            revision,
        })
    }

    /// A session of the open project.
    fn session(&self, id: u64) -> Result<Session, CommandError> {
        let session = self
            .sessions()
            .get(SessionId(id))
            .ok_or(CommandError::NotFound)?;
        self.named_root(&session.about().project)
            .map_err(|_| CommandError::NotFound)?;
        Ok(session)
    }

    pub fn session_view(&self, id: u64, seen: u64) -> Result<SessionView, CommandError> {
        let session = self.session(id)?;
        let view = session.view(seen);
        Ok(SessionView {
            info: SessionInfo::of(&session),
            entries: view
                .entries
                .into_iter()
                .filter_map(SessionEntry::of)
                .collect(),
            seen: view.seen,
            dropped: view.dropped,
        })
    }

    pub fn say_to_session(&self, id: u64, text: &str) -> Result<(), CommandError> {
        self.session(id)?.say(text).map_err(|error| match error {
            NotSaid::NotYourTurn => CommandError::NotYourTurn,
            NotSaid::Message => CommandError::InvalidMessage,
        })
    }

    pub fn stop_session(&self, id: u64) -> Result<(), CommandError> {
        self.session(id)?.stop();
        Ok(())
    }

    /// Returns once nothing of them runs any more.
    pub fn stop_sessions(&self) -> Result<(), CommandError> {
        if self.sessions().stop_all(SESSIONS_END_WITHIN) {
            Ok(())
        } else {
            Err(CommandError::SessionsRunning)
        }
    }
}

#[tauri::command]
pub async fn start_session(
    project: String,
    prompt: String,
    workspace: State<'_, Workspace>,
) -> Result<SessionStart, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.start_session(&project, prompt)).await
}

#[tauri::command]
pub async fn session_list(
    project: String,
    workspace: State<'_, Workspace>,
) -> Result<SessionList, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.session_list(&project)).await
}

/// Waits until any session changed, at most 30 seconds. Returns the count of changes.
#[tauri::command]
pub async fn wait_sessions(
    seen: u64,
    workspace: State<'_, Workspace>,
) -> Result<u64, CommandError> {
    let sessions = workspace.sessions().clone();
    blocking(move || Ok(sessions.wait(seen, WAIT_AT_MOST))).await
}

#[tauri::command]
pub async fn session_view(
    id: u64,
    seen: u64,
    workspace: State<'_, Workspace>,
) -> Result<SessionView, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.session_view(id, seen)).await
}

#[tauri::command]
pub async fn say_to_session(
    id: u64,
    text: String,
    workspace: State<'_, Workspace>,
) -> Result<(), CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.say_to_session(id, &text)).await
}

#[tauri::command]
pub async fn stop_session(id: u64, workspace: State<'_, Workspace>) -> Result<(), CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.stop_session(id)).await
}

/// After the user agreed, before another project opens or Liurium restarts.
#[tauri::command]
pub async fn stop_sessions(workspace: State<'_, Workspace>) -> Result<(), CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.stop_sessions()).await
}
