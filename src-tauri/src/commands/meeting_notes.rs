//! What outside agents may do with notes (M5-015, Meeting Place Threat Model P6), and how
//! the user takes it back. Before a text is changed or trashed it is kept; without that
//! nothing happens. A change names the state it was made from, and a note with text that
//! is not saved yet is left alone. Nothing here deletes for good.

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::State;

use super::{
    CommandError, Workspace,
    meeting::{Reception, Refusal, arguments, sentence},
    projects::blocking,
};
use crate::domain::{
    notes::{
        session::MAX_NOTE_BYTES,
        text::{LineEnding, decode, encode, ending_of, note_path, with_line_breaks},
    },
    projects::{
        Project,
        posts::{Change, ChangeKind},
    },
};
use crate::meeting::Guest;
use crate::storage::fs::{Expect, FsError, KeptText, ProjectRoot, RelPath};

/// Of one call. A larger note is changed in parts.
const MAX_TEXT_BYTES: usize = 512 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateNote {
    path: String,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replacement {
    old: String,
    new: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeNote {
    path: String,
    version: String,
    text: Option<String>,
    replace: Option<Vec<Replacement>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveNote {
    path: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrashNote {
    path: String,
    version: String,
}

/// Why a note was left as it is, for the agent.
fn refusal(error: &CommandError) -> Refusal {
    let why = match error {
        CommandError::NotFound => "There is no note with this path.",
        CommandError::Changed => {
            "The note was changed meanwhile, so nothing was overwritten. Read it again and use \
             its new version."
        }
        CommandError::AlreadyExists => {
            "There is already something with this path. Nothing was changed."
        }
        CommandError::Unsaved => {
            "The user is writing in this note and it is not saved yet, so it was left alone. \
             Try again later, or tell them in a post."
        }
        CommandError::NotKept => {
            "Liurium could not keep the old text, so nothing was changed. Tell the user."
        }
        CommandError::ReadOnly => {
            "The note or the project is write-protected. Nothing was changed."
        }
        CommandError::IsLink => "This is a link to another place. Liurium does not move those.",
        other => return Refusal(sentence(other)),
    };
    Refusal(why.to_owned())
}

fn fits(text: &str) -> Result<(), Refusal> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(Refusal(
            "A call may hold at most 512 KiB of text. Change a larger note in parts, with \
             replace."
                .to_owned(),
        ));
    }
    if text.contains('\0') {
        return Err(Refusal("A note cannot hold the character 0.".to_owned()));
    }
    Ok(())
}

/// Every part once and one after the other. Line breaks count the same, whichever kind
/// the note has.
fn replaced(text: &str, parts: &[Replacement]) -> Result<String, Refusal> {
    let mut text = with_line_breaks(text, "\n");
    for (place, part) in parts.iter().enumerate() {
        let number = place + 1;
        let old = with_line_breaks(&part.old, "\n");
        let found = (!old.is_empty()).then(|| text.find(&old)).flatten();
        let Some(at) = found else {
            return Err(Refusal(format!(
                "The old text of replacement {number} is not in the note. Nothing was changed."
            )));
        };
        if text.rfind(&old) != Some(at) {
            return Err(Refusal(format!(
                "The old text of replacement {number} is in the note more than once. Give more \
                 of what stands around it. Nothing was changed."
            )));
        }
        text.replace_range(at..at + old.len(), &with_line_breaks(&part.new, "\n"));
    }
    Ok(text)
}

/// What a change leaves behind for the list.
fn line(what: ChangeKind, path: &RelPath, to: Option<&RelPath>, kept: Option<KeptText>) -> Change {
    Change {
        what,
        task: None,
        subject: path.to_string(),
        target: to.map(ToString::to_string),
        kept,
    }
}

fn named(text: &str) -> Result<RelPath, Refusal> {
    note_path(text).map_err(|error| refusal(&error.into()))
}

impl Reception {
    /// The tools that change notes; `None` for any other.
    pub(super) fn write_notes(
        &self,
        project: &str,
        root: &ProjectRoot,
        me: &Guest,
        tool: &str,
        given: Value,
    ) -> Result<Option<Value>, Refusal> {
        let answer = match tool {
            "create_note" => self.create_note(project, me, &arguments(given)?)?,
            "change_note" => self.change_note(project, me, &arguments(given)?)?,
            "move_note" => self.move_note(project, me, &arguments(given)?)?,
            "trash_note" => self.trash_note(project, me, &arguments(given)?)?,
            _ => return Ok(None),
        };
        // The tree, the search and the open note follow at once, for the next tool too.
        self.workspace.look_now(project, root);
        Ok(Some(answer))
    }

    /// One change to a note: counted, after a copy of `project.db` the first time, and
    /// while the page cannot send text for it.
    fn on_note<T>(
        &self,
        project: &str,
        me: &Guest,
        path: &RelPath,
        work: impl FnOnce(&Project) -> Result<T, CommandError>,
    ) -> Result<T, Refusal> {
        self.count(me)?;
        self.workspace
            .with_writable_project(project, |open| {
                self.workspace.editor().while_saved(project, path, || {
                    self.copy_first(open, me)?;
                    work(open)
                })
            })
            .map_err(|error| refusal(&error))
    }

    /// Keeps the old text, writes the line, and only then touches the file. Nothing of it
    /// stays when the file cannot be changed.
    fn with_kept<T>(
        &self,
        open: &Project,
        me: &Guest,
        (what, path, old): (ChangeKind, &RelPath, &[u8]),
        act: impl FnOnce() -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let (own, mut here) = self.guests.kept(me.id, &open.id);
        // Sessions' old texts stay too (M5-019).
        here.extend(self.workspace.kept_in_use(&open.id));
        let kept = open
            .root
            .keep_text(own.as_deref(), &here, old)
            .map_err(|_| CommandError::NotKept)?;
        self.guests.set_kept(me.id, &open.id, &kept.folder);
        let change = line(what, path, None, Some(kept.clone()));
        let mut acted = false;
        let done = open.by_agent_outside(&me.who.name, &change, || {
            let done = act()?;
            acted = true;
            Ok(done)
        });
        // If only the list could not be saved, the file has changed and the copy is needed.
        if !acted {
            open.root.forget_kept(&kept);
        }
        done
    }

    fn create_note(&self, project: &str, me: &Guest, new: &CreateNote) -> Result<Value, Refusal> {
        fits(&new.text)?;
        let path = named(&new.path)?;
        // Windows line breaks stay when the text has only those.
        let ending = match ending_of(&new.text) {
            LineEnding::Crlf => LineEnding::Crlf,
            LineEnding::Lf | LineEnding::Mixed => LineEnding::Lf,
        };
        let bytes = encode(&new.text, false, ending);
        let stamp = self.on_note(project, me, &path, |open| {
            let change = line(ChangeKind::NoteAdded, &path, None, None);
            open.by_agent_outside(&me.who.name, &change, || {
                if let Some(folder) = path.parent() {
                    open.root.create_dir(&folder)?;
                }
                Ok::<_, CommandError>(open.root.write(&path, &bytes, Expect::New)?)
            })
        })?;
        Ok(json!({ "path": path.to_string(), "version": stamp.version() }))
    }

    fn change_note(&self, project: &str, me: &Guest, new: &ChangeNote) -> Result<Value, Refusal> {
        let path = named(&new.path)?;
        match (&new.text, &new.replace) {
            (Some(text), None) => fits(text)?,
            (None, Some(parts)) if !parts.is_empty() => {
                for part in parts {
                    fits(&part.new)?;
                }
            }
            _ => return Err(Refusal("Give either text or replace.".to_owned())),
        }
        let stamp = self.on_note(project, me, &path, |open| {
            let (bytes, stamp) = open.root.read_unprotected(&path, MAX_NOTE_BYTES)?;
            if stamp.version() != new.version {
                return Err(CommandError::Changed);
            }
            let note = decode(&bytes).map_err(|_| CommandError::NotUtf8)?;
            if note.ending == LineEnding::Mixed {
                return Ok(Err(Refusal(
                    "The note mixes line endings. The user can make them one kind by opening it \
                     in Liurium. Nothing was changed."
                        .to_owned(),
                )));
            }
            let parts = new.replace.as_deref();
            let text = match parts.map(|parts| replaced(&note.text, parts)) {
                None => new.text.clone().unwrap_or_default(),
                Some(Ok(text)) => text,
                Some(Err(why)) => return Ok(Err(why)),
            };
            let now = encode(&text, note.bom, note.ending);
            let len = u64::try_from(now.len()).unwrap_or(u64::MAX);
            if len > MAX_NOTE_BYTES {
                let max = MAX_NOTE_BYTES;
                return Err(FsError::TooLarge { len, max }.into());
            }
            if now == bytes {
                return Ok(Ok(stamp));
            }
            self.with_kept(open, me, (ChangeKind::NoteChanged, &path, &bytes), || {
                Ok(open.root.write(&path, &now, Expect::Unchanged(stamp))?)
            })
            .map(Ok)
        })??;
        Ok(json!({ "path": path.to_string(), "version": stamp.version() }))
    }

    fn move_note(&self, project: &str, me: &Guest, new: &MoveNote) -> Result<Value, Refusal> {
        let (path, to) = (named(&new.path)?, named(&new.to)?);
        let stamp = self.on_note(project, me, &path, |open| {
            let stamp = open.root.stamp(&path)?;
            if path == to {
                return Ok(stamp);
            }
            let change = line(ChangeKind::NoteMoved, &path, Some(&to), None);
            open.by_agent_outside(&me.who.name, &change, || {
                if let Some(folder) = to.parent() {
                    open.root.create_dir(&folder)?;
                }
                // Tasks that link the note follow it, in the same transaction as the line.
                open.notes_moved(&path.to_string(), &to.to_string())?;
                open.root.rename(&path, &to)?;
                Ok::<_, CommandError>(stamp)
            })
        })?;
        self.guests.tasks_changed();
        Ok(json!({ "path": to.to_string(), "version": stamp.version() }))
    }

    fn trash_note(&self, project: &str, me: &Guest, gone: &TrashNote) -> Result<Value, Refusal> {
        let path = named(&gone.path)?;
        self.on_note(project, me, &path, |open| {
            let (bytes, stamp) = open.root.read_unprotected(&path, MAX_NOTE_BYTES)?;
            if stamp.version() != gone.version {
                return Err(CommandError::Changed);
            }
            self.with_kept(open, me, (ChangeKind::NoteTrashed, &path, &bytes), || {
                open.root.trash(&path)?;
                Ok(())
            })
        })?;
        Ok(json!({ "path": path.to_string(), "inTrash": true }))
    }
}

impl Workspace {
    /// Gives a note the text it had before an agent's change. What it says now goes to
    /// the project's trash. Only the page comes here. Returns the note's path.
    pub fn restore_note(&self, project: &str, change: i64) -> Result<String, CommandError> {
        let (path, root) = self.with_writable_project(project, |open| {
            let (path, kept) = open.kept_note(change)?.ok_or(CommandError::KeptGone)?;
            // The list can come from anywhere, so its path is checked as the page's is.
            let path = note_path(&path)?;
            let old = match open.root.kept_text(&kept, MAX_NOTE_BYTES) {
                Err(FsError::NotFound) => return Err(CommandError::KeptGone),
                other => other?,
            };
            self.editor().while_saved(project, &path, || {
                let expect = match open.root.read_unprotected(&path, MAX_NOTE_BYTES) {
                    Ok((now, _)) if now == old => return Ok(()),
                    Ok((now, stamp)) => {
                        open.root.trash_text(&path, &now)?;
                        Expect::Unchanged(stamp)
                    }
                    Err(FsError::NotFound) => {
                        if let Some(folder) = path.parent() {
                            open.root.create_dir(&folder)?;
                        }
                        Expect::New
                    }
                    Err(error) => return Err(error.into()),
                };
                open.root.write(&path, &old, expect)?;
                Ok(())
            })?;
            Ok((path, open.root.clone()))
        })?;
        self.look_now(project, &root);
        Ok(path.to_string())
    }
}

#[tauri::command]
pub async fn restore_note(
    project: String,
    change: i64,
    workspace: State<'_, Workspace>,
) -> Result<String, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.restore_note(&project, change)).await
}
