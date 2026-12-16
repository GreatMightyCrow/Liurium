//! Agent sessions: states, questions, limits. One thread per session looks after its
//! agent, from the start until nothing of it runs any more.
//!
//! Nothing is allowed without the user here: every tool call becomes a question or is
//! refused. Answering reads and free edits by itself needs the path check (M5-007).

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use super::provider::{
    AgentEvent, Answer, Availability, Level, Provider, Reply, Request, RunningAgent, Tool,
};

/// Sessions at once in the whole app, and how many of them may change files (ADR-0025).
pub const MAX_SESSIONS: usize = 3;
pub const MAX_EDITING: usize = 1;
/// Ended sessions stay readable until this many newer ones have ended.
pub const ENDED_KEPT: usize = 10;

pub const MAX_TEXT: usize = 64 * 1024;
pub const MAX_ENTRIES: usize = 2000;
pub const MAX_KEPT: usize = 4 * 1024 * 1024;
/// A question is shown whole or not asked: a larger tool call is refused.
pub const MAX_TOOL: usize = 1024 * 1024;
pub const MAX_QUESTIONS: usize = 32;

/// How long an agent may take for its first event, and to end once asked to stop.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    pub start: Duration,
    pub stop: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(30),
            stop: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SessionId(u64);

/// Counts within one session; a question of another session has another session's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuestionId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    /// At least one question is open.
    Waiting,
    /// On its way to its end; the program may still run.
    Stopping,
    /// Nothing of the agent runs any more.
    Ended(End),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Finished,
    /// By the user.
    Stopped,
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// No sign of life in time.
    NoStart,
    /// The connection to the program was lost.
    Crashed,
    /// The program reported that it failed.
    Reported,
    TooManyQuestions,
}

/// One line of what happened. Entries are only added, never changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// `cut` when the agent sent more than `MAX_TEXT` at once.
    Text { text: String, cut: bool },
    Asked {
        question: QuestionId,
        target: String,
    },
    Answered {
        question: QuestionId,
        answer: Answer,
    },
    /// Refused without asking.
    Refused { target: String, reason: Refusal },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    UnknownTool,
    /// The level does not allow changes.
    Level,
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: QuestionId,
    pub tool: Tool,
}

/// A session as it is now. `entries` starts after the number the caller has seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub phase: Phase,
    pub level: Level,
    /// Entries ever added; the number to ask with next time.
    pub seen: u64,
    /// Entries that went because of the limits, since the start.
    pub dropped: u64,
    pub entries: Vec<Entry>,
    pub questions: Vec<Question>,
    /// Grows with every change; see `Session::wait`.
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartRefused {
    Unavailable(Availability),
    TooManySessions,
    /// Another session may already change files.
    AlreadyEditing,
    NotStarted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotOpen;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlyDown;

struct State {
    level: Level,
    started: bool,
    stop_asked: bool,
    /// How it will end, or ended. The first reason counts.
    end: Option<End>,
    /// Nothing of the agent runs any more.
    gone: bool,
    entries: VecDeque<Entry>,
    kept: usize,
    added: u64,
    questions: BTreeMap<QuestionId, (Tool, Reply)>,
    asked: u64,
    revision: u64,
}

/// Replies taken out under the lock. They say no when dropped, which must happen after
/// the lock is released: carrying an answer is the provider's code.
type Refused = Vec<Reply>;

impl State {
    fn new(level: Level) -> Self {
        Self {
            level,
            started: false,
            stop_asked: false,
            end: None,
            gone: false,
            entries: VecDeque::new(),
            kept: 0,
            added: 0,
            questions: BTreeMap::new(),
            asked: 0,
            revision: 0,
        }
    }

    fn ending(&self) -> bool {
        self.stop_asked || self.end.is_some()
    }

    fn phase(&self) -> Phase {
        match self.end {
            Some(end) if self.gone => Phase::Ended(end),
            _ if self.ending() => Phase::Stopping,
            _ if !self.started => Phase::Starting,
            _ if !self.questions.is_empty() => Phase::Waiting,
            _ => Phase::Running,
        }
    }

    fn add(&mut self, entry: Entry) {
        self.kept += size(&entry);
        self.entries.push_back(entry);
        self.added += 1;
        while self.entries.len() > MAX_ENTRIES || self.kept > MAX_KEPT {
            let Some(oldest) = self.entries.pop_front() else {
                break;
            };
            self.kept -= size(&oldest);
        }
    }

    /// Entries that went. Those left are always the newest.
    fn dropped(&self) -> u64 {
        self.added - self.entries.len() as u64
    }

    fn refuse_open(&mut self, keep: impl Fn(&Tool) -> bool) -> Refused {
        let (kept, refused): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut self.questions)
            .into_iter()
            .partition(|(_, (tool, _))| keep(tool));
        self.questions = kept;
        refused
            .into_iter()
            .map(|(question, (_, reply))| {
                self.add(Entry::Answered {
                    question,
                    answer: Answer::No,
                });
                reply
            })
            .collect()
    }

    fn finish(&mut self, end: End) -> Refused {
        self.end.get_or_insert(end);
        self.refuse_open(|_| false)
    }

    /// `None` when the event changes nothing.
    fn apply(&mut self, event: AgentEvent) -> Option<Refused> {
        Some(match event {
            // Also while stopping: it says that the program is done.
            AgentEvent::Ended { success } => self.finish(match success {
                // An end without a start did not do what was asked.
                true if self.started => End::Finished,
                true => End::Failed(Failure::NoStart),
                false => End::Failed(Failure::Reported),
            }),
            AgentEvent::ToolCall { reply, .. } if self.ending() || !self.started => vec![reply],
            _ if self.ending() => return None,
            AgentEvent::Started => {
                self.started = true;
                Vec::new()
            }
            AgentEvent::Text(_) if !self.started => return None,
            AgentEvent::Text(text) => {
                let (text, cut) = shorten(text);
                self.add(Entry::Text { text, cut });
                Vec::new()
            }
            AgentEvent::ToolCall { tool, reply } => self.call(tool, reply),
        })
    }

    fn call(&mut self, tool: Tool, reply: Reply) -> Refused {
        let (target, length) = match &tool {
            Tool::Read { target } => (target, target.len()),
            Tool::Change { target, change } => (target, target.len() + change.len()),
            Tool::Unknown { name } => (name, name.len()),
        };
        let target = shorten(target.clone()).0;
        let reason = match &tool {
            Tool::Unknown { .. } => Some(Refusal::UnknownTool),
            Tool::Change { .. } if !self.level.may_edit() => Some(Refusal::Level),
            _ if length > MAX_TOOL => Some(Refusal::TooLarge),
            _ => None,
        };
        if let Some(reason) = reason {
            self.add(Entry::Refused { target, reason });
            return vec![reply];
        }
        if self.questions.len() >= MAX_QUESTIONS {
            let mut refused = self.finish(End::Failed(Failure::TooManyQuestions));
            refused.push(reply);
            return refused;
        }
        self.asked += 1;
        let question = QuestionId(self.asked);
        self.add(Entry::Asked { question, target });
        self.questions.insert(question, (tool, reply));
        Vec::new()
    }
}

