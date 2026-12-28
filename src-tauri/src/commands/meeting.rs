//! The meeting place for outside agents (M5-012, ADR-0026): the switch and the list of
//! agents for the page, and the tools that read. Every call is checked anew: the agent's
//! folder has to lie in the open project, and the project's switch has to be on. What
//! agents may change is in `meeting_work` and, for notes, in `meeting_notes`.

use std::{
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tauri::State;

use super::{
    CommandError, Workspace,
    links::{LinkTarget, NoteLink},
    meeting_wake::wakeable,
    notes::NotesView,
    projects::blocking,
};
use crate::domain::{
    notes::{
        session::MAX_NOTE_BYTES,
        text::{decode, note_path},
    },
    projects::{
        self,
        posts::TaskName,
        tasks::{Priority, Task},
    },
};
use crate::meeting::{Guest, Guests, Host, tools::PAGE_CHARS};
use crate::storage::fs::{ProjectRoot, Stamp};

/// A waiting page asks again after this long, so a reloaded page leaves nothing behind.
const WAIT_AT_MOST: Duration = Duration::from_secs(30);

const NO_PROJECT: &str = "No project is open in Liurium. Ask the user to open this one.";
/// Does not name the open project: it is none of this agent's business.
const OTHER_FOLDER: &str = "Liurium has another project open than the one in your folder. \
Ask the user to open yours.";
const SWITCHED_OFF: &str = "Agents are switched off for this project. The user can switch \
them on in Liurium, on the Agents page.";

/// What the page shows about the meeting place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "MeetingView.ts"))]
pub enum MeetingView {
    NoProject,
    Ready {
        /// The open project's id, to name when switching.
        project: String,
        name: String,
        allowed: bool,
        /// Whether a mention in the chat room wakes an agent (M5-020).
        waking: bool,
        /// Until when mentions by agents wake nobody, after too many; epoch ms.
        #[cfg_attr(test, ts(type = "number | null"))]
        wake_paused_until_ms: Option<i64>,
        /// The program an agent's program has to start, as Windows shows it; `null`
        /// when the pipe could not be opened, so that no agent can connect.
        helper: Option<String>,
        /// Connected agents that work in this project's folder; empty while the switch
        /// is off.
        agents: Vec<MeetingAgent>,
        /// To wait with for the next change.
        #[cfg_attr(test, ts(type = "number"))]
        revision: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "MeetingAgent.ts"))]
pub struct MeetingAgent {
    #[cfg_attr(test, ts(type = "number"))]
    pub id: u64,
    /// What its program calls itself. Untrusted text.
    pub name: String,
    pub version: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub since_ms: i64,
    /// The last tool it used, and when.
    pub last_tool: Option<String>,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub last_ms: Option<i64>,
    /// The task it has taken, while that is on the board.
    pub task: Option<TaskName>,
    /// What it says it is doing. Its own words, untrusted and unchecked.
    pub activity: Option<String>,
    /// A wake hook waits for it, so a mention wakes it (M5-020).
    pub wakeable: bool,
}

pub(super) fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or(0)
}

/// The guests of the pipe, and the program file for the page. Set once at the start.
#[derive(Clone, Default)]
pub struct Meeting {
    pub guests: Guests,
    pub helper: Option<String>,
}

impl Workspace {
    pub(super) fn guests_in(&self, root: &ProjectRoot, guests: &Guests) -> (Vec<Guest>, u64) {
        let (mut all, revision) = guests.all();
        all.retain(|guest| works_in(root, &guest.who.folder));
        guests.name_apart(&mut all);
        (all, revision)
    }

    /// The task an agent has taken in the open project, while it is on the board.
    fn taken(&self, project: &str, guest: &Guest) -> Result<Option<TaskName>, CommandError> {
        let Some(taken) = guest.taken.as_ref().filter(|one| one.project == project) else {
            return Ok(None);
        };
        let title = self.with_open_project(|open| Ok(open.task_title(&taken.task)?))?;
        Ok(title.map(|title| TaskName {
            id: taken.task.clone(),
            title,
        }))
    }

