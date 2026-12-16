// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Before anything of the app: no window, no plugin, no app.db (M5-012).
    if std::env::args_os()
        .nth(1)
        .is_some_and(|first| first == liurium_lib::meeting::helper::ARGUMENT)
    {
        return liurium_lib::help_agent();
    }
    liurium_lib::run()
}
