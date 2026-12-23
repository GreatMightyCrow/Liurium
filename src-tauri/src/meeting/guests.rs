//! Who is connected, which task each one has taken, and how much each one may change.
//! In memory only: all of it ends with the connection.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use super::protocol::Who;

pub const MAX_GUESTS: usize = 8;
const MAX_NAME_CHARS: usize = 60;
const MAX_ACTIVITY_CHARS: usize = 120;
/// Changes and posts of one connection within a minute.
pub const MAX_CHANGES: usize = 120;
const MINUTE: Duration = Duration::from_secs(60);

/// Names that could be taken for the user or for Liurium itself.
const RESERVED: [&str; 5] = ["you", "user", "the user", "another user", "liurium"];
const UNNAMED: &str = "Unnamed agent";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    pub id: u64,
    pub who: Who,
    pub since: SystemTime,
    /// The last tool it used.
    pub last: Option<(String, SystemTime)>,
    pub taken: Option<Taken>,
    /// What it says it is doing. Its own words, which Liurium cannot check.
    pub activity: Option<String>,
}

/// A task an agent has taken. The project is part of it, because a copied project
/// folder has the same tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub project: String,
    pub task: String,
}

struct Seat {
    guest: Guest,
    /// Its name among the agents of its project, such as "Codex 2".
    label: Option<String>,
    /// When it changed something within the last minute.
    changes: VecDeque<Instant>,
    /// The projects copied before its first change.
    copied: HashSet<String>,
    /// By project, the folder that keeps the old texts of notes it changed (M5-015).
    kept: HashMap<String, String>,
    /// Its own posts, so it is not told about them as news.
    posts: HashSet<i64>,
}

#[derive(Default)]
struct Room {
    seats: Vec<Seat>,
    last_id: u64,
    /// Anything the Agents page shows.
    revision: u64,
    /// Posts, and whatever a waiting agent has to look at again.
    news: u64,
    /// Tasks and columns changed by agents.
    tasks: u64,
}

impl Room {
    fn seat(&mut self, id: u64) -> Option<&mut Seat> {
        self.seats.iter_mut().find(|seat| seat.guest.id == id)
    }
}

#[derive(Clone, Default)]
pub struct Guests(Arc<(Mutex<Room>, Condvar)>);

/// A place in the room, given back when dropped.
pub struct Place {
    guests: Guests,
    pub guest: Guest,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.guests
            .change(|room| room.seats.retain(|seat| seat.guest.id != self.guest.id));
    }
}

/// One short line without control characters, whatever the program sent.
fn plain(text: &str, most: usize) -> String {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control() && !is_direction(*c))
        .take(most)
        .collect();
    text.trim().to_owned()
}

fn name(text: &str) -> String {
    let name = plain(text, MAX_NAME_CHARS);
    if name.is_empty() || RESERVED.contains(&name.to_lowercase().as_str()) {
        return UNNAMED.to_owned();
    }
    name
}

/// Characters that turn the reading direction or show nothing, and can make a name look
/// like another.
fn is_direction(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}'
    )
}