    pub fn meeting_view(&self, meeting: &Meeting) -> Result<MeetingView, CommandError> {
        let Some((id, root)) = self.open_root()? else {
            return Ok(MeetingView::NoProject);
        };
        let allowed = projects::agents_allowed(&self.app()?, &id)?;
        let waking = projects::waking_allowed(&self.app()?, &id)?;
        let paused = meeting.guests.wake_pause(&id, Instant::now());
        let name = self.with_open_project(|project| Ok(project.name.clone()))?;
        let (guests, revision) = self.guests_in(&root, &meeting.guests);
        let mut agents = Vec::new();
        for guest in guests.into_iter().filter(|_| allowed) {
            agents.push(MeetingAgent {
                wakeable: wakeable(&meeting.guests, &guest),
                id: guest.id,
                task: self.taken(&id, &guest)?,
                name: guest.who.name,
                version: guest.who.version,
                since_ms: millis(guest.since),
                last_ms: guest.last.as_ref().map(|(_, at)| millis(*at)),
                last_tool: guest.last.map(|(tool, _)| tool),
                activity: guest.activity,
            });
        }
        Ok(MeetingView::Ready {
            project: id,
            name,
            allowed,
            waking,
            wake_paused_until_ms: paused.map(|left| millis(SystemTime::now() + left)),
            helper: meeting.helper.clone(),
            agents,
            revision,
        })
    }

    /// Switches agents on or off for the project the page shows. Naming it keeps a
    /// click from reaching another project that was opened meanwhile.
    pub fn allow_agents(&self, project: &str, allowed: bool) -> Result<(), CommandError> {
        let (id, _) = self.open_root()?.ok_or(CommandError::NoProject)?;
        if id != project {
            return Err(CommandError::OtherProject);
        }
        projects::allow_agents(&self.app()?, &id, allowed)?;
        Ok(())
    }

    /// The open project, if this agent may work with it now.
    pub(super) fn admit(&self, folder: &Path) -> Result<(String, ProjectRoot), String> {
        let open = self.open_root().map_err(|error| sentence(&error))?;
        let (id, root) = open.ok_or(NO_PROJECT)?;
        // First, so an agent from elsewhere does not even learn about the switch.
        if !works_in(&root, folder) {
            return Err(OTHER_FOLDER.to_owned());
        }
        let allowed = self
            .app()
            .and_then(|app| Ok(projects::agents_allowed(&app, &id)?))
            .map_err(|error| sentence(&error))?;
        if !allowed {
            return Err(SWITCHED_OFF.to_owned());
        }
        Ok((id, root))
    }
}

/// Whether the folder is the project's, or one inside it that Liurium does not protect.
/// By the real path, so a link into the project counts as where it leads.
fn works_in(root: &ProjectRoot, folder: &Path) -> bool {
    root.contains(folder).unwrap_or(false) && !root.protects(folder).unwrap_or(true)
}

/// Why something failed, for the agent. No paths and no details.
pub(super) fn sentence(error: &CommandError) -> String {
    match error {
        CommandError::NotFound => "There is nothing with this id or path.",
        CommandError::InvalidPath
        | CommandError::SkippedName
        | CommandError::OutsideProject
        | CommandError::Protected
        | CommandError::BrokenLink
        | CommandError::WrongKind => "This is not a note of the project.",
        CommandError::NotUtf8 => "The note is not UTF-8 text.",
        CommandError::TooLarge { .. } => "The note is too large for Liurium.",
        CommandError::Locked => "Another program holds the data. Try again.",
        CommandError::OtherProject => OTHER_FOLDER,
        CommandError::ReadOnly => "The project is write-protected. Nothing was changed.",
        CommandError::DiskFull => "The disk is full. Nothing was changed.",
        CommandError::Changed => {
            "The task was changed meanwhile, so nothing was overwritten. Read it again and \
             use its new version."
        }
        CommandError::InvalidTask => {
            "A title needs 1 to 500 characters in one line, a date looks like 2027-03-31."
        }
        CommandError::InvalidTag => {
            "A tag may hold letters, digits, - _ and /, and not only digits."
        }
        CommandError::InvalidName => "A column's name needs 1 to 200 characters in one line.",
        CommandError::TaskLimit => "There are too many tasks, columns, tags, or linked notes.",
        CommandError::ColumnInUse => {
            "The column still holds tasks, or is the last one. Nothing was deleted."
        }
        CommandError::InvalidPost => "A post needs some text, at most 64 KiB.",
        CommandError::TooManyPosts => {
            "The project's conversation is full. Tell the user; nothing was written."
        }
        _ => "Liurium could not do this.",
    }
    .to_owned()
}

