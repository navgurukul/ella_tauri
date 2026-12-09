//! How Ella behaves on this laptop while her window is closed: whether she
//! keeps running in the tray, starts with the laptop, reminds the learner to
//! practise, and lets go of her model's memory after a while hidden.
//!
//! These belong to the laptop, not to a learner, so they live in one file
//! beside the learners' databases (`desktop-settings.json`) rather than in
//! any one of them. Starting with the laptop is the operating system's to
//! keep (`tauri-plugin-autostart`); it is read from there, and the copy here
//! is only what the window last asked for.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use crate::error::{EllaError, EllaResult};

/// How long Ella stays hidden before she lets go of her model, when
/// `free_memory_when_hidden` is on.
pub const REST_AFTER_MINUTES: u64 = 30;

/// What the window shows and saves. Every field has a default, so a file from
/// an older Ella, or one missing a field, still reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSettings {
    /// Closing the window hides it and leaves Ella in the tray. Off, closing
    /// quits, as Ella did before she had a tray.
    pub keep_running: bool,
    /// Ella starts, hidden in the tray, when the learner signs in to the
    /// laptop, and loads her model before anyone opens her.
    pub start_with_laptop: bool,
    /// `HH:MM` on the laptop's clock: a notification then on any day nobody
    /// has practised yet. None is no reminder.
    pub reminder: Option<String>,
    /// Ella lets go of her model after `REST_AFTER_MINUTES` hidden, and loads
    /// it again when she is opened. For laptops short of memory.
    pub free_memory_when_hidden: bool,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            keep_running: true,
            start_with_laptop: false,
            reminder: None,
            free_memory_when_hidden: false,
        }
    }
}

impl DesktopSettings {
    /// Refuses a reminder that is not a time of day, before it is kept.
    pub fn checked(self) -> EllaResult<Self> {
        if let Some(at) = &self.reminder {
            if reminder_time(at).is_none() {
                return Err(EllaError::Validation(format!(
                    "\"{at}\" is not a time of day. Choose a time like 18:30."
                )));
            }
        }
        Ok(self)
    }
}

/// What is kept in the file: the settings, and the day a reminder was last
/// shown, so a restart the same evening does not remind twice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    #[serde(flatten)]
    settings: DesktopSettings,
    reminded_on: Option<NaiveDate>,
}

pub struct DesktopSettingsStore {
    path: PathBuf,
    stored: Mutex<Stored>,
}

