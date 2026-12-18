//! The notes' trash on the Notes page (M5-018): listing it, putting an item back, and
//! deleting for good. Only the user does these, through the page; agents can put notes
//! into the trash but get no tool for any of this. The page names an item only by its
//! id from the list; Rust finds it again and checks the place it goes back to by the
//! tree rules. A taken place is never replaced: the page gets a free name to propose.

use serde::Serialize;
use tauri::State;

use super::{CommandError, Workspace, projects::blocking};
use crate::domain::notes::organize::{entry_path, folder_name, is_note_name, join, note_name};
use crate::storage::fs::{FsError, ProjectRoot, RelPath, Trashed};

/// The list shows at most this many items, newest first.
pub const LISTED: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "TrashedNote.ts"))]
pub struct TrashedNote {
    /// What the page sends back to act on the item.
    pub id: String,
    pub name: String,
    /// The folder it was in, `""` for the top of the project; `null` when the trash does
    /// not tell.
    pub folder_path: Option<String>,
    pub folder: bool,
    /// A link or junction; only deleted, never put back.
    pub link: bool,
    /// When it was deleted, `2026-12-17T16:55:00Z`; `null` when the trash does not tell.
    pub deleted: Option<String>,
    pub restorable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "NotesTrash.ts"))]
pub struct NotesTrash {
    pub items: Vec<TrashedNote>,
    /// All items, also those past the list's limit.
    #[cfg_attr(test, ts(type = "number"))]
    pub total: usize,
    /// The project is write-protected: the trash can be seen, not changed.
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "RestoreOutcome.ts"))]
pub enum RestoreOutcome {
    /// Back in the project, at this path.
    Restored { path: String },
    /// Something has that name now; nothing changed. `proposal` is free.
    Taken { name: String, proposal: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "EmptiedTrash.ts"))]
pub struct EmptiedTrash {
    #[cfg_attr(test, ts(type = "number"))]
    pub removed: usize,
    /// Items that stayed: write-protected, or open in another program.
    #[cfg_attr(test, ts(type = "number"))]
    pub left: usize,
}

impl Workspace {
    pub fn notes_trash(&self) -> Result<NotesTrash, CommandError> {
        let (_, root, read_only) = self.open_project_root()?.ok_or(CommandError::NoProject)?;
        let list = root.trashed(LISTED)?;
        Ok(NotesTrash {
            items: list.items.iter().map(shown).collect(),
            total: list.total,
            read_only,
        })
    }

    /// Puts an item back at its old place, or under `name` in the same folder.
    pub fn restore_trashed_note(
        &self,
        id: &str,
        name: Option<&str>,
    ) -> Result<RestoreOutcome, CommandError> {
        let (project, root) = self.writable_project()?;
        let item = root.trashed_item(id)?;
        if item.link {
            return Err(CommandError::IsLink);
        }
        let place = back_to(&item).ok_or(CommandError::WrongKind)?;
        let to = match name {
            None => place,
            Some(name) => {
                let name = if item.folder || !is_note_name(place.file_name()) {
                    folder_name(name)?
                } else {
                    note_name(name)?
                };
                join(place.parent().as_ref(), &name)?
            }
        };
        // The tree rules: nothing hidden or skipped, so the item shows up again.
        entry_path(&to.to_string())?;
        match root.restore(id, &to) {
            Ok(()) => {
                self.walk_again(project, &root);
                Ok(RestoreOutcome::Restored {
                    path: to.to_string(),
                })
            }
            Err(FsError::AlreadyExists) => Ok(RestoreOutcome::Taken {
                name: to.file_name().to_owned(),
                proposal: proposal(&root, &to, item.folder)?,
            }),
            Err(error) => Err(error.into()),
        }
    }

    pub fn delete_trashed_note(&self, id: &str) -> Result<(), CommandError> {
        let (_, root) = self.writable_project()?;
        Ok(root.delete_trashed(id)?)
    }

    pub fn empty_notes_trash(&self) -> Result<EmptiedTrash, CommandError> {
        let (_, root) = self.writable_project()?;
        let emptied = root.empty_trash()?;
        Ok(EmptiedTrash {
            removed: emptied.removed,
            left: emptied.left,
        })
    }
}

/// Where an item goes back to: its old place, if that is a place in the tree.
fn back_to(item: &Trashed) -> Option<RelPath> {
    let place = item.place.clone()?;
    entry_path(&place.to_string()).ok()?;
    Some(place)
}

fn shown(item: &Trashed) -> TrashedNote {
    let place = back_to(item);
    TrashedNote {
        id: item.id.clone(),
        name: item.name().to_owned(),
        folder_path: item
            .place
            .as_ref()
            .map(|place| place.parent().map_or_else(String::new, |p| p.to_string())),
        folder: item.folder,
        link: item.link,
        deleted: item.deleted.clone(),
        restorable: !item.link && place.is_some(),
    }
}

fn proposal(root: &ProjectRoot, to: &RelPath, folder: bool) -> Result<String, CommandError> {
    Ok(root.free_name(to, folder)?.file_name().to_owned())
}

#[tauri::command]
pub async fn notes_trash(workspace: State<'_, Workspace>) -> Result<NotesTrash, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.notes_trash()).await
}

#[tauri::command]
pub async fn restore_trashed_note(
    id: String,
    name: Option<String>,
    workspace: State<'_, Workspace>,
) -> Result<RestoreOutcome, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.restore_trashed_note(&id, name.as_deref())).await
}

#[tauri::command]
pub async fn delete_trashed_note(
    id: String,
    workspace: State<'_, Workspace>,
) -> Result<(), CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.delete_trashed_note(&id)).await
}

#[tauri::command]
pub async fn empty_notes_trash(
    workspace: State<'_, Workspace>,
) -> Result<EmptiedTrash, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.empty_notes_trash()).await
}
