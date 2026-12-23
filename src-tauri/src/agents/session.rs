//! Agent sessions: states, questions, limits. One thread per session looks after its
//! agent, from the start until nothing of it runs any more.
//!
//! Nothing is allowed without the user here: every tool call becomes a question or is
//! refused, unless the user chose a level or a file for which it is not asked (Agent
//! Threat Model). Reading goes through Liurium's own tools, which check the path
//! themselves (`reading`), and only shows up here; so does writing (`writing`).

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use super::provider::{
    AgentEvent, Answer, Availability, Level, Look, Outcome, Provider, Reply, Request, RunningAgent,
    Tool, Turn, Written,
};
use super::writing::Writer;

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
/// One message of the user, in bytes.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// In characters.
const MAX_TITLE: usize = 120;

/// How long an agent may take for its first event, and to end once asked to stop, and
/// how long a question waits for the user before it counts as no (M5-019, D2).
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    pub start: Duration,
    pub stop: Duration,
    pub answer: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(30),
            stop: Duration::from_secs(5),
            answer: Duration::from_secs(15 * 60),
        }
    }
}

/// How often a quiet program is looked at, and how long the rest of its output may take
/// once it has ended.
const LOOK_EVERY: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SessionId(pub u64);

/// Counts within one session; a question of another session has another session's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuestionId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    /// At least one question is open.
    Waiting,
    /// The agent has answered and waits for the user's next message.
    YourTurn,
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
    /// The program did not run as it was told to, so it was stopped (Agent Threat
    /// Model, third layer).
    NotAsAsked,
}

