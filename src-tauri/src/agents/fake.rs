//! A made-up agent for tests: a script on a thread instead of a program. It can do
//! what a real one may do wrong, such as hang, crash, flood, or ignore a stop.

use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

use super::{
    provider::{
        AgentEvent, Answer, Availability, FileChange, Hunk, HunkLine, Level, LineKind, NotStarted,
        Provider, Reply, Request, RunningAgent, Tool, Turn,
    },
    session::EventSink,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
    #[default]
    Nothing,
    Stop,
    Kill,
}

#[derive(Clone, Default)]
struct Orders(Arc<(Mutex<Told>, Condvar)>);

impl Orders {
    fn give(&self, told: Told) {
        *self.0.0.lock().expect("orders") = told;
        self.0.1.notify_all();
    }

    fn wait_for(&self, least: Told) {
        let told = self.0.0.lock().expect("orders");
        let (told, _) = self
            .0
            .1
            .wait_timeout_while(told, Duration::from_secs(60), |told| *told < least)
            .expect("orders");
        assert!(*told >= least, "never told to stop");
    }
}

/// What a script works with.
pub struct Control {
    events: EventSink,
    said: Receiver<String>,
    orders: Orders,
}

impl Control {
    pub fn send(&self, event: AgentEvent) {
        self.events.send(event);
    }

    /// For a part of a real provider under test.
    pub fn sink(&self) -> EventSink {
        self.events.clone()
    }

    pub fn started(&self) {
        self.send(AgentEvent::Started);
    }

    pub fn text(&self, text: &str) {
        self.send(AgentEvent::Text(text.to_owned()));
    }

    pub fn turn(&self, turn: Turn) {
        self.send(AgentEvent::Turn(turn));
    }

    /// The user's next message.
    pub fn heard(&self) -> String {
        self.said
            .recv_timeout(Duration::from_secs(60))
            .expect("a message")
    }

    pub fn ended(&self, success: bool) {
        self.send(AgentEvent::Ended { success });
    }

    /// Sends a tool call; the answer arrives later.
    pub fn call(&self, tool: Tool) -> Receiver<Answer> {
        let (carry, answer) = mpsc::channel();
        self.send(AgentEvent::ToolCall {
            tool,
            reply: Reply::new(move |answer| {
                carry.send(answer).ok();
            }),
        });
        answer
    }

    pub fn until_stopped(&self) {
        self.orders.wait_for(Told::Stop);
    }

    /// Ignores a stop, as a hanging program does.
    pub fn until_killed(&self) {
        self.orders.wait_for(Told::Kill);
    }
}

type Script = Arc<dyn Fn(Control) + Send + Sync>;

pub struct Fake {
    availability: Availability,
    script: Option<Script>,
    pub stops: Arc<AtomicUsize>,
    pub kills: Arc<AtomicUsize>,
}

impl Fake {
    pub fn new(script: impl Fn(Control) + Send + Sync + 'static) -> Self {
        Self {
            availability: Availability::Ready,
            script: Some(Arc::new(script)),
            stops: Arc::default(),
            kills: Arc::default(),
        }
    }

    /// Runs until it is told to stop.
    pub fn idle() -> Self {
        Self::new(|agent| {
            agent.started();
            agent.until_stopped();
        })
    }

    pub fn missing(availability: Availability) -> Self {
        Self {
            availability,
            ..Self::idle()
        }
    }

    /// Looks ready, but its program cannot be started.
    pub fn unstartable() -> Self {
        Self {
            script: None,
            ..Self::idle()
        }
    }
}

struct Running {
    orders: Orders,
    say: Sender<String>,
    stops: Arc<AtomicUsize>,
    kills: Arc<AtomicUsize>,
}

impl RunningAgent for Running {
    fn say(&mut self, text: String) {
        // The script may have ended.
        self.say.send(text).ok();
    }

    fn gone(&mut self) -> bool {
        false
    }

    fn stop(&mut self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.orders.give(Told::Stop);
    }

    fn kill(&mut self) {
        self.kills.fetch_add(1, Ordering::SeqCst);
        self.orders.give(Told::Kill);
    }
}

impl Provider for Fake {
    fn availability(&self) -> Availability {
        self.availability
    }

    fn start(&self, _: &Request, events: EventSink) -> Result<Box<dyn RunningAgent>, NotStarted> {
        let script = self.script.clone().ok_or(NotStarted)?;
        let orders = Orders::default();
        let (say, said) = mpsc::channel();
        let control = Control {
            events,
            said,
            orders: orders.clone(),
        };
        std::thread::spawn(move || script(control));
        Ok(Box::new(Running {
            orders,
            say,
            stops: self.stops.clone(),
            kills: self.kills.clone(),
        }))
    }
}

pub fn request(level: Level) -> Request {
    Request {
        project: "made-up".to_owned(),
        folder: PathBuf::from(r"C:\made-up"),
        level,
        prompt: "Say hello.".to_owned(),
        writer: None,
    }
}

pub fn read(target: &str) -> Tool {
    Tool::Read {
        target: target.to_owned(),
    }
}

pub fn change(target: &str) -> Tool {
    Tool::Change(file_change(target, "hello"))
}

/// A new line in an ordinary file whose old text is kept.
pub fn file_change(target: &str, line: &str) -> FileChange {
    FileChange {
        target: target.to_owned(),
        key: target.to_lowercase(),
        created: false,
        hunks: vec![Hunk {
            old_start: 1,
            new_start: 1,
            lines: vec![HunkLine {
                kind: LineKind::Added,
                text: line.to_owned(),
            }],
        }],
        sensitive: false,
        restorable: true,
    }
}
