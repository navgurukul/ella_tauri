//! What Ella does by herself while she runs in the tray, checked once a
//! minute: the day's practice reminder, and letting go of her model after
//! a while hidden on a laptop that asked for that.

use std::{thread, time::Duration};

use chrono::Local;
use tauri::{AppHandle, Manager, Runtime};

use crate::{
    application::PracticeNudge,
    desktop_settings::{DesktopSettingsStore, REST_AFTER_MINUTES},
    ipc::{AppState, SetupState},
    tray,
};

const EVERY: Duration = Duration::from_secs(60);

/// Runs until the app closes.
pub fn start<R: Runtime>(app: AppHandle<R>) {
    let started = thread::Builder::new()
        .name("ella-background".into())
        .spawn(move || loop {
            thread::sleep(EVERY);
            remind(&app);
            rest(&app);
        });
    if let Err(error) = started {
        eprintln!("[background] could not start: {error}");
    }
}

fn remind<R: Runtime>(app: &AppHandle<R>) {
    let (Some(settings), Some(service)) = (
        app.try_state::<DesktopSettingsStore>(),
        app.try_state::<AppState>(),
    ) else {
        return;
    };
    let mut nudge = None;
    let due = settings.take_reminder(Local::now().naive_local(), || {
        nudge = service.0.practice_nudge().unwrap_or_else(|error| {
            eprintln!("[background] could not tell who has practised today: {error}");
            None
        });
        nudge.is_none()
    });
    if let Some(nudge) = nudge.filter(|_| due) {
        let (title, body) = reminder_words(&nudge);
        tray::notify(app, &title, &body);
    }
}

/// The reminder's words: by name and streak when there is one learner to
/// speak to, and for anyone otherwise.
fn reminder_words(nudge: &PracticeNudge) -> (String, String) {
    let title = match &nudge.name {
        Some(name) => format!("Time to practise, {name}"),
        None => "Time to practise with Ella".into(),
    };
    let body = match nudge.streak_days {
        0 => "A few minutes of talking with Ella today makes a difference.".into(),
        1 => "Talk with Ella today to make it two days in a row.".into(),
        days => format!("Talk with Ella today to keep your {days}-day streak going."),
    };
    (title, body)
}

fn rest<R: Runtime>(app: &AppHandle<R>) {
    let Some(settings) = app.try_state::<DesktopSettingsStore>() else {
        return;
    };
    if !settings.get().free_memory_when_hidden {
        return;
    }
    let long_enough = tray::hidden_for(app)
        .is_some_and(|hidden| hidden >= Duration::from_secs(REST_AFTER_MINUTES * 60));
    if !long_enough {
        return;
    }
    let Some(setup) = app.try_state::<SetupState>() else {
        return;
    };
    if setup.0.rest() {
        eprintln!(
            "[background] Ella let go of her model after {REST_AFTER_MINUTES} minutes hidden"
        );
        tray::set_status(app, "Ella is resting to save memory");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reminder_speaks_to_one_learner_by_name_and_streak() {
        let asha = |streak_days| PracticeNudge {
            name: Some("Asha".into()),
            streak_days,
        };
        assert_eq!(
            reminder_words(&asha(4)),
            (
                "Time to practise, Asha".into(),
                "Talk with Ella today to keep your 4-day streak going.".into()
            )
        );
        assert_eq!(
            reminder_words(&asha(1)).1,
            "Talk with Ella today to make it two days in a row."
        );
        assert_eq!(
            reminder_words(&asha(0)).1,
            "A few minutes of talking with Ella today makes a difference."
        );
        assert_eq!(
            reminder_words(&PracticeNudge::default()).0,
            "Time to practise with Ella"
        );
    }
}
