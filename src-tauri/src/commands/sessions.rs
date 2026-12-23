//! The page's side of agents' sessions (M5-007): start, watch, talk, stop; and with
//! M5-019 the level, the user's answers, and bringing back changed files. The page names
//! the project it means, and sees only sessions of the open one. Everything an agent
//! wrote is untrusted text.

use std::{sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use tauri::State;

use super::{
    CommandError, Workspace, closing::SESSIONS_END_WITHIN, meeting::millis, projects::blocking,
};
use crate::agents::{
    Availability,
    claude::{ClaudeCode, process},
    provider::{
        Answer, FileChange, Level, LineKind, Look, Outcome, Provider, Request, Tool, Turn, Written,
    },
    reading::Reader,
    session::{
        End, Entry, Failure, NotAnswered, NotSaid, Phase, QuestionId, Refusal, Session, SessionId,
        StartRefused,
    },
    writing::{ChangedFile, Desk, Why, Writer},
};
use crate::domain::agents as chosen;
use crate::storage::fs::{ProjectRoot, RelPath};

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
    /// A question waits for the user (M5-019).
    Waiting,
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
            Phase::Running => Self::Running,
            Phase::Waiting => Self::Waiting,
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
    pub level: SessionLevel,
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
            level: session.level().into(),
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

/// What a session may do (Agent Threat Model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionLevel.ts"))]
pub enum SessionLevel {
    ReadOnly,
    EditWithApproval,
    EditFreely,
}

impl From<Level> for SessionLevel {
    fn from(level: Level) -> Self {
        match level {
            Level::ReadOnly => Self::ReadOnly,
            Level::EditWithApproval => Self::EditWithApproval,
            Level::EditFreely => Self::EditFreely,
        }
    }
}

impl From<SessionLevel> for Level {
    fn from(level: SessionLevel) -> Self {
        match level {
            SessionLevel::ReadOnly => Self::ReadOnly,
            SessionLevel::EditWithApproval => Self::EditWithApproval,
            SessionLevel::EditFreely => Self::EditFreely,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionAnswer.ts"))]
pub enum SessionAnswer {
    Yes,
    /// Also every further change of this file in this session.
    YesForFile,
    No,
}

impl From<Answer> for SessionAnswer {
    fn from(answer: Answer) -> Self {
        match answer {
            Answer::Yes => Self::Yes,
            Answer::YesForFile => Self::YesForFile,
            Answer::No => Self::No,
        }
    }
}

impl From<SessionAnswer> for Answer {
    fn from(answer: SessionAnswer) -> Self {
        match answer {
            SessionAnswer::Yes => Self::Yes,
            SessionAnswer::YesForFile => Self::YesForFile,
            SessionAnswer::No => Self::No,
        }
    }
}

/// Why a tool call was refused without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionRefusal.ts"))]
pub enum SessionRefusal {
    UnknownTool,
    /// The session's level does not allow changes.
    Level,
    /// Too large to be shown whole.
    TooLarge,
}

/// How a change to a file ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionWritten.ts"))]
pub enum SessionWritten {
    Created,
    Changed,
    /// The file changed between the question and the yes; nothing was written.
    ChangedMeanwhile,
    /// The user has unsaved text for it in Liurium.
    Unsaved,
    /// Kept from agents, outside the project, or write-protected.
    Refused,
    /// The old text could not be kept, or the file could not be written.
    Failed,
}

impl From<Written> for SessionWritten {
    fn from(written: Written) -> Self {
        match written {
            Written::Created => Self::Created,
            Written::Changed => Self::Changed,
            Written::ChangedMeanwhile => Self::ChangedMeanwhile,
            Written::Unsaved => Self::Unsaved,
            Written::Refused => Self::Refused,
            Written::Failed => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionLineKind.ts"))]
pub enum SessionLineKind {
    Same,
    Removed,
    Added,
}

/// One line of a change, without its line break. Untrusted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionLine.ts"))]
pub struct SessionLine {
    pub kind: SessionLineKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionHunk.ts"))]
pub struct SessionHunk {
    /// Counted from 1.
    #[cfg_attr(test, ts(type = "number"))]
    pub old_start: usize,
    #[cfg_attr(test, ts(type = "number"))]
    pub new_start: usize,
    pub lines: Vec<SessionLine>,
}

/// An open question: a change to a file, all of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionQuestion.ts"))]
pub struct SessionQuestion {
    #[cfg_attr(test, ts(type = "number"))]
    pub id: u64,
    pub target: String,
    /// There is no file yet.
    pub created: bool,
    /// Runs or configures programs by itself: no "allow this file".
    pub sensitive: bool,
    /// What the file says now can come back.
    pub restorable: bool,
    pub hunks: Vec<SessionHunk>,
}

impl SessionQuestion {
    fn of(id: QuestionId, change: FileChange) -> Self {
        Self {
            id: id.0,
            target: change.target,
            created: change.created,
            sensitive: change.sensitive,
            restorable: change.restorable,
            hunks: change
                .hunks
                .into_iter()
                .map(|hunk| SessionHunk {
                    old_start: hunk.old_start,
                    new_start: hunk.new_start,
                    lines: hunk
                        .lines
                        .into_iter()
                        .map(|line| SessionLine {
                            kind: match line.kind {
                                LineKind::Same => SessionLineKind::Same,
                                LineKind::Removed => SessionLineKind::Removed,
                                LineKind::Added => SessionLineKind::Added,
                            },
                            text: line.text,
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

/// A file the session changed, which "Restore" brings back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "SessionChangedFile.ts"))]
pub struct SessionChangedFile {
    pub target: String,
    /// What to name it by when restoring.
    pub key: String,
    /// The session made it; restoring puts it in the trash.
    pub created: bool,
    /// Its old text is still kept.
    pub restorable: bool,
}

impl From<ChangedFile> for SessionChangedFile {
    fn from(file: ChangedFile) -> Self {
        Self {
            target: file.target,
            key: file.key,
            created: file.created,
            restorable: file.restorable,
        }
    }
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
    /// A question for the user (M5-019).
    Asked {
        #[cfg_attr(test, ts(type = "number"))]
        question: u64,
        target: String,
    },
    Answered {
        #[cfg_attr(test, ts(type = "number"))]
        question: u64,
        answer: SessionAnswer,
    },
    /// Nobody answered in time, so it counted as no.
    Unanswered {
        #[cfg_attr(test, ts(type = "number"))]
        question: u64,
    },
    /// Refused without asking.
    Refused {
        target: String,
        reason: SessionRefusal,
    },
    /// Liurium changed a file for the agent, or did not.
    Wrote {
        target: String,
        written: SessionWritten,
    },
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
            Entry::Asked { question, target } => Self::Asked {
                question: question.0,
                target,
            },
            Entry::Answered { question, answer } => Self::Answered {
                question: question.0,
                answer: answer.into(),
            },
            Entry::Unanswered { question } => Self::Unanswered {
                question: question.0,
            },
            Entry::Refused { target, reason } => Self::Refused {
                target,
                reason: match reason {
                    Refusal::UnknownTool => SessionRefusal::UnknownTool,
                    Refusal::Level => SessionRefusal::Level,
                    Refusal::TooLarge => SessionRefusal::TooLarge,
                },
            },
            Entry::Wrote { target, written } => Self::Wrote {
                target,
                written: written.into(),
            },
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
    /// Open now, oldest first.
    pub questions: Vec<SessionQuestion>,
    /// Files this session changed, in the order of their first change.
    pub changed: Vec<SessionChangedFile>,
}

/// What a session's writer needs from the workspace, for one project.
struct ProjectDesk {
    workspace: Workspace,
    project: String,
    root: ProjectRoot,
}

impl Desk for ProjectDesk {
    fn blocked(&self) -> Option<Vec<RelPath>> {
        chosen::blocked(&self.workspace.app().ok()?, &self.project).ok()
    }

    fn while_saved(
        &self,
        place: &RelPath,
        work: &mut dyn FnMut() -> Result<(), Why>,
    ) -> Result<(), Why> {
        let mut done = Ok(());
        let held = self
            .workspace
            .editor()
            .while_saved(&self.project, place, || {
                done = work();
                Ok(())
            });
        match held {
            Ok(()) => done,
            Err(CommandError::Unsaved) => Err(Why::Unsaved),
            Err(_) => Err(Why::Unknown),
        }
    }

    fn kept_in_use(&self) -> Vec<String> {
        self.workspace.kept_in_use(&self.project)
    }

    fn written(&self) {
        self.workspace.look_now(&self.project, &self.root);
    }
}

fn restore_error(why: Why) -> CommandError {
    match why {
        Why::Fs(error) => error.into(),
        Why::Unsaved => CommandError::Unsaved,
        Why::NotKept => CommandError::NotKept,
        Why::KeptGone => CommandError::KeptGone,
        Why::NotChanged => CommandError::NotFound,
        Why::Unknown => CommandError::Internal,
    }
}

impl Workspace {
    fn claude(&self, project: &str, level: Level) -> Result<(ClaudeCode, Request), CommandError> {
        let root = self.named_root(project)?;
        let folder = root.path().to_owned();
        let (workspace, id) = (self.clone(), project.to_owned());
        // Asked with every call, so a new entry counts at once. A list that cannot be
        // read lets nothing through.
        let own = move || chosen::blocked(&workspace.app().ok()?, &id).ok();
        let writer = level
            .may_edit()
            .then(|| self.session_writer(project, &root));
        let claude = ClaudeCode {
            exe: self.startable_program()?,
            helper: std::env::current_exe().map_err(|_| CommandError::Internal)?,
            room: process::room(self.app_dir()?).map_err(|_| CommandError::Internal)?,
            reader: Arc::new(Reader::new(root, Box::new(own))),
            writer: writer.clone(),
        };
        let request = Request {
            project: project.to_owned(),
            folder,
            level,
            prompt: String::new(),
            writer,
        };
        Ok((claude, request))
    }

    /// What changes files for one session in a project.
    pub(super) fn session_writer(&self, project: &str, root: &ProjectRoot) -> Arc<Writer> {
        let desk = ProjectDesk {
            workspace: self.clone(),
            project: project.to_owned(),
            root: root.clone(),
        };
        Arc::new(Writer::new(root.clone(), Box::new(desk)))
    }

    pub fn start_session(
        &self,
        project: &str,
        prompt: String,
        level: SessionLevel,
    ) -> Result<SessionStart, CommandError> {
        let (claude, request) = self.claude(project, level.into())?;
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
                    StartRefused::AlreadyEditing => CommandError::AlreadyEditing,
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
        let changed = session
            .writer()
            .map(|writer| writer.changed())
            .unwrap_or_default();
        Ok(SessionView {
            info: SessionInfo::of(&session),
            entries: view
                .entries
                .into_iter()
                .filter_map(SessionEntry::of)
                .collect(),
            seen: view.seen,
            dropped: view.dropped,
            questions: view
                .questions
                .into_iter()
                .filter_map(|question| match question.tool {
                    Tool::Change(change) => Some(SessionQuestion::of(question.id, change)),
                    // Not asked: reading is Liurium's own, and the rest is refused.
                    Tool::Read { .. } | Tool::Unknown { .. } => None,
                })
                .collect(),
            changed: changed.into_iter().map(Into::into).collect(),
        })
    }

    /// The user's answer to an open question of a session of the open project (T21).
    pub fn answer_session(
        &self,
        id: u64,
        question: u64,
        answer: SessionAnswer,
    ) -> Result<(), CommandError> {
        self.session(id)?
            .answer(QuestionId(question), answer.into())
            .map_err(|error| match error {
                NotAnswered::NotOpen => CommandError::QuestionClosed,
                NotAnswered::NotForFile => CommandError::InvalidAnswer,
            })
    }

    /// Takes rights away from a running session; never gives any.
    pub fn lower_session(&self, id: u64, level: SessionLevel) -> Result<(), CommandError> {
        self.session(id)?
            .lower(level.into())
            .map_err(|_| CommandError::OnlyDown)
    }

    /// Brings back what a file said before the session first changed it. Returns its path.
    pub fn restore_session_file(&self, id: u64, key: &str) -> Result<String, CommandError> {
        let session = self.session(id)?;
        let writer = session.writer().ok_or(CommandError::NotFound)?;
        writer.restore(key).map_err(restore_error)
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
    level: SessionLevel,
    workspace: State<'_, Workspace>,
) -> Result<SessionStart, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.start_session(&project, prompt, level)).await
}

#[tauri::command]
pub async fn answer_session(
    id: u64,
    question: u64,
    answer: SessionAnswer,
    workspace: State<'_, Workspace>,
) -> Result<(), CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.answer_session(id, question, answer)).await
}

#[tauri::command]
pub async fn lower_session(
    id: u64,
    level: SessionLevel,
    workspace: State<'_, Workspace>,
) -> Result<(), CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.lower_session(id, level)).await
}

#[tauri::command]
pub async fn restore_session_file(
    id: u64,
    key: String,
    workspace: State<'_, Workspace>,
) -> Result<String, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.restore_session_file(id, &key)).await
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
