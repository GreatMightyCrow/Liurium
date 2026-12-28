//! Guards the Tauri security baseline from M0-005. A failure here means a config
//! change widened what the webview may do. Update the expectations only together
//! with a documented reason in the security model.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// CSP sources the webview may use: its own bundle and Tauri's IPC channel.
const ALLOWED_CSP_SOURCES: [&str; 7] = [
    "'self'",
    "'none'",
    "ipc:",
    "http://ipc.localhost",
    // Images from the open project, each one checked by Rust (M3-013, ADR-0020).
    "http://liurium-image.localhost",
    // The sandboxed frame that runs Mermaid, and the pictures it answers with, which the
    // page itself makes into `blob:` addresses and shows only as images (M3-011).
    "http://liurium-diagram.localhost",
    "blob:",
];

/// Permissions with a row in the security model's permission table.
const REVIEWED_PERMISSIONS: [&str; 91] = [
    // The window buttons of the custom frame styles (M1-009, ADR-0013).
    "core:window:allow-minimize",
    "core:window:allow-toggle-maximize",
    "core:window:allow-close",
    "core:window:allow-is-maximized",
    // App commands (M2-004, ADR-0018).
    "allow-app-info",
    // Projects (M2-005): the page sends no path; Rust shows the folder dialog.
    "allow-current-project",
    "allow-add-project",
    // Project list (M2-006): ids and names only; locating uses Rust's folder dialog.
    "allow-list-projects",
    "allow-open-project",
    "allow-rename-project",
    "allow-remove-project",
    "allow-locate-project",
    // Copied projects (M2-011): no arguments; only the copy found by the last add.
    "allow-separate-project-copy",
    // Settings (M2-007): only the allowed values pass; Rust changes the window itself.
    "allow-get-settings",
    "allow-update-settings",
    "allow-restart-app",
    // Dashboard arrangement (M4-007): a list of widget ids and shown flags; Rust checks
    // ids, count, and duplicates before it stores the JSON in app.db.
    "allow-get-dashboard-layout",
    "allow-set-dashboard-layout",
    // App data folder (M3-009): no arguments; the folder is the one Rust chose at start.
    // Pruning deletes only Liurium's backup names there and keeps the newest three.
    "allow-app-data-info",
    "allow-open-app-data-folder",
    "allow-prune-backups",
    "allow-reset-sync-warnings",
    // Notes (M3-002): no arguments; paths below the open project only, no content.
    "allow-list-notes",
    // Editor (M3-003): note paths checked in Rust by the walk rules; writes only over
    // the file as last read; text never logged.
    "allow-open-note",
    "allow-update-note",
    "allow-resolve-note-conflict",
    "allow-close-note",
    // Organizing notes (M3-004): names and paths checked in Rust by the tree rules;
    // never replaces, never deletes for good (trash in .liurium), never touches links.
    "allow-create-note",
    "allow-create-folder",
    "allow-rename-entry",
    "allow-move-entry",
    "allow-trash-entry",
    // The notes' trash (M5-018): items named by their id from the list and found again
    // in Rust; deleting for good reaches only the trash and never follows a link.
    "allow-notes-trash",
    "allow-restore-trashed-note",
    "allow-delete-trashed-note",
    "allow-empty-notes-trash",
    // Links (M3-005): the page's text is only parsed; the source path is checked.
    "allow-note-links",
    // Backlinks (M3-006): reads notes of the open project; the path is checked.
    "allow-backlinks",
    // Tags (M3-007): no arguments; tags of the open project from the cache.
    "allow-project-tags",
    // Graph (M5-001): no arguments; reads the open project's cache and its tasks.
    "allow-note-graph",
    // Properties (M3-015): a pure text change, nothing written; the kinds of the open
    // project, and one kind chosen by the user.
    "allow-edit-property",
    "allow-property-kinds",
    "allow-set-property-kind",
    // Changes outside (M3-008): waiting returns only a number; looking takes no
    // arguments; reconciling takes a note path checked by the note rules.
    "allow-wait-note-changes",
    "allow-check-note-changes",
    "allow-reconcile-note",
    // The question when the window closes (M3-016): waiting takes no arguments; an
    // answer acts only while a question waits.
    "allow-wait-close-question",
    "allow-answer-close-question",
    // External links (M3-012): the address is checked in Rust; only http, https, mailto.
    "allow-open-external-link",
    // Search (M4-001): the query is only text, never SQL or FTS5 syntax; reads the open
    // project's cache and notes, and the registry's project names.
    "allow-search-notes",
    // Tasks (M4-003): only the open project's `project.db`, through bound values; ids
    // and fields are checked in Rust, and a note link only names a note of the tree.
    "allow-task-board",
    "allow-trashed-tasks",
    "allow-task-detail",
    "allow-tasks-with-description",
    "allow-export-tasks",
    "allow-export-tasks-elsewhere",
    "allow-create-task",
    "allow-update-task",
    "allow-move-task",
    "allow-trash-task",
    "allow-restore-task",
    "allow-delete-task",
    "allow-create-column",
    "allow-rename-column",
    "allow-move-column",
    "allow-delete-column",
    // Agents (M5-006): no arguments; which agents could start, as fixed words only.
    "allow-agent-availability",
    // Their program file (M5-007): Rust shows the dialog, the page never names a file.
    "allow-agent-program",
    "allow-choose-agent-program",
    "allow-forget-agent-program",
    // What the open project, which has to be named, keeps from agents: paths below it.
    "allow-blocked-paths",
    "allow-block-path",
    "allow-unblock-path",
    // Agents' sessions (M5-007): a message as plain text, the number of a session, and a
    // wait of at most 30 seconds. Rust decides the program and its arguments; the page
    // names one of three levels (M5-019).
    "allow-start-session",
    "allow-session-list",
    "allow-wait-sessions",
    "allow-session-view",
    "allow-say-to-session",
    "allow-stop-session",
    "allow-stop-sessions",
    // Changes by sessions (M5-019): the user's answer to an open question of the open
    // project's session, a lower level, and bringing back a file the session changed, by
    // the key Rust gave it; Rust checks the place and the kept text.
    "allow-answer-session",
    "allow-lower-session",
    "allow-restore-session-file",
    // Agents outside Liurium (M5-012): who is connected, a wait of at most 30 seconds,
    // and the switch of the open project, which has to be named.
    "allow-meeting-view",
    "allow-wait-meeting",
    "allow-allow-agents",
    "allow-allow-waking",
    // The conversation with them (M5-014): reading posts and changes of the open project,
    // which has to be named, writing a post as the user, and a wait of at most 30 seconds.
    "allow-chat-room",
    "allow-chat-write",
    // Old text of a note an agent changed (M5-015): the number of a change in the list;
    // Rust checks the path and the place of the kept text.
    "allow-restore-note",
    "allow-wait-agent-tasks",
];

