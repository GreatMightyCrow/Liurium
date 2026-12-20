//! The interface between Liurium and a coding agent's program. A provider starts the
//! program, turns its output into events, and carries answers back. It decides nothing.

use std::path::PathBuf;

use serde::Serialize;

use super::session::{EventSink, Failure};

/// The agents Liurium knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "AgentProvider.ts"))]
pub enum AgentProvider {
    ClaudeCode,
}

/// Whether a provider's agent could start now, and if not, what is missing. Nothing
/// its program printed: that can hold account details (ADR-0024).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "AgentAvailability.ts"))]
pub enum Availability {
    Ready,
    NotInstalled,
    /// Older than the oldest version Liurium was tested with.
    TooOld,
    NotSignedIn,
    /// The check itself failed, so nothing is known.
    CheckFailed,
}

/// What a session may do, from least to most (ADR-0025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    ReadOnly,
    EditWithApproval,
    EditFreely,
}

impl Level {
    pub fn may_edit(self) -> bool {
        self > Self::ReadOnly
    }
}

/// What the user starts. No `Debug`, so the prompt cannot end up in a log.
pub struct Request {
    pub project: String,
    /// The project's folder, where the agent works.
    pub folder: PathBuf,
    pub level: Level,
    pub prompt: String,
}

/// A tool the agent wants to use, as its program described it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    /// Reads, lists, or searches.
    Read { target: String },
    /// Changes or creates a file. `change` is all of it, as the user has to see it.
    Change { target: String, change: String },
    /// Everything a provider does not recognize. Never allowed.
    Unknown { name: String },
}

/// What a session looked at through one of Liurium's own tools (ADR-0027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Read,
    List,
    Search,
}

/// How an answer ended. The agent waits for the user's next message then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Done,
    /// It took as many steps as one message may.
    Limit,
    /// The program reported an error and goes on.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

/// Carries the one answer to a tool call back to the agent. Dropped without an answer
/// it says no, so a lost question can never become a yes.
pub struct Reply(Option<Box<dyn FnOnce(Answer) + Send>>);

impl Reply {
    /// `carry` must not block and must not call back into the session.
    pub fn new(carry: impl FnOnce(Answer) + Send + 'static) -> Self {
        Self(Some(Box::new(carry)))
    }

    pub fn send(mut self, answer: Answer) {
        self.carry(answer);
    }

    fn carry(&mut self, answer: Answer) {
        if let Some(carry) = self.0.take() {
            carry(answer);
        }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.carry(Answer::No);
    }
}

/// How a look into the project ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Liurium keeps it from agents, or it is outside the project.
    Refused,
    /// Nothing is there, or it cannot be read as text.
    Failed,
}

/// What a running agent reports, in order.
pub enum AgentEvent {
    /// The program runs as asked for. Nothing before this counts.
    Started,
    Text(String),
    ToolCall {
        tool: Tool,
        reply: Reply,
    },
    /// Liurium itself read something for the agent, or refused to.
    Looked {
        look: Look,
        target: String,
        outcome: Outcome,
    },
    Turn(Turn),
    /// What the provider saw makes the session unsafe or useless.
    Failed(Failure),
    /// The program came to its own end: `true` when it reported success.
    Ended {
        success: bool,
    },
}

/// The program could not be started. No details: they may hold paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotStarted;

pub trait Provider: Send + Sync {
    fn availability(&self) -> Availability;

    /// Starts the program and returns at once. Events go to `events` from any thread;
    /// when every clone of it is gone without an `Ended`, the agent counts as crashed.
    /// The returned agent must therefore not hold one itself.
    fn start(
        &self,
        request: &Request,
        events: EventSink,
    ) -> Result<Box<dyn RunningAgent>, NotStarted>;
}

/// A started program. The session calls `stop` at most once and `kill` always, also
/// after the program ended by itself.
pub trait RunningAgent: Send {
    /// The user's next message, only after a `Turn`. Must not block.
    fn say(&mut self, text: String);

    /// Whether the program itself has ended. Something it started may still run and keep
    /// its output open, so the end of the output alone does not tell.
    fn gone(&mut self) -> bool;

    /// Asks the program to stop. Must not block.
    fn stop(&mut self);

    /// Ends the program and everything it started. When this returns, nothing of it
    /// runs any more.
    fn kill(&mut self);
}