impl Guests {
    fn lock(&self) -> MutexGuard<'_, Room> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, change: impl FnOnce(&mut Room) -> T) -> T {
        let mut room = self.lock();
        let result = change(&mut room);
        room.revision += 1;
        drop(room);
        self.0.1.notify_all();
        result
    }

    /// `None` when the room is full.
    pub fn enter(&self, who: Who) -> Option<Place> {
        let mut room = self.lock();
        if room.seats.len() >= MAX_GUESTS {
            return None;
        }
        room.last_id += 1;
        room.revision += 1;
        let guest = Guest {
            id: room.last_id,
            who: Who {
                folder: who.folder,
                name: name(&who.name),
                version: plain(&who.version, MAX_NAME_CHARS),
            },
            since: SystemTime::now(),
            last: None,
            taken: None,
            activity: None,
        };
        room.seats.push(Seat {
            guest: guest.clone(),
            label: None,
            changes: VecDeque::new(),
            copied: HashSet::new(),
            kept: HashMap::new(),
            posts: HashSet::new(),
        });
        drop(room);
        self.0.1.notify_all();
        Some(Place {
            guests: self.clone(),
            guest,
        })
    }

    pub fn used(&self, id: u64, tool: &str) {
        self.change(|room| {
            if let Some(seat) = room.seat(id) {
                seat.guest.last = Some((tool.to_owned(), SystemTime::now()));
            }
        });
    }

    /// Everyone connected, first come first, and the number to wait with.
    pub fn all(&self) -> (Vec<Guest>, u64) {
        let room = self.lock();
        let guests = room.seats.iter().map(|seat| seat.guest.clone()).collect();
        (guests, room.revision)
    }

    /// Gives the agents of one project, named by their ids, names that differ: the
    /// second "Codex" is "Codex 2". An agent keeps its name until it leaves, so what it
    /// wrote stays its own.
    pub fn name_apart(&self, guests: &mut [Guest]) {
        let mut room = self.lock();
        let here: Vec<u64> = guests.iter().map(|guest| guest.id).collect();
        for guest in guests {
            let known = room.seat(guest.id).and_then(|seat| seat.label.clone());
            let label = known.unwrap_or_else(|| {
                let taken: HashSet<&str> = room
                    .seats
                    .iter()
                    .filter(|seat| here.contains(&seat.guest.id))
                    .filter_map(|seat| seat.label.as_deref())
                    .collect();
                let first = guest.who.name.clone();
                std::iter::once(first.clone())
                    .chain((2..).map(|number| format!("{first} {number}")))
                    .find(|label| !taken.contains(label.as_str()))
                    .unwrap_or(first)
            });
            if let Some(seat) = room.seat(guest.id) {
                seat.label = Some(label.clone());
            }
            guest.who.name = label;
        }
    }

    /// Takes a task for an agent, which gives back the one it had. `Err` is the id of
    /// the agent that has it.
    pub fn take(&self, id: u64, taken: Taken) -> Result<(), u64> {
        self.change(|room| {
            let holder = room
                .seats
                .iter()
                .find(|seat| seat.guest.id != id && seat.guest.taken.as_ref() == Some(&taken));
            if let Some(holder) = holder {
                return Err(holder.guest.id);
            }
            if let Some(seat) = room.seat(id) {
                seat.guest.taken = Some(taken);
            }
            Ok(())
        })
    }

    /// Gives back the task an agent has, and says which.
    pub fn give_back(&self, id: u64) -> Option<Taken> {
        self.change(|room| room.seat(id).and_then(|seat| seat.guest.taken.take()))
    }

    /// Sets an agent's line on what it is doing; an empty one clears it.
    pub fn say(&self, id: u64, activity: &str) {
        let activity = Some(plain(activity, MAX_ACTIVITY_CHARS)).filter(|text| !text.is_empty());
        self.change(|room| {
            if let Some(seat) = room.seat(id) {
                seat.guest.activity = activity;
            }
        });
    }

    /// Counts a change or a post of an agent; `false` when it had too many within the
    /// minute before `now`.
    pub fn may_change(&self, id: u64, now: Instant) -> bool {
        let mut room = self.lock();
        let Some(seat) = room.seat(id) else {
            return false;
        };
        while seat
            .changes
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= MINUTE)
        {
            seat.changes.pop_front();
        }
        let room_left = seat.changes.len() < MAX_CHANGES;
        if room_left {
            seat.changes.push_back(now);
        }
        room_left
    }

    /// Whether the project was already copied for this connection.
    pub fn copied(&self, id: u64, project: &str) -> bool {
        self.lock()
            .seat(id)
            .is_some_and(|seat| seat.copied.contains(project))
    }

    pub fn set_copied(&self, id: u64, project: &str) {
        if let Some(seat) = self.lock().seat(id) {
            seat.copied.insert(project.to_owned());
        }
    }

    /// Where this agent's old texts of notes go, and the folders of all agents here, whose
    /// texts must stay.
    pub fn kept(&self, id: u64, project: &str) -> (Option<String>, Vec<String>) {
        let mut room = self.lock();
        let all = room
            .seats
            .iter()
            .filter_map(|seat| seat.kept.get(project).cloned())
            .collect();
        let own = room
            .seat(id)
            .and_then(|seat| seat.kept.get(project).cloned());
        (own, all)
    }

    /// The folders of kept texts of everybody here, in one project.
    pub fn kept_folders(&self, project: &str) -> Vec<String> {
        self.lock()
            .seats
            .iter()
            .filter_map(|seat| seat.kept.get(project).cloned())
            .collect()
    }

    pub fn set_kept(&self, id: u64, project: &str, folder: &str) {
        if let Some(seat) = self.lock().seat(id) {
            seat.kept.insert(project.to_owned(), folder.to_owned());
        }
    }

    /// There is a new post, by this agent or by the user (`None`).
    pub fn posted(&self, by: Option<u64>, post: i64) {
        self.change(|room| {
            if let Some(seat) = by.and_then(|id| room.seat(id)) {
                seat.posts.insert(post);
            }
            room.news += 1;
        });
    }

    /// Which of the posts this agent wrote itself.
    pub fn own_posts(&self, id: u64) -> HashSet<i64> {
        self.lock()
            .seat(id)
            .map(|seat| seat.posts.clone())
            .unwrap_or_default()
    }

    /// An agent changed tasks or columns.
    pub fn tasks_changed(&self) {
        self.change(|room| room.tasks += 1);
    }

    /// The switch was used, so a waiting agent has to ask again whether it may wait.
    pub fn switched(&self) {
        self.change(|room| room.news += 1);
    }

    /// The revision once it differs from `seen`, or `seen` after `at_most`.
    pub fn wait(&self, seen: u64, at_most: Duration) -> u64 {
        self.wait_on(|room| room.revision, seen, at_most)
    }

    /// As `wait`, for the number that grows when agents change tasks.
    pub fn wait_for_tasks(&self, seen: u64, at_most: Duration) -> u64 {
        self.wait_on(|room| room.tasks, seen, at_most)
    }

    pub fn news(&self) -> u64 {
        self.lock().news
    }

    /// As `wait`, for the number that grows with posts.
    pub fn wait_for_news(&self, seen: u64, at_most: Duration) -> u64 {
        self.wait_on(|room| room.news, seen, at_most)
    }

    fn wait_on(&self, number: impl Fn(&Room) -> u64, seen: u64, at_most: Duration) -> u64 {
        let room = self.lock();
        match self
            .0
            .1
            .wait_timeout_while(room, at_most, |room| number(room) == seen)
        {
            Ok((room, _)) => number(&room),
            Err(poisoned) => number(&poisoned.into_inner().0),
        }
    }
}