fn manifest_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn read_json(path: &Path) -> Value {
    let text =
        fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()))
}

#[test]
fn csp_allows_only_local_sources() {
    let config = read_json(&manifest_path("tauri.conf.json"));
    let csp = config["app"]["security"]["csp"]
        .as_str()
        .expect("csp must be set as a string");

    for directive in csp.split(';').map(str::trim).filter(|d| !d.is_empty()) {
        let mut parts = directive.split_whitespace();
        let name = parts.next().unwrap_or_default();
        for source in parts {
            assert!(
                ALLOWED_CSP_SOURCES.contains(&source),
                "{name} allows unexpected source {source}"
            );
        }
    }
}

#[test]
fn hardening_flags_are_set() {
    let config = read_json(&manifest_path("tauri.conf.json"));
    // Off only because the app freezes the main page itself: Tauri's flag also reaches
    // frames on Windows, where Mermaid cannot load with it (M3-011). The real page is
    // checked in `e2e/diagrams.spec.ts`.
    assert_eq!(
        config["app"]["security"]["freezePrototype"],
        Value::Bool(false)
    );
    let window = fs::read_to_string(manifest_path("src/window.rs")).expect("window.rs");
    assert!(
        window.contains("Object.freeze(Object.prototype)")
            && window.contains(".initialization_script(FREEZE_MAIN_PAGE)"),
        "the main page must freeze Object.prototype itself"
    );
    assert_ne!(config["app"]["withGlobalTauri"], Value::Bool(true));
}

/// Every permission granted by any capability file, with the file it came from.
fn granted_permissions() -> Vec<(PathBuf, String)> {
    // Tauri loads every file in this folder, so check all of them.
    let dir = manifest_path("capabilities");
    let mut granted = Vec::new();
    for entry in fs::read_dir(&dir).expect("capabilities folder must exist") {
        let path = entry.expect("readable directory entry").path();
        let capability = read_json(&path);
        let permissions = capability["permissions"]
            .as_array()
            .unwrap_or_else(|| panic!("{} has no permissions array", path.display()));
        for permission in permissions {
            let id = permission
                .as_str()
                .or_else(|| permission["identifier"].as_str())
                .unwrap_or("<invalid>");
            granted.push((path.clone(), id.to_owned()));
        }
    }
    granted
}

/// The command names inside `generate_handler![...]` in `lib.rs`.
fn registered_commands() -> Vec<String> {
    let source = fs::read_to_string(manifest_path("src/lib.rs")).expect("lib.rs");
    let start = source
        .find("generate_handler![")
        .expect("lib.rs registers its commands with generate_handler!")
        + "generate_handler![".len();
    let end = start + source[start..].find(']').expect("closing bracket");
    source[start..end]
        .split(',')
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| path.rsplit("::").next().unwrap_or(path).to_owned())
        .collect()
}

#[test]
fn capabilities_grant_only_reviewed_permissions() {
    for (path, id) in granted_permissions() {
        assert!(
            REVIEWED_PERMISSIONS.contains(&id.as_str()),
            "{} grants unreviewed permission {id}",
            path.display()
        );
    }
}

#[test]
fn every_registered_command_has_a_permission() {
    // Tauri rejects a command without a granted permission (app manifest in build.rs),
    // so a missing entry would only show up as a failure in the running app.
    let build = fs::read_to_string(manifest_path("build.rs")).expect("build.rs");
    let granted: Vec<String> = granted_permissions()
        .into_iter()
        .map(|(_, id)| id)
        .collect();
    let commands = registered_commands();
    assert!(!commands.is_empty(), "no commands found in lib.rs");
    for command in commands {
        assert!(
            build.contains(&format!("\"{command}\"")),
            "{command} is missing from COMMANDS in build.rs"
        );
        let permission = format!("allow-{}", command.replace('_', "-"));
        assert!(
            granted.contains(&permission),
            "{command} needs {permission} in a capability"
        );
    }
}
