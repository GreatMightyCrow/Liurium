//! Waking agents that a post mentions (M5-020, ADR-0028). A Claude Code session outside
//! Liurium leaves a wake hook waiting after every answer; a mention of it in the chat
//! room lets that hook end, and Claude Code goes on in its own window. Only Liurium's own
//! fixed words reach the agent that way, never the post (Meeting Place Threat Model).

use std::{path::PathBuf, time::Instant};

use tauri::State;

use super::{CommandError, Workspace, meeting::Meeting, projects::blocking};
use crate::domain::projects;
use crate::meeting::{Guest, Guests, mention, protocol::Wake};

/// The real path of an agent's folder, as wake hooks are found by it.
pub(super) fn real_folder(guest: &Guest) -> Option<PathBuf> {
    std::fs::canonicalize(&guest.who.folder).ok()
}

/// Whether a wake hook waits for this agent.
pub(super) fn wakeable(guests: &Guests, guest: &Guest) -> bool {
    !guest.who.program.is_empty()
        && real_folder(guest).is_some_and(|folder| guests.sleeping(&guest.who.program, &folder))
}

impl Workspace {
    /// Switches waking on or off for the project the page shows, named as for
    /// `allow_agents`.
    pub fn allow_waking(&self, project: &str, allowed: bool) -> Result<(), CommandError> {
        let (id, _) = self.open_root()?.ok_or(CommandError::NoProject)?;
        if id != project {
            return Err(CommandError::OtherProject);
        }
        projects::allow_waking(&self.app()?, &id, allowed)?;
        Ok(())
    }

    /// Wakes the agents of the open project that a new post mentions, if the project
    /// lets agents in and mentions wake them; `by` is the agent that wrote it, `None` the
    /// user. Mentions by agents wake only `MAX_WAKES` times within `WAKE_SPAN`. Says how
    /// many hooks were woken.
    pub(super) fn wake_mentioned(
        &self,
        guests: &Guests,
        project: &str,
        text: &str,
        by: Option<u64>,
    ) -> Result<usize, CommandError> {
        let Some((id, root)) = self.open_root()? else {
            return Ok(0);
        };
        if id != project {
            return Ok(0);
        }
        let app = self.app()?;
        if !projects::agents_allowed(&app, &id)? || !projects::waking_allowed(&app, &id)? {
            return Ok(0);
        }
        drop(app);
        let (here, _) = self.guests_in(&root, guests);
        let others: Vec<&str> = here
            .iter()
            .filter(|guest| Some(guest.id) != by)
            .map(|guest| guest.who.name.as_str())
            .collect();
        let named = mention::mentioned(text, &others);
        let wake = if by.is_some() {
            Wake::ByAgent
        } else {
            Wake::ByUser
        };
        let mut woken = 0;
        // The writer is not among the names, so it never wakes itself.
        for guest in here
            .iter()
            .filter(|guest| named.contains(&guest.who.name.as_str()))
        {
            let program = guest.who.program.as_str();
            let Some(folder) = real_folder(guest).filter(|_| !program.is_empty()) else {
                continue;
            };
            if !guests.sleeping(program, &folder) {
                continue;
            }
            if by.is_some() && !guests.may_wake(&id, Instant::now()) {
                break;
            }
            woken += guests.wake(program, &folder, wake);
        }
        Ok(woken)
    }
}

#[tauri::command]
pub async fn allow_waking(
    project: String,
    allowed: bool,
    workspace: State<'_, Workspace>,
    meeting: State<'_, Meeting>,
) -> Result<(), CommandError> {
    let (workspace, guests) = (workspace.inner().clone(), meeting.guests.clone());
    blocking(move || {
        workspace.allow_waking(&project, allowed)?;
        // The page shows the switch.
        guests.switched();
        Ok(())
    })
    .await
}
