//! The graph of the open project (M5-001): read-only, from the cache and, when they
//! can be read, the tasks in `project.db`.

use tauri::State;

use super::{CommandError, Workspace, projects::blocking};
use crate::domain::notes::{
    backlinks::refresh_notes,
    graph::{NoteGraph, TaskLinks, note_graph as build_graph},
};
use crate::storage::db;

impl Workspace {
    /// Notes, missing notes, tags and linked tasks of the open project, after the
    /// notes saved in Liurium since the last walk had their links read again. Tasks
    /// that cannot be read leave the rest of the graph.
    pub fn note_graph(&self) -> Result<NoteGraph, CommandError> {
        // Waits for the walk, so the cache holds every note.
        let set = self.note_set()?;
        let (id, root, _) = self.open_project_root()?.ok_or(CommandError::NoProject)?;
        let mut cache = db::open_cache(self.app_dir()?, &id)?;
        refresh_notes(&mut cache.connection, &root, &self.editor().take_saved())?;
        let tasks: Option<Vec<TaskLinks>> = self.task_board().ok().map(|board| {
            board
                .columns
                .into_iter()
                .flat_map(|column| column.tasks)
                .filter(|task| !task.notes.is_empty())
                .map(|task| TaskLinks {
                    id: task.id,
                    title: task.title,
                    notes: task.notes,
                })
                .collect()
        });
        Ok(build_graph(&cache.connection, &set, tasks.as_deref())?)
    }
}

#[tauri::command]
pub async fn note_graph(workspace: State<'_, Workspace>) -> Result<NoteGraph, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.note_graph()).await
}