/// Everything that can go wrong in a tool ends as a sentence for the agent.
pub(super) struct Refusal(pub(super) String);

impl From<CommandError> for Refusal {
    fn from(error: CommandError) -> Self {
        Self(sentence(&error))
    }
}

impl From<serde_json::Error> for Refusal {
    fn from(error: serde_json::Error) -> Self {
        // Names the argument, never a value from the project.
        Self(format!("The arguments do not fit: {error}"))
    }
}

pub(super) fn arguments<T: DeserializeOwned>(value: Value) -> Result<T, Refusal> {
    Ok(serde_json::from_value(value)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListTasks {
    #[serde(default)]
    trash: bool,
    #[serde(default)]
    from: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadTask {
    id: String,
    #[serde(default)]
    from: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListNotes {
    folder: Option<String>,
    #[serde(default)]
    from: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadNote {
    path: String,
    #[serde(default)]
    from: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchNotes {
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteLinks {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListTags {
    tag: Option<String>,
    #[serde(default)]
    from: usize,
}

/// As many items as fit into one answer, at least one, and where to go on.
fn page(items: Vec<Value>, from: usize) -> Value {
    let total = items.len();
    let mut size = 0;
    let shown: Vec<Value> = items
        .into_iter()
        .skip(from)
        .enumerate()
        .take_while(|(place, item)| {
            size += item.to_string().chars().count();
            *place == 0 || size <= PAGE_CHARS
        })
        .map(|(_, item)| item)
        .collect();
    let end = from.saturating_add(shown.len());
    json!({ "items": shown, "total": total, "next": (end < total).then_some(end) })
}

/// The part of a text from character `from` on, and where to go on.
fn part(text: &str, from: usize) -> (String, Option<usize>) {
    let shown: String = text.chars().skip(from).take(PAGE_CHARS).collect();
    let end = from.saturating_add(PAGE_CHARS);
    let more = text.chars().nth(end).is_some();
    (shown, more.then_some(end))
}

fn task_json(task: &Task, column: Option<&str>, here: &[Guest]) -> Value {
    let holder = here.iter().find(|one| {
        one.taken
            .as_ref()
            .is_some_and(|taken| taken.task == task.id)
    });
    json!({
        "id": task.id,
        "version": task.updated_ms,
        "takenBy": holder.map(|one| &one.who.name),
        "title": task.title,
        "column": column,
        "priority": match task.priority {
            Priority::None => None,
            Priority::Low => Some("low"),
            Priority::Medium => Some("medium"),
            Priority::High => Some("high"),
        },
        "due": task.due,
        "tags": task.tags,
        "notes": task.notes,
        "hasDescription": task.has_description,
    })
}

fn link_json(link: &NoteLink) -> Option<Value> {
    match &link.target {
        LinkTarget::Note { path, .. } => Some(json!({ "note": path })),
        LinkTarget::Missing { path } => Some(json!({ "missingNote": path })),
        LinkTarget::Ambiguous { candidates } => Some(json!({
            "oneOf": candidates.iter().map(|one| &one.path).collect::<Vec<_>>(),
        })),
        LinkTarget::External { address, .. } => Some(json!({ "address": address })),
        LinkTarget::Other => None,
    }
}

impl Workspace {
    fn note_paths(&self) -> Result<Vec<String>, CommandError> {
        match self.notes()? {
            NotesView::NoProject => Err(CommandError::NoProject),
            NotesView::Ready { notes, .. } => Ok(notes.into_iter().map(|note| note.path).collect()),
        }
    }

    /// The note as it is on the disk, without the marks Windows editors put first.
    fn note_text(root: &ProjectRoot, path: &str) -> Result<(String, Stamp), CommandError> {
        let (bytes, stamp) = root.read_unprotected(&note_path(path)?, MAX_NOTE_BYTES)?;
        let note = decode(&bytes).map_err(|_| CommandError::NotUtf8)?;
        Ok((note.text, stamp))
    }

    fn use_tool(
        &self,
        (project, root): (&str, &ProjectRoot),
        here: &[Guest],
        guest: &Guest,
        tool: &str,
        given: Value,
    ) -> Result<Value, Refusal> {
        Ok(match tool {
            "project_info" => {
                let Nothing {} = arguments(given)?;
                let name = self.with_open_project(|project| Ok(project.name.clone()))?;
                let mut agents: Vec<Value> = Vec::new();
                for one in here {
                    agents.push(json!({
                        "name": one.who.name,
                        "you": one.id == guest.id,
                        "task": self.taken(project, one)?,
                        "saysItIsDoing": one.activity,
                    }));
                }
                json!({ "project": name, "agents": agents })
            }
            "list_tasks" => {
                let ListTasks { trash, from } = arguments(given)?;
                let board = self.task_board()?;
                let columns: Vec<Value> = board
                    .columns
                    .iter()
                    .map(|one| json!({ "id": one.id, "name": one.name }))
                    .collect();
                let tasks = if trash {
                    self.trashed_tasks()?
                        .iter()
                        .map(|task| task_json(task, None, here))
                        .collect()
                } else {
                    board
                        .columns
                        .iter()
                        .flat_map(|column| {
                            column
                                .tasks
                                .iter()
                                .map(|task| task_json(task, Some(&column.name), here))
                        })
                        .collect()
                };
                json!({ "columns": columns, "tasks": page(tasks, from) })
            }
            "read_task" => {
                let ReadTask { id, from } = arguments(given)?;
                let detail = self.task_detail(&id)?;
                let board = self.task_board()?;
                let column = board.columns.iter().find(|one| one.id == detail.column);
                let (description, next) = part(&detail.description, from);
                json!({
                    "task": task_json(&detail.task, column.map(|one| one.name.as_str()), here),
                    "inTrash": detail.task.trashed_ms.is_some(),
                    "description": description,
                    "next": next,
                })
            }
            "list_notes" => {
                let ListNotes { folder, from } = arguments(given)?;
                let below = folder
                    .map(|folder| folder.replace('\\', "/"))
                    .map(|folder| format!("{}/", folder.trim_matches('/').to_lowercase()))
                    .filter(|folder| folder != "/");
                let notes = self
                    .note_paths()?
                    .into_iter()
                    .filter(|path| {
                        below
                            .as_deref()
                            .is_none_or(|below| path.to_lowercase().starts_with(below))
                    })
                    .map(Value::String)
                    .collect();
                page(notes, from)
            }
            "read_note" => {
                let ReadNote { path, from } = arguments(given)?;
                let (text, stamp) = Self::note_text(root, &path)?;
                let (text, next) = part(&text, from);
                json!({ "path": path, "version": stamp.version(), "text": text, "next": next })
            }
            "search_notes" => {
                let SearchNotes { query } = arguments(given)?;
                // Only the notes: the other half of a search names the user's projects.
                let found = self.search(&query)?.notes;
                let notes: Vec<Value> = found
                    .into_iter()
                    .map(|hit| json!({ "path": hit.path, "line": hit.excerpt.map(|one| one.line) }))
                    .collect();
                json!({ "notes": notes })
            }
            "note_links" => {
                let NoteLinks { path } = arguments(given)?;
                let (text, _) = Self::note_text(root, &path)?;
                let mut to: Vec<Value> = Vec::new();
                for link in self
                    .note_links(&path, &text)?
                    .links
                    .iter()
                    .filter_map(link_json)
                {
                    if !to.contains(&link) {
                        to.push(link);
                    }
                }
                let by: Vec<Value> = self
                    .backlinks(&path)?
                    .into_iter()
                    .map(|source| {
                        let lines: Vec<String> =
                            source.links.into_iter().map(|link| link.line).collect();
                        json!({ "note": source.path, "lines": lines })
                    })
                    .collect();
                json!({ "linksTo": page(to, 0), "linkedBy": page(by, 0) })
            }
            "list_tags" => {
                let ListTags { tag, from } = arguments(given)?;
                let tags = self.project_tags()?;
                let items = match tag {
                    None => tags
                        .into_iter()
                        .map(|one| json!({ "tag": one.tag, "notes": one.notes.len() }))
                        .collect(),
                    Some(tag) => {
                        let tag = tag.trim_start_matches('#').to_lowercase();
                        tags.into_iter()
                            .find(|one| one.tag.to_lowercase() == tag)
                            .ok_or(CommandError::NotFound)?
                            .notes
                            .into_iter()
                            .map(Value::String)
                            .collect()
                    }
                };
                page(items, from)
            }
            _ => return Err(Refusal("Liurium has no such tool.".to_owned())),
        })
    }
}

/// The `Workspace` as the pipe's server sees it.
pub struct Reception {
    pub workspace: Workspace,
    pub guests: Guests,
    /// How long `wait_for_news` waits at most.
    pub patience: Duration,
}

/// For `Reception::patience`. Codex ends a call after 60 seconds.
pub const PATIENCE: Duration = Duration::from_secs(50);

impl Host for Reception {
    fn call(&self, guest: &Guest, tool: &str, arguments: Value) -> Result<String, String> {
        let (id, root) = self.workspace.admit(&guest.who.folder)?;
        let (here, _) = self.workspace.guests_in(&root, &self.guests);
        // Under the name the others know. Gone already: nobody waits for the answer.
        let me = here
            .iter()
            .find(|one| one.id == guest.id)
            .ok_or("Liurium could not do this.")?;
        let wrote = match self.work(&id, &here, me, tool, arguments.clone()) {
            Ok(None) => self.write_notes(&id, &root, me, tool, arguments.clone()),
            other => other,
        };
        let answer = match wrote.map_err(|Refusal(why)| why)? {
            Some(answer) => answer,
            None => self
                .workspace
                .use_tool((&id, &root), &here, me, tool, arguments)
                .map_err(|Refusal(why)| why)?,
        };
        self.hand_over(&id, &guest.who.folder, answer.to_string())
    }
}

impl Reception {
    /// The user may have opened another project while a tool worked, and the answer may
    /// be from there. Then, and when the switch went off, nothing leaves.
    pub(super) fn hand_over(
        &self,
        project: &str,
        folder: &Path,
        answer: String,
    ) -> Result<String, String> {
        let (now, _) = self.workspace.admit(folder)?;
        if now != project {
            return Err(OTHER_FOLDER.to_owned());
        }
        Ok(answer)
    }
}

#[tauri::command]
pub async fn meeting_view(
    workspace: State<'_, Workspace>,
    meeting: State<'_, Meeting>,
) -> Result<MeetingView, CommandError> {
    let (workspace, meeting) = (workspace.inner().clone(), meeting.inner().clone());
    blocking(move || workspace.meeting_view(&meeting)).await
}

/// Waits until an agent came, left or used a tool, or 30 seconds passed.
#[tauri::command]
pub async fn wait_meeting(seen: u64, meeting: State<'_, Meeting>) -> Result<u64, CommandError> {
    let guests = meeting.guests.clone();
    blocking(move || Ok(guests.wait(seen, WAIT_AT_MOST))).await
}

#[tauri::command]
pub async fn allow_agents(
    project: String,
    allowed: bool,
    workspace: State<'_, Workspace>,
    meeting: State<'_, Meeting>,
) -> Result<(), CommandError> {
    let (workspace, guests) = (workspace.inner().clone(), meeting.guests.clone());
    blocking(move || {
        workspace.allow_agents(&project, allowed)?;
        guests.switched();
        Ok(())
    })
    .await
}
