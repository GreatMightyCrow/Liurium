//! Who is connected, for the page. In memory only.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

use super::protocol::Who;

pub const MAX_GUESTS: usize = 8;
const MAX_NAME_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    pub id: u64,
    pub who: Who,
    pub since: SystemTime,
    /// The last tool it used.
    pub last: Option<(String, SystemTime)>,
}

#[derive(Default)]
struct Room {
    guests: Vec<Guest>,
    last_id: u64,
    revision: u64,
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
            .change(|room| room.guests.retain(|guest| guest.id != self.guest.id));
    }
}

/// One short line without control characters, whatever the program sent.
fn plain(text: &str, otherwise: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control() && !is_direction(*c))
        .take(MAX_NAME_CHARS)
        .collect();
    match text.trim() {
        "" => otherwise.to_owned(),
        text => text.to_owned(),
    }
}

/// Characters that turn the reading direction and can make a name look like another.
fn is_direction(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

impl Guests {
    fn lock(&self) -> MutexGuard<'_, Room> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Room)) {
        let mut room = self.lock();
        change(&mut room);
        room.revision += 1;
        drop(room);
        self.0.1.notify_all();
    }

    /// `None` when the room is full.
    pub fn enter(&self, who: Who) -> Option<Place> {
        let mut room = self.lock();
        if room.guests.len() >= MAX_GUESTS {
            return None;
        }
        room.last_id += 1;
        room.revision += 1;
        let guest = Guest {
            id: room.last_id,
            who: Who {
                folder: who.folder,
                name: plain(&who.name, "Unnamed agent"),
                version: plain(&who.version, ""),
            },
            since: SystemTime::now(),
            last: None,
        };
        room.guests.push(guest.clone());
        drop(room);
        self.0.1.notify_all();
        Some(Place {
            guests: self.clone(),
            guest,
        })
    }

    pub fn used(&self, id: u64, tool: &str) {
        self.change(|room| {
            if let Some(guest) = room.guests.iter_mut().find(|guest| guest.id == id) {
                guest.last = Some((tool.to_owned(), SystemTime::now()));
            }
        });
    }

    /// Everyone connected, first come first, and the number to wait with.
    pub fn all(&self) -> (Vec<Guest>, u64) {
        let room = self.lock();
        (room.guests.clone(), room.revision)
    }

    /// The revision once it differs from `seen`, or `seen` after `at_most`.
    pub fn wait(&self, seen: u64, at_most: Duration) -> u64 {
        let room = self.lock();
        match self
            .0
            .1
            .wait_timeout_while(room, at_most, |room| room.revision == seen)
        {
            Ok((room, _)) => room.revision,
            Err(poisoned) => poisoned.into_inner().0.revision,
        }
    }
}