fn size(entry: &Entry) -> usize {
    match entry {
        Entry::Text { text, .. } => text.len(),
        Entry::Asked { target, .. } | Entry::Refused { target, .. } => target.len(),
        Entry::Answered { .. } => 0,
    }
}

/// At most `MAX_TEXT` bytes, never through the middle of a character.
fn shorten(mut text: String) -> (String, bool) {
    let cut = text.len() > MAX_TEXT;
    if cut {
        text.truncate(text.floor_char_boundary(MAX_TEXT));
        text.shrink_to_fit();
    }
    (text, cut)
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    /// A panic elsewhere must not keep a session from being stopped.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state, wakes whoever waits, and only then lets the replies go.
    /// With `None` nothing changed and nobody is woken.
    fn change(&self, change: impl FnOnce(&mut State) -> Option<Refused>) {
        let mut state = self.lock();
        let Some(refused) = change(&mut state) else {
            return;
        };
        state.revision += 1;
        drop(state);
        self.changed.notify_all();
        drop(refused);
    }

    fn wait_while(&self, at_most: Option<Duration>, waiting: impl Fn(&State) -> bool) {
        let state = self.lock();
        // What was waited for is read again by the caller, also after a poisoned lock.
        match at_most {
            Some(at_most) => drop(
                self.changed
                    .wait_timeout_while(state, at_most, |state| waiting(state)),
            ),
            None => drop(self.changed.wait_while(state, |state| waiting(state))),
        }
    }
}

struct Connection(Arc<Shared>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0
            .change(|state| Some(state.finish(End::Failed(Failure::Crashed))));
    }
}

/// Where a provider sends its events. The session ends as crashed when the last clone
/// goes without an `Ended`.
#[derive(Clone)]
pub struct EventSink(Arc<Connection>);

impl EventSink {
    pub fn send(&self, event: AgentEvent) {
        self.0.0.change(|state| state.apply(event));
    }
}

/// A handle to one session. Dropping it changes nothing.
#[derive(Clone)]
pub struct Session {
    id: SessionId,
    shared: Arc<Shared>,
}

impl Session {
    pub fn id(&self) -> SessionId {
        self.id
    }

    pub fn view(&self, seen: u64) -> View {
        let state = self.shared.lock();
        let dropped = state.dropped();
        let skip = usize::try_from(seen.saturating_sub(dropped)).unwrap_or(usize::MAX);
        View {
            phase: state.phase(),
            level: state.level,
            seen: state.added,
            dropped,
            entries: state.entries.iter().skip(skip).cloned().collect(),
            questions: state
                .questions
                .iter()
                .map(|(id, (tool, _))| Question {
                    id: *id,
                    tool: tool.clone(),
                })
                .collect(),
            revision: state.revision,
        }
    }

