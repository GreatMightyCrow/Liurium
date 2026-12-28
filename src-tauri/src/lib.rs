pub mod agents;
pub mod commands;
pub mod domain;
#[cfg(feature = "e2e")]
mod e2e;
mod frame;
pub mod meeting;
pub mod storage;
#[cfg(test)]
mod test_support;
mod theme;
mod window;

use std::path::PathBuf;

use commands::{
    Preferences, Startup, Workspace,
    meeting::{Meeting, PATIENCE, Reception},
};
use tauri::{App, Manager};

/// The same as `identifier` in `tauri.conf.json`, for the helper, which runs without
/// Tauri (M5-012).
const IDENTIFIER: &str = "io.github.greatmightycrow.liurium";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First, so a second start ends before anything else is set up and never opens
        // app.db (M2-010). Its working folder and arguments are untrusted and ignored.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::focus(app);
        }))
        // Every command here needs its permission (build.rs, capabilities, ADR-0018).
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::projects::current_project,
            commands::projects::add_project,
            commands::projects::list_projects,
            commands::projects::open_project,
            commands::projects::rename_project,
            commands::projects::remove_project,
            commands::projects::locate_project,
            commands::projects::separate_project_copy,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::restart_app,
            commands::settings::get_dashboard_layout,
            commands::settings::set_dashboard_layout,
            commands::data::app_data_info,
            commands::data::open_app_data_folder,
            commands::data::prune_backups,
            commands::data::reset_sync_warnings,
            commands::notes::list_notes,
            commands::editor::open_note,
            commands::editor::update_note,
            commands::editor::resolve_note_conflict,
            commands::editor::close_note,
            commands::organize::create_note,
            commands::organize::create_folder,
            commands::organize::rename_entry,
            commands::organize::move_entry,
            commands::organize::trash_entry,
            commands::note_trash::notes_trash,
            commands::note_trash::restore_trashed_note,
            commands::note_trash::delete_trashed_note,
            commands::note_trash::empty_notes_trash,
            commands::links::note_links,
            commands::links::backlinks,
            commands::links::project_tags,
            commands::graph::note_graph,
            commands::properties::edit_property,
            commands::properties::property_kinds,
            commands::properties::set_property_kind,
            commands::changes::wait_note_changes,
            commands::changes::check_note_changes,
            commands::editor::reconcile_note,
            commands::closing::wait_close_question,
            commands::closing::answer_close_question,
            commands::links::open_external_link,
            commands::search::search_notes,
            commands::tasks::task_board,
            commands::tasks::trashed_tasks,
            commands::tasks::task_detail,
            commands::tasks::tasks_with_description,
            commands::task_export::export_tasks,
            commands::task_export::export_tasks_elsewhere,
            commands::tasks::create_task,
            commands::tasks::update_task,
            commands::tasks::move_task,
            commands::tasks::trash_task,
            commands::tasks::restore_task,
            commands::tasks::delete_task,
            commands::tasks::create_column,
            commands::tasks::rename_column,
            commands::tasks::move_column,
            commands::tasks::delete_column,
            commands::agents::agent_availability,
            commands::agents::agent_program,
            commands::agents::choose_agent_program,
            commands::agents::forget_agent_program,
            commands::agents::blocked_paths,
            commands::agents::block_path,
            commands::agents::unblock_path,
            commands::sessions::start_session,
            commands::sessions::session_list,
            commands::sessions::wait_sessions,
            commands::sessions::session_view,
            commands::sessions::say_to_session,
            commands::sessions::stop_session,
            commands::sessions::stop_sessions,
            commands::sessions::answer_session,
            commands::sessions::lower_session,
            commands::sessions::restore_session_file,
            commands::meeting::meeting_view,
            commands::meeting::wait_meeting,
            commands::meeting::allow_agents,
            commands::meeting_wake::allow_waking,
            commands::meeting_work::chat_room,
            commands::meeting_work::chat_write,
            commands::meeting_notes::restore_note,
            commands::meeting_work::wait_agent_tasks
        ])
        // Reachable from the page without a permission, so it is reviewed like a command:
        // only images the walk listed, in the open project (M3-013).
        .register_asynchronous_uri_scheme_protocol(
            commands::images::SCHEME,
            commands::images::handle,
        )
        // Likewise: only the diagram frame's own page and scripts (M3-011).
        .register_asynchronous_uri_scheme_protocol(
            commands::diagrams::SCHEME,
            commands::diagrams::handle,
        )
        .setup(|app| {
            let app_dir = app_data_dir(app);
            let startup = Startup::open(app_dir.as_deref());
            let settings = startup.settings.settings;
            let workspace = Workspace::new(
                app_dir.clone(),
                &startup.data,
                sync_roots(),
                settings.startup,
            );
            app.manage(open_meeting(app_dir, workspace.clone()));
            app.manage(workspace);
            app.manage(Preferences::new(startup.settings.clone()));
            app.manage(startup);
            window::create_main_window(app.handle(), settings)
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn app_data_dir(app: &App) -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(dir) = e2e::data_dir() {
        return Some(dir);
    }
    app.path().app_local_data_dir().ok()
}

/// Lets agents' programs in (M5-012). The app also runs when this fails; the page then
/// says that no agent can connect.
fn open_meeting(app_dir: Option<PathBuf>, workspace: Workspace) -> Meeting {
    // The same room, so sessions keep their old texts apart from the guests' (M5-019).
    let guests = workspace.guests().clone();
    let host = std::sync::Arc::new(Reception {
        workspace,
        guests: guests.clone(),
        patience: PATIENCE,
    });
    let opened = app_dir.and_then(|dir| {
        let helper = std::env::current_exe().ok()?;
        let entering = guests.clone();
        // Inside the runtime, as the pipe needs it.
        let server = tauri::async_runtime::block_on(async move {
            meeting::server::Server::open(&dir, host, entering)
        })
        .ok()?;
        tauri::async_runtime::spawn(server.run());
        Some(helper.to_string_lossy().into_owned())
    });
    Meeting {
        guests,
        helper: opened,
    }
}

/// `liurium.exe --agent-helper`, started by an agent's program (M5-012, ADR-0026).
pub fn help_agent() {
    meeting::helper::run(helper_app_dir());
}

/// `liurium.exe --wake-hook`, started by Claude Code after every answer (M5-020). Gives
/// the process's exit code.
pub fn wake_hook() -> i32 {
    meeting::hook::run(helper_app_dir())
}

/// The app data folder without Tauri; the same one as `app_data_dir`.
fn helper_app_dir() -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(dir) = e2e::data_dir() {
        return Some(dir);
    }
    dirs::data_local_dir().map(|dir| dir.join(IDENTIFIER))
}

fn sync_roots() -> Vec<domain::sync::SyncRoot> {
    #[cfg(feature = "e2e")]
    return e2e::sync_roots();
    #[cfg(not(feature = "e2e"))]
    domain::sync::detect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_helper_looks_where_the_app_keeps_its_data() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("json");
        assert_eq!(config["identifier"], super::IDENTIFIER);
    }
}
