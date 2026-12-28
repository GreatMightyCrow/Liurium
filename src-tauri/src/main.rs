// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Before anything of the app: no window, no plugin, no app.db (M5-012).
    let first = std::env::args_os().nth(1);
    if let Some(first) = first {
        if first == liurium_lib::meeting::helper::ARGUMENT {
            return liurium_lib::help_agent();
        }
        // Waits for a mention of a Claude Code session outside Liurium (M5-020).
        if first == liurium_lib::meeting::hook::ARGUMENT {
            std::process::exit(liurium_lib::wake_hook());
        }
        // An agent that Liurium itself started (M5-007).
        if first == liurium_lib::agents::claude::door::ARGUMENT {
            return liurium_lib::agents::claude::door::help();
        }
    }
    liurium_lib::run()
}
