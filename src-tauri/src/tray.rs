//! Ella's icon in the notification area (the menu bar on macOS), and the
//! window that hides behind it instead of closing.
//!
//! Closing the window used to quit Ella, which stopped llama-server and threw
//! away a model that takes a while to load. Now the window only hides: Ella
//! stays loaded, so opening her again from the tray, the Start menu or the
//! desktop shortcut (see `single_instance` in `lib.rs`) is immediate. "Quit
//! Ella" in the tray's menu is the way out, and it goes through the same
//! `RunEvent::Exit` shutdown as before.
//!
//! The menu's first line says how setup is going, and a notification says
//! when it is over if the window is hidden by then: with the window closed,
//! the tray is the only place a learner can see whether Ella is ready.
//!
//! Whether closing hides at all is the laptop's choice
//! (`DesktopSettings::keep_running`); off, closing quits as it used to.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, Window, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;

use crate::{
    desktop_settings::DesktopSettingsStore,
    ipc::SetupState,
    setup::{SetupProgress, SetupStage},
};

/// The window's label, from `tauri.conf.json` (the default, since it names none).
const MAIN: &str = "main";

/// Told to the window when it hides, so a talk stops listening and speaking:
/// a hidden window must not keep the microphone open. Matches
/// `onWindowHidden` in `src/lib/bridge.ts`.
pub const WINDOW_HIDDEN_EVENT: &str = "ella://window-hidden";

/// Told to the window when it is shown again from the tray. Matches
/// `onWindowShown` in `src/lib/bridge.ts`.
pub const WINDOW_SHOWN_EVENT: &str = "ella://window-shown";

const TRAY: &str = "ella";
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// The menu's status line, and what it last said, so a download's many
/// announcements only touch the menu when the shown percentage moves.
struct TrayStatus<R: Runtime> {
    line: MenuItem<R>,
    shown: Mutex<String>,
}

/// When the window was last hidden, while it still is: how long Ella has sat
/// in the tray, for resting her model (`background`).
#[derive(Default)]
struct Hidden(Mutex<Option<Instant>>);

/// Puts Ella's icon in the tray, saying where setup has got to. Left click
/// opens the window; right click shows the menu.
///
/// Called before setup starts, so no announcement can come before the icon.
pub fn install<R: Runtime>(app: &AppHandle<R>, setup: &SetupProgress) -> tauri::Result<()> {
    let status = status_line(setup);
    let line = MenuItem::with_id(app, "status", &status, false, None::<&str>)?;
    let open = MenuItem::with_id(app, OPEN, "Open Ella", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit Ella", true, None::<&str>)?;
    let separator = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(app, &[&line, &separator()?, &open, &separator()?, &quit])?;

    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip(tooltip(&status))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            OPEN => show_main(app),
            // Through `RunEvent::Exit`, which stops the engines and folds
            // the database's log in (see `run` in lib.rs).
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(TrayStatus {
        line,
        shown: Mutex::new(status),
    });
    app.manage(Hidden::default());
    Ok(())
}

/// Each setup announcement: the status line follows it, and the end of setup
/// is told in a notification when nobody can see the window.
pub fn setup_changed<R: Runtime>(app: &AppHandle<R>, progress: &SetupProgress) {
    if !set_status(app, &status_line(progress)) {
        return;
    }
    if window_hidden(app) {
        if let Some((title, body)) = notice(progress.stage) {
            notify(app, title, body);
        }
    }
}

/// Puts `text` on the menu's first line and in the tooltip. False when it
/// was already there, or there is no tray.
pub fn set_status<R: Runtime>(app: &AppHandle<R>, text: &str) -> bool {
    let Some(status) = app.try_state::<TrayStatus<R>>() else {
        return false;
    };
    {
        let mut shown = status.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if *shown == text {
            return false;
        }
        *shown = text.to_string();
    }
    let _ = status.line.set_text(text);
    if let Some(tray) = app.tray_by_id(TRAY) {
        let _ = tray.set_tooltip(Some(tooltip(text)));
    }
    true
}

/// The menu's first line for a setup announcement.
fn status_line(progress: &SetupProgress) -> String {
    match progress.stage {
        SetupStage::Downloading if progress.total_bytes > 0 => {
            let percent = progress.downloaded_bytes.saturating_mul(100) / progress.total_bytes;
            format!("Getting Ella ready: {}% downloaded", percent.min(100))
        }
        SetupStage::Downloading | SetupStage::Loading => "Getting Ella ready…".into(),
        SetupStage::Ready => "Ella is ready to talk".into(),
        SetupStage::Failed => "Ella could not get ready".into(),
    }
}

fn tooltip(status: &str) -> String {
    format!("Ella: {status}")
}

/// What to say, if anything, when setup reaches `stage` behind a hidden window.
fn notice(stage: SetupStage) -> Option<(&'static str, &'static str)> {
    match stage {
        SetupStage::Ready => Some(("Ella is ready", "Open Ella from the tray to start talking.")),
        SetupStage::Failed => Some((
            "Ella could not get ready",
            "Open Ella from the tray to try again.",
        )),
        SetupStage::Downloading | SetupStage::Loading => None,
    }
}

pub fn notify<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) {
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[tray] could not show a notification: {error}");
    }
}

