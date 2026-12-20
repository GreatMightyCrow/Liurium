//! The main window, created from its entry in `tauri.conf.json` (`create: false`)
//! with the stored frame style (ADR-0013), theme, and mode (ADR-0015, M2-007).

use crate::commands::{
    Preferences, Workspace,
    closing::{CloseQuestion, SESSIONS_END_WITHIN},
    editor::CloseCheck,
};
use crate::domain::settings::Settings;
use crate::frame::FrameStyle;
use crate::theme::Theme;
use std::{error::Error, time::Duration};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// The label of the main window in `tauri.conf.json`.
const MAIN: &str = "main";

/// Done here instead of Tauri's `freezePrototype`: on Windows that also runs in every
/// frame, and Mermaid cannot load with a frozen prototype. Its frame is sandboxed and
/// shares nothing with this page, so only the page needs this (M3-011).
pub const FREEZE_MAIN_PAGE: &str =
    "if (window.top === window) { Object.freeze(Object.prototype); }";

pub fn create_main_window(app: &AppHandle, settings: Settings) -> Result<(), Box<dyn Error>> {
    let theme = settings.theme.theme();
    let mut config = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .ok_or("tauri.conf.json defines no window")?;
    config.decorations = settings.frame.decorations();
    config.theme = settings.mode.window_theme();
    // With the system mode the theme is known only once the window exists, so the
    // window stays hidden until its background matches.
    config.visible = false;
    config.url = page(settings.frame, theme);
    let builder = WebviewWindowBuilder::from_config(app, &config)?
        .initialization_script(FREEZE_MAIN_PAGE)
        .initialization_script(theme.start_script())
        .icon(theme.window_icon())?;
    // The end-to-end build keeps WebView2's own data in the test's folder too.
    #[cfg(feature = "e2e")]
    let builder = match crate::e2e::data_dir() {
        Some(dir) => builder.data_directory(dir.join("EBWebView")),
        None => builder,
    };
    let window = builder.build()?;
    paint(&window, theme);
    zoom(&window, &settings);
    // Windows' mode can change while Liurium runs; the background follows with the
    // theme chosen by then.
    let follower = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::ThemeChanged(shown) => {
            let theme = follower.state::<Preferences>().settings().theme.theme();
            let _ = follower.set_background_color(Some(theme.background(*shown)));
        }
        // Every way of closing (button, native frame, Alt + F4) passes here (M3-003).
        WindowEvent::CloseRequested { api, .. } if !may_close(&follower) => {
            api.prevent_close();
        }
        _ => {}
    });
    window.show()?;
    Ok(())
}

/// How long the page has to show the question when the window closes.
const PAGE_ANSWERS_WITHIN: Duration = Duration::from_secs(3);

/// Asks before agents' sessions are stopped (M5-007), then saves the open note's draft.
/// If that fails, the window stays and the page asks the user (M3-016). A page that does not show the question
/// must not keep the window open: the text is kept as a copy and the window closes
/// (owner decision); if the copy fails too, it stays open so nothing is lost.
fn may_close(window: &WebviewWindow) -> bool {
    let Some(workspace) = window.try_state::<Workspace>() else {
        return true;
    };
    let sessions = workspace.sessions().clone();
    let count = sessions.running().len();
    if count > 0 {
        // First: whoever lets them run on keeps the window, and needs no other answer.
        let question = CloseQuestion::Sessions { count };
        ask(window, &workspace, question, move |window| {
            // A page that does not answer must not keep agents running behind it. If they
            // do not end, the job objects end them with Liurium. So not `close`, which
            // would ask about them again.
            sessions.stop_all(SESSIONS_END_WITHIN);
            if window
                .try_state::<Workspace>()
                .is_none_or(|workspace| draft_is_safe(window, &workspace))
            {
                let _ = window.destroy();
            }
        });
        return false;
    }
    draft_is_safe(window, &workspace)
}

/// Whether the open note is saved; if not, the page asks.
fn draft_is_safe(window: &WebviewWindow, workspace: &Workspace) -> bool {
    let editor = workspace.editor().clone();
    let CloseCheck::Unsaved(question) = editor.save_before_close() else {
        return true;
    };
    ask(window, workspace, question, move |window| {
        if editor.keep_both_before_close() {
            let _ = window.destroy();
        }
    });
    false
}

/// Puts the question to the page. `unanswered` runs when the page does not show it in
/// time.
fn ask(
    window: &WebviewWindow,
    workspace: &Workspace,
    question: CloseQuestion,
    unanswered: impl FnOnce(&WebviewWindow) + Send + 'static,
) {
    let questions = workspace.close_questions().clone();
    let asked = questions.ask(question);
    // It may be minimized, closed from the taskbar. A failure leaves it where it is.
    let _ = window.unminimize();
    let _ = window.set_focus();
    let window = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PAGE_ANSWERS_WITHIN);
        if questions.take_unshown(asked) {
            unanswered(&window);
        }
    });
}

/// Brings the main window to the front for a second start (M2-010). A window still
/// hidden is starting up and shows itself once its background matches.
pub fn focus(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        // A failure leaves the window where it is; the second start ends either way.
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// A changed theme, mode, and zoom take effect at once; the frame style needs a
/// restart.
pub fn apply(window: &WebviewWindow, settings: &Settings) {
    let theme = settings.theme.theme();
    // Icon and background are looks only; a failure keeps the old ones, the saved
    // settings stay and apply at the next start.
    let _ = window.set_icon(theme.window_icon());
    let _ = window.set_theme(settings.mode.window_theme());
    paint(window, theme);
    zoom(window, settings);
}

/// WebView2's own zoom keys are off (`zoomHotkeysEnabled: false`, M3-009): the page
/// sends a new step through `update_settings`, so the stored zoom is always the one
/// shown. A failure leaves the old zoom; the saved one applies at the next start.
fn zoom(window: &WebviewWindow, settings: &Settings) {
    let _ = window.set_zoom(settings.zoom.factor());
}

/// The background only prevents a flash; the window must work even if setting it
/// fails, so the error is ignored.
fn paint(window: &WebviewWindow, theme: Theme) {
    if let Ok(shown) = window.theme() {
        let _ = window.set_background_color(Some(theme.background(shown)));
    }
}

fn page(style: FrameStyle, theme: Theme) -> WebviewUrl {
    WebviewUrl::App(format!("index.html?{}&{}", style.query(), theme.query()).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeChoice;

    #[test]
    fn the_page_url_names_frame_and_theme() {
        let WebviewUrl::App(path) = page(FrameStyle::default(), ThemeChoice::default().theme())
        else {
            panic!("the main window must load the bundled page");
        };
        assert_eq!(
            path.to_str(),
            Some("index.html?frame=liurium&accent=orange&base=warm")
        );
    }
}
