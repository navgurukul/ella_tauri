//! The learners kept on this laptop, one database file each.
//!
//! Every learner has a whole `ella.sqlite3` of their own, and the one in use
//! is the one `Database` has open. The rest of the app goes on knowing one
//! learner at a time, exactly as before, so no table had to learn whose row
//! is whose, and a learner's file is everything about them.
//!
//! The first learner keeps the file every release before this one used,
//! `ella.sqlite3` in app data, so an update moves nothing. Learners added
//! since live in `profiles/<id>.sqlite3`, and `profiles/active` names whoever
//! was in use last, for the next launch to open.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{EllaError, EllaResult};

/// The learner in `ella.sqlite3`, the file the laptop has always had.
pub const MAIN: &str = "main";

/// One learner as the learner picker shows them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
    pub avatar_color: Option<String>,
    /// Whether picking them asks for their PIN (`crate::pin`). A learner
    /// saved before PINs has none until they next sign in.
    #[serde(default)]
    pub has_pin: bool,
    /// The learner whose file is open now.
    pub active: bool,
}

/// Who is in a learner's file, read without opening it for `Database`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    pub avatar_color: Option<String>,
    /// When they first met Ella, which orders the picker.
    pub created_at: String,
    pub has_pin: bool,
}

pub struct Profiles {
    data_dir: PathBuf,
    active: Mutex<String>,
}

impl Profiles {
    /// The learners under `data_dir`, with whoever was in use last active.
    /// A missing or unreadable `profiles/active`, or one naming a file that
    /// has gone, means the main learner.
    pub fn open(data_dir: &Path) -> Self {
        let profiles = Self {
            data_dir: data_dir.to_path_buf(),
            active: Mutex::new(MAIN.into()),
        };
        let remembered = fs::read_to_string(profiles.active_file())
            .ok()
            .map(|id| id.trim().to_string())
            .filter(|id| valid_id(id) && profiles.path(id).exists());
        if let Some(id) = remembered {
            *profiles.lock() = id;
        }
        profiles
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, String> {
        self.active.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn folder(&self) -> PathBuf {
        self.data_dir.join("profiles")
    }

    fn active_file(&self) -> PathBuf {
        self.folder().join("active")
    }

    /// The database file of learner `id`.
    pub fn path(&self, id: &str) -> PathBuf {
        if id == MAIN {
            self.data_dir.join("ella.sqlite3")
        } else {
            self.folder().join(format!("{id}.sqlite3"))
        }
    }

    pub fn active(&self) -> String {
        self.lock().clone()
    }

    pub fn active_path(&self) -> PathBuf {
        self.path(&self.active())
    }

    /// Whether `id` names a learner file that is there to open.
    pub fn exists(&self, id: &str) -> bool {
        valid_id(id) && self.path(id).exists()
    }

    /// Makes `id` the learner in use, and the one the next launch opens.
    /// Called once `Database` has the file open. Failing to remember it only
    /// costs the next launch opening the main learner, so it is not an error.
    pub fn set_active(&self, id: &str) {
        *self.lock() = id.to_string();
        let remembered = fs::create_dir_all(self.folder())
            .and_then(|()| fs::write(self.active_file(), id));
        if let Err(error) = remembered {
            eprintln!("[profiles] could not remember the learner in use: {error}");
        }
    }

    /// A name for a learner's file that no file has yet.
    pub fn fresh_id(&self) -> EllaResult<String> {
        fs::create_dir_all(self.folder())?;
        Ok(format!("learner-{}", Uuid::new_v4().simple()))
    }

    /// Every learner file there is, main first, then the rest by name.
    pub fn ids(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if self.path(MAIN).exists() {
            ids.push(MAIN.to_string());
        }
        let mut others: Vec<String> = fs::read_dir(self.folder())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id = name.strip_suffix(".sqlite3")?;
                valid_id(id).then(|| id.to_string())
            })
            .filter(|id| id != MAIN)
            .collect();
        others.sort();
        ids.extend(others);
        ids
    }