/// One line of what happened. Entries are only added, never changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// What the user wrote.
    You { text: String },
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
    /// Nobody answered in time, so it counts as no.
    Unanswered { question: QuestionId },
    /// Refused without asking.
    Refused { target: String, reason: Refusal },
    Looked {
        look: Look,
        target: String,
        outcome: Outcome,
    },
    /// Liurium changed a file for the agent, or did not.
    Wrote { target: String, written: Written },
    /// An answer that ended otherwise than `Turn::Done`.
    CutShort(Turn),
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
    /// Nothing written, or more than `MAX_MESSAGE`.
    Message,
    NotStarted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSaid {
    NotYourTurn,
    Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAnswered {
    /// Answered, gone, or never asked in this session.
    NotOpen,
    /// "Allow this file" for a question that is not a change, or for a file that runs or
    /// configures by itself.
    NotForFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlyDown;

struct State {
    level: Level,
    started: bool,
    stop_asked: bool,
    /// The agent waits for the user's next message.
    your_turn: bool,
    /// Messages on their way to the agent.
    outbox: VecDeque<String>,
    /// How it will end, or ended. The first reason counts.
    end: Option<End>,
    /// When nothing of the agent ran any more.
    gone: Option<SystemTime>,
    entries: VecDeque<Entry>,
    kept: usize,
    added: u64,
    questions: BTreeMap<QuestionId, Open>,
    asked: u64,
    /// Files the user allowed for this session, by their key. In memory only.
    allowed: BTreeSet<String>,
    revision: u64,
}

struct Open {
    tool: Tool,
    reply: Reply,
    since: Instant,
}

/// Replies taken out under the lock, with their answers. They are sent once the lock is
/// released: carrying an answer is the provider's code.
type Refused = Vec<(Reply, Answer)>;

fn no(reply: Reply) -> (Reply, Answer) {
    (reply, Answer::No)
}

impl State {
    fn new(level: Level) -> Self {
        Self {
            level,
            started: false,
            stop_asked: false,
            your_turn: false,
            outbox: VecDeque::new(),
            end: None,
            gone: None,
            entries: VecDeque::new(),
            kept: 0,
            added: 0,
            questions: BTreeMap::new(),
            asked: 0,
            allowed: BTreeSet::new(),
            revision: 0,
        }
    }

    fn ending(&self) -> bool {
        self.stop_asked || self.end.is_some()
    }

    fn phase(&self) -> Phase {
        match self.end {
            Some(end) if self.gone.is_some() => Phase::Ended(end),
            _ if self.ending() => Phase::Stopping,
            _ if !self.started => Phase::Starting,
            _ if !self.questions.is_empty() => Phase::Waiting,
            _ if self.your_turn => Phase::YourTurn,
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
            .partition(|(_, open)| keep(&open.tool));
        self.questions = kept;
        refused
            .into_iter()
            .map(|(question, open)| {
                self.add(Entry::Answered {
                    question,
                    answer: Answer::No,
                });
                no(open.reply)
            })
            .collect()
    }

    /// Questions older than `patience` count as no. `None` when there are none.
    fn expire(&mut self, patience: Duration) -> Option<Refused> {
        let now = Instant::now();
        let old: Vec<QuestionId> = self
            .questions
            .iter()
            .filter(|(_, open)| now.saturating_duration_since(open.since) >= patience)
            .map(|(question, _)| *question)
            .collect();
        if old.is_empty() {
            return None;
        }
        let mut refused = Vec::new();
        for question in old {
            if let Some(open) = self.questions.remove(&question) {
                self.add(Entry::Unanswered { question });
                refused.push(no(open.reply));
            }
        }
        Some(refused)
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
            AgentEvent::ToolCall { reply, .. } if self.ending() || !self.started => vec![no(reply)],
            _ if self.ending() => return None,
            AgentEvent::Started => {
                self.started = true;
                Vec::new()
            }
            AgentEvent::Failed(failure) => self.finish(End::Failed(failure)),
            _ if !self.started => return None,
            AgentEvent::Text(text) => {
                let (text, cut) = shorten(readable(&text));
                self.add(Entry::Text { text, cut });
                Vec::new()
            }
            AgentEvent::ToolCall { tool, reply } => self.call(tool, reply),
            AgentEvent::Looked {
                look,
                target,
                outcome,
            } => {
                self.add(Entry::Looked {
                    look,
                    target: shorten(readable(&target)).0,
                    outcome,
                });
                Vec::new()
            }
            AgentEvent::Wrote { target, written } => {
                self.add(Entry::Wrote {
                    target: shorten(readable(&target)).0,
                    written,
                });
                Vec::new()
            }
            AgentEvent::Turn(turn) => {
                if turn != Turn::Done {
                    self.add(Entry::CutShort(turn));
                }
                self.your_turn = true;
                // A question whose answer nobody waits for any more.
                self.refuse_open(|_| false)
            }
        })
    }

    fn call(&mut self, tool: Tool, reply: Reply) -> Refused {
        let (target, length) = match &tool {
            Tool::Read { target } => (target, target.len()),
            Tool::Change(change) => (&change.target, change.size()),
            Tool::Unknown { name } => (name, name.len()),
        };
        let target = shorten(readable(target)).0;
        let reason = match &tool {
            Tool::Unknown { .. } => Some(Refusal::UnknownTool),
            Tool::Change(_) if !self.level.may_edit() => Some(Refusal::Level),
            _ if length > MAX_TOOL => Some(Refusal::TooLarge),
            _ => None,
        };
        if let Some(reason) = reason {
            self.add(Entry::Refused { target, reason });
            return vec![no(reply)];
        }
        if let Tool::Change(change) = &tool
            && self.unasked(change)
        {
            return vec![(reply, Answer::Yes)];
        }
        if self.questions.len() >= MAX_QUESTIONS {
            let mut refused = self.finish(End::Failed(Failure::TooManyQuestions));
            refused.push(no(reply));
            return refused;
        }
        self.asked += 1;
        let question = QuestionId(self.asked);
        self.add(Entry::Asked { question, target });
        self.questions.insert(
            question,
            Open {
                tool,
                reply,
                since: Instant::now(),
            },
        );
        Vec::new()
    }

    /// A change that the level, or the user's yes for the file, allows without a question.
    /// Never one to a file that runs or configures by itself, or one that cannot be undone.
    fn unasked(&self, change: &super::provider::FileChange) -> bool {
        let allowed = self.level == Level::EditFreely || self.allowed.contains(&change.key);
        allowed && !change.sensitive && change.restorable
    }
}

fn size(entry: &Entry) -> usize {
    match entry {
        Entry::You { text } | Entry::Text { text, .. } => text.len(),
        Entry::Asked { target, .. }
        | Entry::Refused { target, .. }
        | Entry::Looked { target, .. }
        | Entry::Wrote { target, .. } => target.len(),
        Entry::Answered { .. } | Entry::Unanswered { .. } | Entry::CutShort(_) => 0,
    }
}

/// Without control characters, which a terminal would obey (T13).
fn readable(text: &str) -> String {
    text.chars()
        .filter(|one| !one.is_control() || matches!(one, '\n' | '\t'))
        .collect()
}

fn fits(message: &str) -> bool {
    !message.trim().is_empty() && message.len() <= MAX_MESSAGE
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

/// Rings when any session changed, so one wait is enough for all of them.
#[derive(Default)]
struct Bell {
    rung: Mutex<u64>,
    ringing: Condvar,
}

impl Bell {
    fn lock(&self) -> MutexGuard<'_, u64> {
        self.rung.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ring(&self) {
        *self.lock() += 1;
        self.ringing.notify_all();
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    bell: Arc<Bell>,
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
        self.bell.ring();
        for (reply, answer) in refused {
            reply.send(answer);
        }
    }

    fn wait_while(&self, at_most: Duration, waiting: impl Fn(&State) -> bool) {
        let state = self.lock();
        // What was waited for is read again by the caller, also after a poisoned lock.
        drop(
            self.changed
                .wait_timeout_while(state, at_most, |state| waiting(state)),
        );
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

/// What stays the same for a session's whole life.
pub struct About {
    /// The project's id.
    pub project: String,
    /// The first line of the first message, shortened.
    pub title: String,
    pub since: SystemTime,
    writer: Option<Arc<Writer>>,
}

impl About {
    fn new(request: &Request) -> Self {
        let first = request.prompt.lines().find(|line| !line.trim().is_empty());
        Self {
            project: request.project.clone(),
            title: readable(first.unwrap_or_default())
                .trim()
                .chars()
                .take(MAX_TITLE)
                .collect(),
            since: SystemTime::now(),
            writer: request.writer.clone(),
        }
    }
}

/// A handle to one session. Dropping it changes nothing.
#[derive(Clone)]
pub struct Session {
    id: SessionId,
    about: Arc<About>,
    shared: Arc<Shared>,
}

impl Session {
    pub fn id(&self) -> SessionId {
        self.id
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    pub fn phase(&self) -> Phase {
        self.shared.lock().phase()
    }

    pub fn level(&self) -> Level {
        self.shared.lock().level
    }

    pub fn ended_at(&self) -> Option<SystemTime> {
        self.shared.lock().gone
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
                .map(|(id, open)| Question {
                    id: *id,
                    tool: open.tool.clone(),
                })
                .collect(),
            revision: state.revision,
        }
    }

    /// The revision once it differs from `seen`, or `seen` after `at_most`.
    pub fn wait(&self, seen: u64, at_most: Duration) -> u64 {
        self.shared
            .wait_while(at_most, |state| state.revision == seen);
        self.shared.lock().revision
    }

    /// The user's answer. Counts once, and only for a question that is open now.
    pub fn answer(&self, question: QuestionId, answer: Answer) -> Result<(), NotAnswered> {
        let mut result = Err(NotAnswered::NotOpen);
        self.shared.change(|state| {
            let open = state.questions.get(&question)?;
            if answer == Answer::YesForFile {
                let Tool::Change(change) = &open.tool else {
                    result = Err(NotAnswered::NotForFile);
                    return None;
                };
                if change.sensitive {
                    result = Err(NotAnswered::NotForFile);
                    return None;
                }
                state.allowed.insert(change.key.clone());
            }
            let open = state.questions.remove(&question)?;
            state.add(Entry::Answered { question, answer });
            result = Ok(());
            Some(vec![(open.reply, answer)])
        });
        result
    }

    /// The user's next message, once the agent has answered the last one.
    pub fn say(&self, text: &str) -> Result<(), NotSaid> {
        if !fits(text) {
            return Err(NotSaid::Message);
        }
        let mut result = Err(NotSaid::NotYourTurn);
        self.shared.change(|state| {
            if state.phase() != Phase::YourTurn {
                return None;
            }
            state.your_turn = false;
            state.add(Entry::You {
                text: text.to_owned(),
            });
            state.outbox.push_back(text.to_owned());
            result = Ok(());
            Some(Vec::new())
        });
        result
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
            Some(state.refuse_open(|tool| level.may_edit() || !matches!(tool, Tool::Change(_))))
        });
        result
    }

    /// Stops the agent; returns at once. Nothing it sends counts from here on.
    /// What changes files for this session, when its level may.
    pub fn writer(&self) -> Option<&Arc<Writer>> {
        self.about.writer.as_ref()
    }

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
        self.ended_at().is_some()
    }
}

/// Looks after one agent until nothing of it runs any more.
fn look_after(shared: &Shared, mut agent: Box<dyn RunningAgent>, patience: Patience) {
    shared.wait_while(patience.start, |state| !state.started && !state.ending());
    shared.change(|state| {
        if state.started || state.ending() {
            return None;
        }
        Some(state.finish(End::Failed(Failure::NoStart)))
    });
    loop {
        shared.wait_while(LOOK_EVERY, |state| {
            !state.ending() && state.outbox.is_empty()
        });
        shared.change(|state| state.expire(patience.answer));
        let mut state = shared.lock();
        if state.ending() {
            break;
        }
        let next = state.outbox.pop_front();
        drop(state);
        if let Some(text) = next {
            agent.say(text);
        } else if agent.gone() {
            shared.wait_while(LOOK_EVERY, |state| !state.ending());
            shared.change(|state| Some(state.finish(End::Failed(Failure::Crashed))));
        }
    }
    if shared.lock().end.is_none() {
        agent.stop();
        shared.wait_while(patience.stop, |state| state.end.is_none());
    }
    agent.kill();
    drop(agent);
    shared.change(|state| {
        if state.stop_asked {
            state.end = Some(End::Stopped);
        }
        state.gone = Some(SystemTime::now());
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
    bell: Arc<Bell>,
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
        if !fits(&request.prompt) {
            return Err(StartRefused::Message);
        }
        let availability = provider.availability();
        if availability != Availability::Ready {
            return Err(StartRefused::Unavailable(availability));
        }
        // Takes its place first, so two starts at once cannot both get the last one.
        let session = self.take_place(request)?;
        session.shared.change(|state| {
            state.add(Entry::You {
                text: request.prompt.clone(),
            });
            Some(Vec::new())
        });
        let events = EventSink(Arc::new(Connection(session.shared.clone())));
        let Ok(agent) = provider.start(request, events) else {
            self.lock().1.retain(|held| held.session.id != session.id);
            self.bell.ring();
            return Err(StartRefused::NotStarted);
        };
        let (shared, patience) = (session.shared.clone(), self.patience);
        std::thread::spawn(move || look_after(&shared, agent, patience));
        Ok(session)
    }

    fn take_place(&self, request: &Request) -> Result<Session, StartRefused> {
        let level = request.level;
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
            about: Arc::new(About::new(request)),
            shared: Arc::new(Shared {
                state: Mutex::new(State::new(level)),
                changed: Condvar::new(),
                bell: self.bell.clone(),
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

    /// Sessions of which something may still run.
    pub fn running(&self) -> Vec<Session> {
        let mut all = self.all();
        all.retain(|session| !session.ended());
        all
    }

    /// Stops every session; `false` when one had not ended after `at_most`.
    pub fn stop_all(&self, at_most: Duration) -> bool {
        let running = self.running();
        for session in &running {
            session.stop();
        }
        let until = Instant::now() + at_most;
        for session in running {
            session
                .shared
                .wait_while(until.saturating_duration_since(Instant::now()), |state| {
                    state.gone.is_none()
                });
        }
        self.running().is_empty()
    }

    /// Grows with every change of any session.
    pub fn revision(&self) -> u64 {
        *self.bell.lock()
    }

    /// The revision once it differs from `seen`, or `seen` after `at_most`.
    pub fn wait(&self, seen: u64, at_most: Duration) -> u64 {
        let rung = self.bell.lock();
        let (rung, _) = self
            .bell
            .ringing
            .wait_timeout_while(rung, at_most, |rung| *rung == seen)
            .unwrap_or_else(PoisonError::into_inner);
        *rung
    }
}
