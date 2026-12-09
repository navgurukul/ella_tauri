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

use std::sync::Mutex;

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, Window, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;

use crate::setup::{SetupProgress, SetupStage};

/// The window's label, from `tauri.conf.json` (the default, since it names none).
const MAIN: &str = "main";

/// Told to the window when it hides, so a talk stops listening and speaking:
/// a hidden window must not keep the microphone open. Matches
/// `onWindowHidden` in `src/lib/bridge.ts`.
pub const WINDOW_HIDDEN_EVENT: &str = "ella://window-hidden";

const TRAY: &str = "ella";
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// The menu's status line, and what it last said, so a download's many
/// announcements only touch the menu when the shown percentage moves.
struct TrayStatus<R: Runtime> {
    line: MenuItem<R>,
    shown: Mutex<String>,
}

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
    Ok(())
}

/// Each setup announcement: the status line follows it, and the end of setup
/// is told in a notification when nobody can see the window.
pub fn setup_changed<R: Runtime>(app: &AppHandle<R>, progress: &SetupProgress) {
    let Some(status) = app.try_state::<TrayStatus<R>>() else {
        return;
    };
    let text = status_line(progress);
    {
        let mut shown = status
            .shown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *shown == text {
            return;
        }
        *shown = text.clone();
    }
    let _ = status.line.set_text(&text);
    if let Some(tray) = app.tray_by_id(TRAY) {
        let _ = tray.set_tooltip(Some(tooltip(&text)));
    }
    if window_hidden(app) {
        if let Some((title, body)) = notice(progress.stage) {
            notify(app, title, body);
        }
    }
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

fn notify<R: Runtime>(app: &AppHandle<R>, title: &str, body: &str) {
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[tray] could not show a notification: {error}");
    }
}

fn window_hidden<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(MAIN)
        .map(|window| !window.is_visible().unwrap_or(true))
        .unwrap_or(false)
}

/// Brings the window back: shown, restored if minimised, and in front.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(MAIN) else {
        eprintln!("[tray] there is no window to show");
        return;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Closing the window hides it; Ella keeps running in the tray.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.label() != MAIN {
            return;
        }
        api.prevent_close();
        if let Err(error) = window.hide() {
            eprintln!("[tray] could not hide the window: {error}");
        }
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