    /// Who is in learner `id`'s file without opening it for `Database`.
    /// `None` for a file with nobody in it yet, an "Add a learner" never
    /// finished.
    pub fn peek(&self, id: &str) -> Option<Saved> {
        let connection = self.read(id)?;
        let (name, avatar_color, created_at) = connection
            .query_row(
                "SELECT name, avatar_color, created_at FROM learner WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .unwrap_or_else(|error| {
                eprintln!("[profiles] could not read learner {id}: {error}");
                None
            })?;
        let has_pin = read_pin_hash(&connection).is_some();
        Some(Saved { name, avatar_color, created_at, has_pin })
    }

    /// Learner `id`'s PIN as their file keeps it, hashed, to check one typed
    /// on the picker before their file is opened. `None` if they have none.
    pub fn pin_hash(&self, id: &str) -> Option<String> {
        read_pin_hash(&self.read(id)?)
    }

    fn read(&self, id: &str) -> Option<Connection> {
        Connection::open_with_flags(self.path(id), OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
    }

    /// A learner file nobody was ever saved in, for "Add a learner" to use
    /// again rather than leave another empty file behind. Never the main one.
    pub fn unused(&self) -> Option<String> {
        self.ids()
            .into_iter()
            .find(|id| id != MAIN && self.peek(id).is_none())
    }
}

/// The PIN hash in a learner file. A file this version has not opened yet
/// has no `pin_hash` column, and a learner in it has no PIN.
fn read_pin_hash(connection: &Connection) -> Option<String> {
    connection
        .query_row("SELECT pin_hash FROM learner WHERE id = 1", [], |row| {
            row.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten()
}

/// Ids are made here, but `profiles/active` and the window could hand back
/// anything; only these characters ever reach a path.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Refuses an id that is not one of this laptop's learners.
pub fn unknown() -> EllaError {
    EllaError::NotFound("That learner is not on this laptop.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ids_reach_a_path() {
        assert!(valid_id("main"));
        assert!(valid_id("learner-0a1b"));
        for bad in ["", "../ella", "a/b", "A", "x.sqlite3", &"a".repeat(65)] {
            assert!(!valid_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_last_learner_in_use_is_opened_next_time() {
        let directory = tempfile::tempdir().unwrap();
        let profiles = Profiles::open(directory.path());
        assert_eq!(profiles.active(), MAIN);
        assert_eq!(profiles.active_path(), directory.path().join("ella.sqlite3"));

        let id = profiles.fresh_id().unwrap();
        fs::write(profiles.path(&id), b"").unwrap();
        profiles.set_active(&id);
        assert_eq!(Profiles::open(directory.path()).active(), id);

        // A remembered learner whose file has gone falls back to main.
        fs::remove_file(profiles.path(&id)).unwrap();
        assert_eq!(Profiles::open(directory.path()).active(), MAIN);
    }

    /// A learner added by the version before PINs, whose file nothing has
    /// opened since the update, is still on the picker: with no PIN, until
    /// they next sign in and choose one.
    #[test]
    fn a_learner_file_from_before_pins_is_read_as_having_none() {
        let directory = tempfile::tempdir().unwrap();
        let profiles = Profiles::open(directory.path());
        let id = profiles.fresh_id().unwrap();
        let older = Connection::open(profiles.path(&id)).unwrap();
        older
            .execute_batch(
                "CREATE TABLE learner (id INTEGER PRIMARY KEY, name TEXT NOT NULL,
                   level_name TEXT NOT NULL, created_at TEXT NOT NULL, avatar_color TEXT);
                 INSERT INTO learner VALUES (1, 'Kabir', 'Morning Meadow', '2026-12-08', '#68B506');",
            )
            .unwrap();
        drop(older);
        assert_eq!(
            profiles.peek(&id),
            Some(Saved {
                name: "Kabir".into(),
                avatar_color: Some("#68B506".into()),
                created_at: "2026-12-08".into(),
                has_pin: false,
            })
        );
        assert_eq!(profiles.pin_hash(&id), None);

        let newer = Connection::open(profiles.path(&id)).unwrap();
        newer
            .execute_batch("ALTER TABLE learner ADD COLUMN pin_hash TEXT; UPDATE learner SET pin_hash = 'v1$s$h';")
            .unwrap();
        drop(newer);
        assert!(profiles.peek(&id).unwrap().has_pin);
        assert_eq!(profiles.pin_hash(&id).as_deref(), Some("v1$s$h"));
        assert_eq!(profiles.pin_hash("learner-nobody"), None);
    }
}
