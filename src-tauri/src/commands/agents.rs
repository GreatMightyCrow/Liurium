//! Which coding agent could start (M5-006), and what the user chose for sessions: the
//! program file and what a project keeps from them (M5-007). The page never names a
//! program: Rust shows the file dialog.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{State, WebviewWindow};

use super::{CommandError, Workspace, projects::blocking};
use crate::agents::{
    AgentProvider, Availability,
    claude::{find, process},
};
use crate::domain::agents as chosen;
use crate::storage::fs::{self, BLOCKED_ENDS, BLOCKED_NAMES, BLOCKED_STARTS, RelPath};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "AgentStatus.ts"))]
pub struct AgentStatus {
    pub provider: AgentProvider,
    pub availability: Availability,
}

/// The program file a session would start. Looking it up starts nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "AgentProgram.ts"))]
pub struct AgentProgram {
    /// As Windows shows it; `null` when the home folder is unknown.
    pub path: Option<String>,
    /// Picked by the user, instead of the usual place.
    pub chosen: bool,
}

/// What agents' sessions in a project do not get to see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "BlockedPaths.ts"))]
pub struct BlockedPaths {
    /// Always blocked; `*` stands for the rest of the name.
    pub always: Vec<String>,
    /// The project's own entries, below its folder.
    pub own: Vec<String>,
}

impl Workspace {
    fn program(&self) -> Result<(Option<PathBuf>, bool), CommandError> {
        Ok(match chosen::program(&self.app()?)? {
            Some(program) => (Some(program), true),
            None => (find::usual_place(), false),
        })
    }

    /// The program to start. One inside the open project is none: an agent or a cloned
    /// project could have put it there (T15).
    pub(super) fn startable_program(&self) -> Result<Option<PathBuf>, CommandError> {
        let Some(program) = self.program()?.0 else {
            return Ok(None);
        };
        Ok((!self.in_open_project(&program)?).then_some(program))
    }

    fn in_open_project(&self, program: &std::path::Path) -> Result<bool, CommandError> {
        let Some((_, root)) = self.open_root()? else {
            return Ok(false);
        };
        match fs::inside(root.path(), program) {
            Ok(inside) => Ok(inside),
            // Not there at all; the check for the program says so.
            Err(fs::FsError::NotFound) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Starts the program twice, for its version and the sign-in.
    pub fn agent_availability(&self) -> Result<Vec<AgentStatus>, CommandError> {
        let room = process::room(self.app_dir()?).map_err(|_| CommandError::Internal)?;
        Ok(vec![AgentStatus {
            provider: AgentProvider::ClaudeCode,
            availability: find::check(self.startable_program()?.as_deref(), &room),
        }])
    }

    pub fn agent_program(&self) -> Result<AgentProgram, CommandError> {
        let (path, chosen) = self.program()?;
        Ok(AgentProgram {
            path: path.map(|path| path.to_string_lossy().into_owned()),
            chosen,
        })
    }

    pub fn choose_program(&self, program: &std::path::Path) -> Result<(), CommandError> {
        if !find::startable(program) || self.in_open_project(program)? {
            return Err(CommandError::UnsuitableProgram);
        }
        Ok(chosen::set_program(&self.app()?, Some(program))?)
    }

    pub fn forget_program(&self) -> Result<(), CommandError> {
        Ok(chosen::set_program(&self.app()?, None)?)
    }

    pub fn blocked_paths(&self, project: &str) -> Result<BlockedPaths, CommandError> {
        self.named_root(project)?;
        Ok(BlockedPaths {
            always: BLOCKED_NAMES
                .iter()
                .map(|name| (*name).to_owned())
                .chain(BLOCKED_STARTS.iter().map(|start| format!("{start}*")))
                .chain(BLOCKED_ENDS.iter().map(|end| format!("*{end}")))
                .collect(),
            own: chosen::blocked(&self.app()?, project)?
                .iter()
                .map(ToString::to_string)
                .collect(),
        })
    }

    /// Only something that is there, so a slip of the pen does not look like protection.
    pub fn block_path(&self, project: &str, path: &str) -> Result<(), CommandError> {
        let root = self.named_root(project)?;
        let path = RelPath::parse(path)?;
        // The project itself.
        if path.parts().next().is_none() {
            return Err(CommandError::InvalidPath);
        }
        root.must_exist(&path)?;
        Ok(chosen::block(&self.app()?, project, &path)?)
    }

    pub fn unblock_path(&self, project: &str, path: &str) -> Result<(), CommandError> {
        self.named_root(project)?;
        Ok(chosen::unblock(
            &self.app()?,
            project,
            &RelPath::parse(path)?,
        )?)
    }

    /// The open project's folder, if the page means that project.
    pub(super) fn named_root(&self, project: &str) -> Result<fs::ProjectRoot, CommandError> {
        match self.open_root()? {
            Some((id, root)) if id == project => Ok(root),
            _ => Err(CommandError::NoProject),
        }
    }
}

#[tauri::command]
pub async fn agent_availability(
    workspace: State<'_, Workspace>,
) -> Result<Vec<AgentStatus>, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.agent_availability()).await
}

#[tauri::command]
pub async fn agent_program(workspace: State<'_, Workspace>) -> Result<AgentProgram, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.agent_program()).await
}

/// Shows the file dialog. `None` when the user cancels.
#[tauri::command]
pub async fn choose_agent_program(
    window: WebviewWindow,
    workspace: State<'_, Workspace>,
) -> Result<Option<AgentProgram>, CommandError> {
    let Some(program) = choose_program_file(window).await? else {
        return Ok(None);
    };
    let workspace = workspace.inner().clone();
    blocking(move || {
        workspace.choose_program(&program)?;
        workspace.agent_program().map(Some)
    })
    .await
}

/// Back to the usual place.
#[tauri::command]
pub async fn forget_agent_program(
    workspace: State<'_, Workspace>,
) -> Result<AgentProgram, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || {
        workspace.forget_program()?;
        workspace.agent_program()
    })
    .await
}

#[tauri::command]
pub async fn blocked_paths(
    project: String,
    workspace: State<'_, Workspace>,
) -> Result<BlockedPaths, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || workspace.blocked_paths(&project)).await
}

#[tauri::command]
pub async fn block_path(
    project: String,
    path: String,
    workspace: State<'_, Workspace>,
) -> Result<BlockedPaths, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || {
        workspace.block_path(&project, &path)?;
        workspace.blocked_paths(&project)
    })
    .await
}

#[tauri::command]
pub async fn unblock_path(
    project: String,
    path: String,
    workspace: State<'_, Workspace>,
) -> Result<BlockedPaths, CommandError> {
    let workspace = workspace.inner().clone();
    blocking(move || {
        workspace.unblock_path(&project, &path)?;
        workspace.blocked_paths(&project)
    })
    .await
}

#[cfg(not(feature = "e2e"))]
async fn choose_program_file(window: WebviewWindow) -> Result<Option<PathBuf>, CommandError> {
    blocking(move || {
        Ok(rfd::FileDialog::new()
            .set_title("Choose Claude Code's program file")
            .add_filter("Program", &["exe"])
            .set_parent(&window)
            .pick_file())
    })
    .await
}

#[cfg(feature = "e2e")]
async fn choose_program_file(_window: WebviewWindow) -> Result<Option<PathBuf>, CommandError> {
    Ok(crate::e2e::picked_agent())
}