impl DesktopSettingsStore {
    /// Reads the file in `data_dir`. A missing or unreadable one is the
    /// defaults: these are preferences, never worth refusing to start over.
    pub fn open(data_dir: &Path) -> Self {
        let path = data_dir.join("desktop-settings.json");
        let stored = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
                eprintln!(
                    "[settings] {} could not be read, so the defaults apply: {error}",
                    path.display()
                );
                Stored::default()
            }),
            Err(_) => Stored::default(),
        };
        Self {
            path,
            stored: Mutex::new(stored),
        }
    }

    pub fn get(&self) -> DesktopSettings {
        self.lock().settings.clone()
    }

    pub fn save(&self, settings: DesktopSettings) -> EllaResult<DesktopSettings> {
        self.save_at(settings, Local::now().naive_local())
    }

    /// `save`, at `now`. A reminder moved to another time is decided afresh
    /// for today: still to come, it can go today even if an earlier time
    /// already settled the day; already past, it starts tomorrow rather than
    /// going off the moment it is chosen.
    fn save_at(
        &self,
        settings: DesktopSettings,
        now: NaiveDateTime,
    ) -> EllaResult<DesktopSettings> {
        let settings = settings.checked()?;
        let mut stored = self.lock();
        let reminded_on = match settings.reminder.as_deref().and_then(reminder_time) {
            Some(at) if settings.reminder != stored.settings.reminder => {
                (now.time() >= at).then(|| now.date())
            }
            _ => stored.reminded_on,
        };
        let next = Stored {
            settings: settings.clone(),
            reminded_on,
        };
        self.write(&next)?;
        *stored = next;
        Ok(settings)
    }

    /// Whether a reminder is due at `now`, and if it is, marks today as
    /// reminded: asked once a minute, it says yes once a day at most.
    /// `practised_today` is only asked when the reminder would otherwise go.
    pub fn take_reminder(
        &self,
        now: NaiveDateTime,
        practised_today: impl FnOnce() -> bool,
    ) -> bool {
        let mut stored = self.lock();
        if !reminder_due(&stored.settings, stored.reminded_on, now) {
            return false;
        }
        // Either way, today is settled: a learner who practised before the
        // reminder's time is not reminded later the same day.
        let next = Stored {
            reminded_on: Some(now.date()),
            ..stored.clone()
        };
        if let Err(error) = self.write(&next) {
            eprintln!("[settings] could not keep the reminder's day: {error}");
        }
        *stored = next;
        !practised_today()
    }

    fn write(&self, stored: &Stored) -> EllaResult<()> {
        fs::write(&self.path, serde_json::to_string_pretty(stored)?)?;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Stored> {
        self.stored.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `HH:MM`, 24-hour.
fn reminder_time(at: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(at.trim(), "%H:%M").ok()
}

/// A reminder is due once its time has come today, if today has not had one.
fn reminder_due(
    settings: &DesktopSettings,
    reminded_on: Option<NaiveDate>,
    now: NaiveDateTime,
) -> bool {
    let Some(at) = settings.reminder.as_deref().and_then(reminder_time) else {
        return false;
    };
    reminded_on != Some(now.date()) && now.time() >= at
}

/// Days in a row the learner has practised, up to today. Today not done yet
/// does not break a run that reached yesterday: the same rule as the streak
/// on screen (`streak` in `src/lib/presentation.ts`). `days` are `YYYY-MM-DD`.
pub fn streak_days(days: &[String], today: NaiveDate) -> u32 {
    let talked: std::collections::HashSet<NaiveDate> = days
        .iter()
        .filter_map(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
        .collect();
    let mut run = 0;
    let mut day = today;
    if !talked.contains(&day) {
        day = day.pred_opt().unwrap_or(day);
    }
    while talked.contains(&day) {
        run += 1;
        let Some(before) = day.pred_opt() else { break };
        day = before;
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: &str, time: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M").unwrap()
    }

    fn date(day: &str) -> NaiveDate {
        NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_laptop_without_a_file_keeps_ella_in_the_tray_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let settings = DesktopSettingsStore::open(dir.path()).get();
        assert_eq!(settings, DesktopSettings::default());
        assert!(settings.keep_running);
        assert!(!settings.start_with_laptop && !settings.free_memory_when_hidden);
        assert_eq!(settings.reminder, None);
    }

    #[test]
    fn settings_outlive_a_restart_and_a_broken_file_is_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let chosen = DesktopSettings {
            keep_running: false,
            start_with_laptop: true,
            reminder: Some("18:30".into()),
            free_memory_when_hidden: true,
        };
        DesktopSettingsStore::open(dir.path())
            .save(chosen.clone())
            .unwrap();
        assert_eq!(DesktopSettingsStore::open(dir.path()).get(), chosen);

        fs::write(dir.path().join("desktop-settings.json"), "{ not json").unwrap();
        assert_eq!(
            DesktopSettingsStore::open(dir.path()).get(),
            DesktopSettings::default()
        );
    }

    #[test]
    fn a_file_from_before_a_setting_existed_still_reads() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("desktop-settings.json"),
            r#"{"keep_running": false}"#,
        )
        .unwrap();
        let settings = DesktopSettingsStore::open(dir.path()).get();
        assert!(!settings.keep_running);
        assert!(!settings.free_memory_when_hidden);
    }

    #[test]
    fn only_a_time_of_day_is_kept_as_a_reminder() {
        let dir = tempfile::tempdir().unwrap();
        let store = DesktopSettingsStore::open(dir.path());
        for wrong in ["6pm", "25:00", "18:60", ""] {
            let asked = DesktopSettings {
                reminder: Some(wrong.into()),
                ..DesktopSettings::default()
            };
            assert!(
                matches!(store.save(asked), Err(EllaError::Validation(_))),
                "{wrong:?}"
            );
        }
        assert_eq!(store.get().reminder, None, "nothing wrong was kept");
    }

    #[test]
    fn a_reminder_comes_once_a_day_after_its_time_and_only_to_who_has_not_practised() {
        let dir = tempfile::tempdir().unwrap();
        let store = DesktopSettingsStore::open(dir.path());
        assert!(
            !store.take_reminder(at("2026-12-09", "19:00"), || false),
            "no reminder chosen"
        );

        store
            .save_at(
                DesktopSettings {
                    reminder: Some("18:30".into()),
                    ..DesktopSettings::default()
                },
                at("2026-12-09", "12:00"),
            )
            .unwrap();
        assert!(
            !store.take_reminder(at("2026-12-09", "18:29"), || false),
            "not yet"
        );
        assert!(store.take_reminder(at("2026-12-09", "18:30"), || false));
        assert!(
            !store.take_reminder(at("2026-12-09", "18:31"), || false),
            "once a day"
        );
        assert!(
            !DesktopSettingsStore::open(dir.path())
                .take_reminder(at("2026-12-09", "21:00"), || false),
            "not again after a restart"
        );
        assert!(
            !store.take_reminder(at("2026-12-10", "18:45"), || true),
            "they already practised"
        );
        assert!(
            !store.take_reminder(at("2026-12-10", "20:00"), || false),
            "and that settled the day"
        );
        assert!(store.take_reminder(at("2026-12-11", "18:30"), || false));
    }

    #[test]
    fn a_reminder_moved_to_later_today_still_comes_today() {
        let dir = tempfile::tempdir().unwrap();
        let store = DesktopSettingsStore::open(dir.path());
        let chosen = |time: &str| DesktopSettings {
            reminder: Some(time.into()),
            ..DesktopSettings::default()
        };
        // On the way to 18:00 the field passed through 06:00, which had
        // already gone by: kept as chosen, it starts tomorrow, and does not
        // go off now.
        store
            .save_at(chosen("06:00"), at("2026-12-09", "15:10"))
            .unwrap();
        assert!(!store.take_reminder(at("2026-12-09", "15:11"), || false));

        store
            .save_at(chosen("18:00"), at("2026-12-09", "15:12"))
            .unwrap();
        assert!(!store.take_reminder(at("2026-12-09", "17:59"), || false));
        assert!(
            store.take_reminder(at("2026-12-09", "18:00"), || false),
            "18:00 still comes today"
        );

        // Saving the same time again, or another setting, settles nothing anew.
        let mut same = chosen("18:00");
        same.free_memory_when_hidden = true;
        store.save_at(same, at("2026-12-09", "18:05")).unwrap();
        assert!(
            !store.take_reminder(at("2026-12-09", "18:06"), || false),
            "once a day"
        );
    }

    #[test]
    fn the_streak_counts_back_from_today_or_yesterday() {
        let days: Vec<String> = ["2026-12-08", "2026-12-07", "2026-12-05"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            streak_days(&days, date("2026-12-09")),
            2,
            "today not done yet keeps the run"
        );
        assert_eq!(streak_days(&days, date("2026-12-08")), 2);
        assert_eq!(
            streak_days(&days, date("2026-12-10")),
            0,
            "a day missed ends it"
        );
        let with_today = [days.clone(), vec!["2026-12-09".into()]].concat();
        assert_eq!(streak_days(&with_today, date("2026-12-09")), 3);
        assert_eq!(streak_days(&[], date("2026-12-09")), 0);
    }
}