pub fn window_hidden<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(MAIN)
        .map(|window| !window.is_visible().unwrap_or(true))
        .unwrap_or(false)
}

/// How long the window has been hidden; None while it shows.
pub fn hidden_for<R: Runtime>(app: &AppHandle<R>) -> Option<Duration> {
    let hidden = app.try_state::<Hidden>()?;
    let since = *hidden.0.lock().unwrap_or_else(PoisonError::into_inner);
    since.map(|at| at.elapsed())
}

fn mark_hidden<R: Runtime>(app: &AppHandle<R>, hidden: bool) {
    if let Some(state) = app.try_state::<Hidden>() {
        *state.0.lock().unwrap_or_else(PoisonError::into_inner) = hidden.then(Instant::now);
    }
}

/// Brings the window back: shown, restored if minimised, and in front. A
/// model let go of while Ella was hidden starts loading again now, and the
/// window says she is waking up until it has.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(MAIN) else {
        eprintln!("[tray] there is no window to show");
        return;
    };
    mark_hidden(app, false);
    if let Some(setup) = app.try_state::<SetupState>() {
        setup.0.wake();
    }
    crate::window_fit::show_fitted(&window);
    let _ = window.unminimize();
    let _ = window.set_focus();
    let _ = window.emit_to(MAIN, WINDOW_SHOWN_EVENT, ());
}

/// Starts Ella hidden in the tray, as she does when the laptop starts her.
pub fn start_hidden<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.hide();
        mark_hidden(app, true);
    }
}

/// Closing the window hides it and Ella keeps running in the tray, unless
/// this laptop has chosen otherwise.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.label() != MAIN {
            return;
        }
        let keep_running = window
            .try_state::<DesktopSettingsStore>()
            .map_or(true, |settings| settings.get().keep_running);
        if !keep_running {
            return;
        }
        api.prevent_close();
        if let Err(error) = window.hide() {
            eprintln!("[tray] could not hide the window: {error}");
        }
        mark_hidden(window.app_handle(), true);
        let _ = window.emit_to(MAIN, WINDOW_HIDDEN_EVENT, ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(stage: SetupStage, downloaded_bytes: u64, total_bytes: u64) -> SetupProgress {
        SetupProgress {
            stage,
            downloaded_bytes,
            total_bytes,
            ..crate::setup::progress_for_tests()
        }
    }

    #[test]
    fn the_status_line_follows_setup() {
        assert_eq!(
            status_line(&at(SetupStage::Loading, 0, 0)),
            "Getting Ella ready…"
        );
        assert_eq!(
            status_line(&at(SetupStage::Downloading, 0, 0)),
            "Getting Ella ready…"
        );
        assert_eq!(
            status_line(&at(SetupStage::Downloading, 450, 1000)),
            "Getting Ella ready: 45% downloaded"
        );
        assert_eq!(
            status_line(&at(SetupStage::Ready, 0, 0)),
            "Ella is ready to talk"
        );
        assert_eq!(
            status_line(&at(SetupStage::Failed, 0, 0)),
            "Ella could not get ready"
        );
    }

    #[test]
    fn only_the_end_of_setup_is_worth_a_notification() {
        assert!(notice(SetupStage::Ready).is_some());
        assert!(notice(SetupStage::Failed).is_some());
        assert!(notice(SetupStage::Downloading).is_none());
        assert!(notice(SetupStage::Loading).is_none());
    }
}