    /// The revision once it differs from `seen`, or `seen` after `at_most`.
    pub fn wait(&self, seen: u64, at_most: Duration) -> u64 {
        self.shared
            .wait_while(Some(at_most), |state| state.revision == seen);
        self.shared.lock().revision
    }

    /// The user's answer. Counts once, and only for a question that is open now.
    pub fn answer(&self, question: QuestionId, answer: Answer) -> Result<(), NotOpen> {
        let mut taken = None;
        self.shared.change(|state| {
            let (_, reply) = state.questions.remove(&question)?;
            state.add(Entry::Answered { question, answer });
            taken = Some(reply);
            Some(Vec::new())
        });
        taken.ok_or(NotOpen)?.send(answer);
        Ok(())
    }

    /// A running session can only lose rights. Open questions the new level does not
    /// allow are answered with no.
    pub fn lower(&self, level: Level) -> Result<(), OnlyDown> {
        let mut result = Err(OnlyDown);
        self.shared.change(|state| {
            if level > state.level {
                return None;
            }
            state.level = level;
            result = Ok(());
            Some(state.refuse_open(|tool| level.may_edit() || !matches!(tool, Tool::Change { .. })))
        });
        result
    }

    /// Stops the agent; returns at once. Nothing it sends counts from here on.
    pub fn stop(&self) {
        self.shared.change(|state| {
            if state.ending() {
                return None;
            }
            state.stop_asked = true;
            Some(state.refuse_open(|_| false))
        });
    }

    fn ended(&self) -> bool {
        self.shared.lock().gone
    }
}

/// Looks after one agent until nothing of it runs any more.
fn look_after(shared: &Shared, mut agent: Box<dyn RunningAgent>, patience: Patience) {
    shared.wait_while(Some(patience.start), |state| {
        !state.started && !state.ending()
    });
    shared.change(|state| {
        if state.started || state.ending() {
            return None;
        }
        Some(state.finish(End::Failed(Failure::NoStart)))
    });
    shared.wait_while(None, |state| !state.ending());
    if shared.lock().end.is_none() {
        agent.stop();
        shared.wait_while(Some(patience.stop), |state| state.end.is_none());
    }
    agent.kill();
    drop(agent);
    shared.change(|state| {
        if state.stop_asked {
            state.end = Some(End::Stopped);
        }
        state.gone = true;
        Some(Vec::new())
    });
}

struct Held {
    session: Session,
    /// Started with a level that may edit. Stays so until the end, also after the level
    /// went down: a change allowed before may still be on its way.
    editing: bool,
}

/// All sessions of the app.
#[derive(Clone, Default)]
pub struct Sessions {
    patience: Patience,
    held: Arc<Mutex<(u64, Vec<Held>)>>,
}

impl Sessions {
    #[cfg(test)]
    pub fn with_patience(patience: Patience) -> Self {
        Self {
            patience,
            ..Self::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, (u64, Vec<Held>)> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn start(
        &self,
        provider: &dyn Provider,
        request: &Request,
    ) -> Result<Session, StartRefused> {
        let availability = provider.availability();
        if availability != Availability::Ready {
            return Err(StartRefused::Unavailable(availability));
        }
        // Takes its place first, so two starts at once cannot both get the last one.
        let session = self.take_place(request.level)?;
        let events = EventSink(Arc::new(Connection(session.shared.clone())));
        let Ok(agent) = provider.start(request, events) else {
            self.lock().1.retain(|held| held.session.id != session.id);
            return Err(StartRefused::NotStarted);
        };
        let (shared, patience) = (session.shared.clone(), self.patience);
        std::thread::spawn(move || look_after(&shared, agent, patience));
        Ok(session)
    }

    fn take_place(&self, level: Level) -> Result<Session, StartRefused> {
        let (last, held) = &mut *self.lock();
        let running = || held.iter().filter(|held| !held.session.ended());
        if running().count() >= MAX_SESSIONS {
            return Err(StartRefused::TooManySessions);
        }
        if level.may_edit() && running().filter(|held| held.editing).count() >= MAX_EDITING {
            return Err(StartRefused::AlreadyEditing);
        }
        *last += 1;
        let session = Session {
            id: SessionId(*last),
            shared: Arc::new(Shared {
                state: Mutex::new(State::new(level)),
                changed: Condvar::new(),
            }),
        };
        held.push(Held {
            session: session.clone(),
            editing: level.may_edit(),
        });
        let mut too_many = held
            .iter()
            .filter(|held| held.session.ended())
            .count()
            .saturating_sub(ENDED_KEPT);
        held.retain(|held| {
            let goes = too_many > 0 && held.session.ended();
            too_many -= usize::from(goes);
            !goes
        });
        Ok(session)
    }

    /// Running and recently ended sessions, oldest first.
    pub fn all(&self) -> Vec<Session> {
        self.lock()
            .1
            .iter()
            .map(|held| held.session.clone())
            .collect()
    }

    pub fn get(&self, id: SessionId) -> Option<Session> {
        self.all().into_iter().find(|session| session.id == id)
    }
}
