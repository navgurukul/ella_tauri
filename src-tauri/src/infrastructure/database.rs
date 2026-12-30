use std::{collections::HashMap, path::Path, sync::Mutex};

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};

use crate::{
    curriculum::{self, Position},
    domain::{
        find_chore, DayActivity, FinishedTalk, Learner, LearnerProgress, LevelUp, Message, Session, SessionListItem,
        WinCondition,
    },
    error::{EllaError, EllaResult},
    islands::{CrossNow, IslandRow, KindTalks},
    vocab::{self, SpokenTurn},
    lesson::LessonCadence,
    progress::SkillProgress,
};

/// What a talk keeps about Ella's lesson as it starts: whether one was
/// waiting, and, on the lesson itself when it builds on talks that went well,
/// the skills she praises, by the labels the recap shows. `None` there for a
/// lesson on a stuck skill, and for every other talk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LessonMark {
    pub ready: bool,
    pub strengths: Option<Vec<String>>,
}

/// What a session carries for the curriculum, beside its topic and messages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionCurriculum {
    /// `placement` for the placement chat, `lesson` for Ella's lesson; `None`
    /// for every other talk.
    pub kind: Option<String>,
    /// The skill the talk quietly aims at, as a `skill_key`.
    pub target_skill: Option<String>,
    /// The assessment kept once the talk was judged, as JSON.
    pub assessment: Option<String>,
    /// The learner's level when the talk began, which its prompts are
    /// pitched at to the end, whatever another talk's assessment does
    /// meanwhile. `None` for talks from before it was kept.
    pub level_code: Option<String>,
    /// On Ella's lesson, what `LessonMark::strengths` kept as it started.
    pub lesson_strengths: Option<Vec<String>>,
    /// On a Word of the day talk, where it is (`words::WordTalk`), as JSON.
    pub word_talk: Option<String>,
    /// On a News talk, where it is (`news::NewsTalk`), as JSON.
    pub news_talk: Option<String>,
    /// On a Guess it talk, where it is (`guess::GuessTalk`), as JSON.
    pub guess_talk: Option<String>,
    /// On a Word chain talk, where it is (`chain::ChainTalk`), as JSON.
    pub chain_talk: Option<String>,
}

/// The learner's curriculum as an assessment's transaction sees it.
pub struct CurriculumReader<'a> {
    connection: &'a Connection,
}

impl CurriculumReader<'_> {
    /// Where the learner is; `None` until a placement or a finished step has
    /// put them somewhere.
    pub fn position(&self) -> EllaResult<Option<Position>> {
        read_position(self.connection)
    }

    /// Whether a placement chat has ever read a level for the learner.
    pub fn placed(&self) -> EllaResult<bool> {
        read_placed(self.connection)
    }

    /// How each of `keys` is going, in the same order; fresh for any never
    /// scored.
    pub fn skill_progress(&self, keys: &[String]) -> EllaResult<Vec<SkillProgress>> {
        read_skill_progress(self.connection, keys)
    }

    /// `Database::recent_targets`, as the transaction sees them.
    pub fn recent_targets(&self) -> EllaResult<Vec<String>> {
        read_recent_targets(self.connection)
    }

    /// `Database::lesson_cadence`, as the transaction sees it.
    pub fn lesson_cadence(&self, island_map: bool) -> EllaResult<LessonCadence> {
        read_lesson_cadence(self.connection, island_map)
    }

    /// `Database::placement_recheck_due`, as the transaction sees it.
    pub fn placement_recheck_due(&self, before: &str) -> EllaResult<bool> {
        read_placement_recheck_due(self.connection, before)
    }

    /// `Database::highest_step_at`, as the transaction sees it.
    pub fn highest_step_at(&self, level: &str) -> EllaResult<u8> {
        read_highest_step_at(self.connection, level)
    }
}

/// Everything one assessment writes, all at once.
pub struct AssessmentWrite {
    /// Only the skills the talk changed.
    pub skills: Vec<SkillProgress>,
    /// Where the learner now stands, when the talk placed or moved them.
    pub position: Option<Position>,
    /// A placement chat read a level, whether or not it moved them.
    pub placed: bool,
    /// What is kept on the session and answered from then on, as JSON.
    pub assessment: String,
    /// A successful talk, which Ella's lessons are counted by
    /// (`crate::lesson`): not a placement, long enough for notes, and scored.
    pub counted: bool,
}

pub struct Database {
    connection: Mutex<Connection>,
}

/// A word talk as [`Database::word_history`] reads it: its id, the day it
/// began, the level it was pitched at, and where it is (`sessions.word_talk`).
pub type KeptWordTalk = (String, String, Option<String>, String);

impl Database {
    pub fn open(path: &Path) -> EllaResult<Self> {
        let connection = Connection::open(path)?;
        let database = Self {
            connection: Mutex::new(connection),
        };
        database.migrate()?;
        Ok(database)
    }

    /// Keeps `kept` as a word talk's state, as an older build could have left it.
    #[cfg(test)]
    pub fn set_word_talk(&self, session_id: &str, kept: &str) -> EllaResult<()> {
        self.connection()?
            .execute("UPDATE sessions SET word_talk = ?2 WHERE id = ?1", params![session_id, kept])?;
        Ok(())
    }

    /// Makes closing a word or news talk fail, as a database that cannot be
    /// written would, for tests of what still works then.
    #[cfg(test)]
    pub fn refuse_closing_own_talks(&self) -> EllaResult<()> {
        self.connection()?.execute_batch(
            "CREATE TRIGGER refuse_closing_own_talks BEFORE UPDATE OF status ON sessions
             WHEN OLD.kind IN ('word', 'news') BEGIN SELECT RAISE(FAIL, 'the database cannot be written'); END;",
        )?;
        Ok(())
    }

    /// Moves the start of talk review sending `days` back, for tests of what
    /// a talk closed on a later day sends.
    #[cfg(test)]
    pub fn reviews_began_days_ago(&self, days: i64) -> EllaResult<()> {
        self.connection()?.execute(
            "UPDATE talk_reviews_since SET since = ?1",
            [(chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339()],
        )?;
        Ok(())
    }

    /// Moves a talk, and everything said in it, `days` back, for tests of
    /// what another day brings.
    /// Marks `island` crossed, as a talk that met its goals would.
    #[cfg(test)]
    pub fn island_crossed(&self, island: u32) -> EllaResult<()> {
        self.enter_island(island, 0)?;
        self.connection()?
            .execute("UPDATE islands SET crossed_at = ?1 WHERE island = ?2", params![chrono::Utc::now().to_rfc3339(), island])?;
        Ok(())
    }

    /// Keeps `content` as Ella's next line in the talk `session_id`, as if
    /// she had said it: for a test that needs a line the engine never says.
    #[cfg(test)]
    pub fn ella_said(&self, session_id: &str, content: &str) -> EllaResult<()> {
        self.connection()?.execute(
            "INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at)
             SELECT ?1, ?2, 'ella', ?3, COALESCE(MAX(turn_number), 0) + 1, ?4 FROM messages WHERE session_id = ?2",
            params![uuid::Uuid::new_v4().to_string(), session_id, content, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub fn backdate(&self, session_id: &str, days: i64) -> EllaResult<()> {
        let connection = self.connection()?;
        let shift = format!("-{days} days");
        connection.execute(
            "UPDATE sessions SET started_at = strftime('%Y-%m-%dT%H:%M:%fZ', started_at, ?2),
               completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', completed_at, ?2)
             WHERE id = ?1",
            params![session_id, shift],
        )?;
        connection.execute(
            "UPDATE messages SET created_at = strftime('%Y-%m-%dT%H:%M:%fZ', created_at, ?2)
             WHERE session_id = ?1",
            params![session_id, shift],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub fn in_memory() -> EllaResult<Self> {
        let database = Self {
            connection: Mutex::new(Connection::open_in_memory()?),
        };
        database.migrate()?;
        Ok(database)
    }

    fn connection(&self) -> EllaResult<std::sync::MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| EllaError::Database(rusqlite::Error::InvalidQuery))
    }

    fn migrate(&self) -> EllaResult<()> {
        let connection = self.connection()?;
        migrate_connection(&connection)
    }

    /// Points the database at another learner's file (`crate::profiles`),
    /// made and brought up to date first if need be. The file now left has its
    /// write-ahead log folded in on the way out, as on quit, so it is whole on
    /// its own. If the new file cannot be opened, nothing changes.
    pub fn reopen(&self, path: &Path) -> EllaResult<()> {
        let fresh = Connection::open(path)?;
        migrate_connection(&fresh)?;
        let mut connection = self.connection()?;
        if let Err(error) = connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            row.get::<_, i64>(0)
        }) {
            // Nothing is lost: the log is read back the next time it opens.
            eprintln!("[database] switching learner: could not fold the log in: {error}");
        }
        *connection = fresh;
        Ok(())
    }
}

/// Every table and column this release uses, made or added to `connection`'s
/// file as each release added them.
fn migrate_connection(connection: &Connection) -> EllaResult<()> {
    // `synchronous = FULL` syncs the write-ahead log on every commit, so a
    // saved turn survives the app crashing or being killed straight after.
    // It is already SQLite's default; it is spelled out so nobody trades
    // it away for speed without seeing what it buys. On a Mac a plain sync
    // can still sit in the drive's own cache, so a battery that dies or a
    // held power button could take the last few turns with it; `fullfsync`
    // makes each commit, and each checkpoint, wait until the drive has
    // them. That is one short wait per saved turn, and Windows and Linux
    // ignore both pragmas.
    //
    // The tables are v0.1.6's, statement for statement, so somebody who
    // goes back to that release finds a database it can still read and
    // write. Anything added since is added the same way `age` was.
    connection.execute_batch(
        "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA fullfsync = ON;
             PRAGMA checkpoint_fullfsync = ON;
             CREATE TABLE IF NOT EXISTS learner (
               id INTEGER PRIMARY KEY CHECK (id = 1),
               name TEXT NOT NULL,
               age INTEGER,
               level_name TEXT NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
               id TEXT PRIMARY KEY,
               topic_id TEXT NOT NULL,
               topic_label TEXT NOT NULL,
               status TEXT NOT NULL CHECK (status IN ('active', 'complete')),
               started_at TEXT NOT NULL,
               completed_at TEXT
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               speaker TEXT NOT NULL CHECK (speaker IN ('learner', 'ella')),
               content TEXT NOT NULL,
               turn_number INTEGER NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session_turn
               ON messages(session_id, turn_number, created_at);
",
    )?;
    rename_legacy_speaker(connection)?;
    add_learner_age(connection)?;
    widen_message_speaker(connection)?;
    add_chore_tables(connection)?;
    // Before `add_learner_profile`: the learner table it rebuilds is made
    // with those columns already in it.
    keep_one_learner(connection)?;
    add_learner_profile(connection)?;
    add_curriculum(connection)?;
    add_spoken_time(connection)?;
    add_lessons(connection)?;
    add_words(connection)?;
    add_news(connection)?;
    add_guess(connection)?;
    add_chain(connection)?;
    add_talk_reviews(connection)?;
    add_learner_pin(connection)?;
    add_islands(connection)?;
    add_quests(connection)?;
    add_lesson_steps(connection)?;
    add_pets(connection)?;
    add_streak_goals(connection)?;
    add_onboarding_answers(connection)?;
    Ok(())
}

impl Database {
    /// The learner saved on this laptop, if anybody has told Ella their name,
    /// and whether they are signed in. A log out keeps them here, with
    /// everything they did, for the next "Log in".
    pub fn learner(&self) -> EllaResult<Option<(Learner, bool)>> {
        let connection = self.connection()?;
        Ok(saved_learner(&connection)?)
    }

    /// The learner while they are signed in; `None` after a log out.
    pub fn signed_in_learner(&self) -> EllaResult<Option<Learner>> {
        Ok(self
            .learner()?
            .and_then(|(learner, signed_in)| signed_in.then_some(learner)))
    }

    /// Save what the name step collects and sign the learner in, in one
    /// transaction, and hand back the row as it now stands. `created_at`, the
    /// avatar colour and the PIN are left alone: they belong to the learner,
    /// not to onboarding. Somebody signed out who goes through "Let's start"
    /// again is the same learner, so their history stays theirs; but one with
    /// a PIN is refused, with nothing written, because only their PIN signs
    /// them in.
    pub fn save_learner(
        &self,
        name: &str,
        age: Option<u8>,
        level_name: &str,
        now: &str,
    ) -> EllaResult<Learner> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let saved = transaction.execute(
            "INSERT INTO learner(id, name, age, level_name, created_at)
             VALUES(1, ?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               age = COALESCE(excluded.age, learner.age),
               level_name = excluded.level_name,
               signed_out = 0
             WHERE learner.signed_out = 0 OR learner.pin_hash IS NULL",
            params![name, age, level_name, now],
        )?;
        if saved == 0 {
            return Err(EllaError::Conflict("Log in with your PIN first.".into()));
        }
        let (learner, _) = saved_learner(&transaction)?.ok_or_else(|| {
            EllaError::NotFound("The learner could not be read back after saving.".into())
        })?;
        transaction.commit()?;
        Ok(learner)
    }

    /// Sign the saved learner back in, exactly as they were. `None`, with
    /// nothing written, on a laptop where nobody has been saved.
    pub fn sign_in(&self) -> EllaResult<Option<Learner>> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute("UPDATE learner SET signed_out = 0 WHERE id = 1", [])?;
        let learner = saved_learner(&transaction)?.map(|(learner, _)| learner);
        transaction.commit()?;
        Ok(learner)
    }

    /// Log out, and nothing more. The learner row, their sessions, messages,
    /// chore progress and avatar colour all stay exactly where they are.
    pub fn sign_out(&self) -> EllaResult<()> {
        self.connection()?
            .execute("UPDATE learner SET signed_out = 1 WHERE id = 1", [])?;
        Ok(())
    }

    /// What the learner answered in Ella's introduction.
    pub fn onboarding_answers(&self) -> EllaResult<crate::onboarding_intro::OnboardingAnswers> {
        let connection = self.connection()?;
        let answers = connection
            .query_row(
                "SELECT mother_tongue, practice_time, daily_minutes FROM learner WHERE id = 1",
                [],
                |row| {
                    Ok(crate::onboarding_intro::OnboardingAnswers {
                        mother_tongue: row.get(0)?,
                        practice_time: row.get(1)?,
                        daily_minutes: row.get(2)?,
                    })
                },
            )
            .optional()?;
        Ok(answers.unwrap_or_default())
    }

    /// Keeps one answer, or with `None` drops it, as `onboarding_intro::answer`
    /// names its column. Only while signed in: false, with nothing written,
    /// otherwise.
    pub fn keep_onboarding_answer(&self, column: &str, value: Option<&str>) -> EllaResult<bool> {
        let sql = match column {
            "mother_tongue" => "UPDATE learner SET mother_tongue = ?1 WHERE id = 1 AND signed_out = 0",
            "practice_time" => "UPDATE learner SET practice_time = ?1 WHERE id = 1 AND signed_out = 0",
            "daily_minutes" => "UPDATE learner SET daily_minutes = CAST(?1 AS INTEGER) WHERE id = 1 AND signed_out = 0",
            _ => return Err(EllaError::Validation("Ella does not ask that.".into())),
        };
        Ok(self.connection()?.execute(sql, params![value])? > 0)
    }

    /// Store the avatar colour and hand back the learner with it. Only while
    /// signed in: `None`, with nothing written, if the learner logged out
    /// first, so a colour picked just before a log out cannot land after it.
    pub fn save_avatar_color(&self, color: &str) -> EllaResult<Option<Learner>> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE learner SET avatar_color = ?1 WHERE id = 1 AND signed_out = 0",
            params![color],
        )?;
        let learner = if changed == 0 {
            None
        } else {
            saved_learner(&transaction)?.map(|(learner, _)| learner)
        };
        transaction.commit()?;
        Ok(learner)
    }

    /// The learner's PIN as `crate::pin` hashed it, for checking one typed.
    /// `None` when nobody is saved, or the learner has not chosen one yet.
    pub fn pin_hash(&self) -> EllaResult<Option<String>> {
        Ok(self
            .connection()?
            .query_row("SELECT pin_hash FROM learner WHERE id = 1", [], |row| row.get(0))
            .optional()?
            .flatten())
    }

    /// Keep a new PIN, already hashed, and hand back the learner with it.
    /// Only while signed in: `None`, with nothing written, otherwise.
    pub fn save_pin_hash(&self, hash: &str) -> EllaResult<Option<Learner>> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let changed = transaction.execute(
            "UPDATE learner SET pin_hash = ?1 WHERE id = 1 AND signed_out = 0",
            params![hash],
        )?;
        let learner = if changed == 0 {
            None
        } else {
            saved_learner(&transaction)?.map(|(learner, _)| learner)
        };
        transaction.commit()?;
        Ok(learner)
    }

    /// A new talk and its opening line. `kind` is `placement` for the
    /// placement chat and `None` otherwise; `target_skill` is the skill the
    /// talk quietly aims at, and `level_code` the level it is pitched at.
    pub fn create_session(
        &self,
        session: &Session,
        opening: &Message,
        kind: Option<&str>,
        target_skill: Option<&str>,
        level_code: Option<&str>,
        lesson: &LessonMark,
    ) -> EllaResult<()> {
        let strengths = lesson
            .strengths
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| EllaError::Engine(error.to_string()))?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO sessions(
               id, topic_id, topic_label, status, started_at, kind, target_skill, level_code,
               lesson_ready, lesson_strengths
             )
             VALUES(?1, ?2, ?3, 'active', ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                session.id,
                session.topic_id,
                session.topic_label,
                session.started_at,
                kind,
                target_skill,
                level_code,
                lesson.ready,
                strengths
            ],
        )?;
        insert_message(&transaction, &session.id, opening)?;
        transaction.commit()?;
        Ok(())
    }

    /// Where the learner is in the curriculum; `None` until a placement or a
    /// finished step has put them somewhere, or on a laptop nobody has used.
    pub fn position(&self) -> EllaResult<Option<Position>> {
        let connection = self.connection()?;
        read_position(&connection)
    }

    /// Whether a placement chat has ever read a level for the learner.
    pub fn placed(&self) -> EllaResult<bool> {
        let connection = self.connection()?;
        read_placed(&connection)
    }

    /// How each of `keys` is going, in the same order; fresh for any never
    /// scored.
    pub fn skill_progress(&self, keys: &[String]) -> EllaResult<Vec<SkillProgress>> {
        let connection = self.connection()?;
        read_skill_progress(&connection, keys)
    }

    /// The skills the newest talks aimed at, newest first: the last few are
    /// held back so one skill is not picked talk after talk.
    pub fn recent_targets(&self) -> EllaResult<Vec<String>> {
        let connection = self.connection()?;
        read_recent_targets(&connection)
    }

    /// Where the learner is between Ella's lessons: see `LessonCadence`.
    /// `island_map`: whether the island map is switched on, which starts the
    /// count afresh on Andaman.
    pub fn lesson_cadence(&self, island_map: bool) -> EllaResult<LessonCadence> {
        let connection = self.connection()?;
        read_lesson_cadence(&connection, island_map)
    }

    /// Whether the learner owes the level check against the cut-off `before`
    /// (`crate::placement_recheck`), as Ella Mobile's `placementRecheckDue`
    /// asks: a placement chat they answered in read their level by then, and
    /// no check has answered that cut-off since. A learner who skipped the
    /// placement, or whose chat heard too little to read a level, owes none.
    pub fn placement_recheck_due(&self, before: &str) -> EllaResult<bool> {
        let connection = self.connection()?;
        read_placement_recheck_due(&connection, before)
    }

    /// The ids of a talk's answers the learner said aloud: every answer with
    /// a spoken time. Typed answers have none.
    pub fn spoken_answer_ids(&self, session_id: &str) -> EllaResult<std::collections::HashSet<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT id FROM messages
             WHERE session_id = ?1 AND speaker = 'learner' AND spoken_ms IS NOT NULL",
        )?;
        let ids = statement
            .query_map([session_id], |row| row.get(0))?
            .collect::<Result<std::collections::HashSet<String>, _>>()?;
        Ok(ids)
    }

    /// The highest step the learner has reached on `level`, as Ella Mobile's
    /// `highestStepAt` reads it: where any talk left them on it, or where a
    /// level check found them on it before moving them. 1 when never.
    pub fn highest_step_at(&self, level: &str) -> EllaResult<u8> {
        let connection = self.connection()?;
        read_highest_step_at(&connection, level)
    }

    /// Ella's judgement of each answer in a lesson, by the answer's message
    /// id: whether it used the lesson's skill well. An answer she has not
    /// judged, and every answer outside a lesson, is left out.
    pub fn lesson_judgements(&self, session_id: &str) -> EllaResult<HashMap<String, bool>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT id, skill_used FROM messages
             WHERE session_id = ?1 AND skill_used IS NOT NULL",
        )?;
        let judged = statement
            .query_map([session_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<HashMap<String, bool>, _>>()?;
        Ok(judged)
    }

    /// Every skill a talk the learner spoke in has aimed at, each once: what
    /// they have practised, whether or not it showed. A talk opened and left
    /// without a word practised nothing.
    pub fn aimed_skills(&self) -> EllaResult<Vec<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT DISTINCT target_skill FROM sessions
             WHERE target_skill IS NOT NULL
               AND EXISTS (SELECT 1 FROM messages
                           WHERE messages.session_id = sessions.id
                             AND messages.speaker = 'learner')
             ORDER BY target_skill",
        )?;
        let aimed = statement
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(aimed)
    }

    pub fn session_curriculum(&self, session_id: &str) -> EllaResult<SessionCurriculum> {
        self.connection()?
            .query_row(
                "SELECT kind, target_skill, assessment, level_code, lesson_strengths, word_talk, news_talk,
                        guess_talk, chain_talk
                 FROM sessions WHERE id = ?1",
                [session_id],
                |row| {
                    let strengths: Option<String> = row.get(4)?;
                    Ok(SessionCurriculum {
                        kind: row.get(0)?,
                        target_skill: row.get(1)?,
                        assessment: row.get(2)?,
                        level_code: row.get(3)?,
                        lesson_strengths: strengths.as_deref().map(labels),
                        word_talk: row.get(5)?,
                        news_talk: row.get(6)?,
                        guess_talk: row.get(7)?,
                        chain_talk: row.get(8)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EllaError::NotFound("That conversation could not be found.".into()))
    }

    /// Keeps a finished talk's assessment, and everything it changed, in one
    /// transaction. `decide` works out what to write from the learner's
    /// curriculum as the transaction sees it, so nothing another talk wrote a
    /// moment ago is written over.
    ///
    /// A talk that already has an assessment keeps it: nothing is written and
    /// the kept one comes back, so a talk counts once however often it is
    /// asked about.
    pub fn commit_assessment(
        &self,
        session_id: &str,
        decide: impl FnOnce(&CurriculumReader<'_>) -> EllaResult<AssessmentWrite>,
    ) -> EllaResult<String> {
        self.commit_assessment_then(session_id, decide, |_| Ok(None))
    }

    /// `commit_assessment`, then, in the same transaction and with everything
    /// it wrote in place, `keep`: the skill the talk keeps for the lesson Ella
    /// has ready now that it has counted (`lesson::skill_to_keep`), if any.
    pub fn commit_assessment_then(
        &self,
        session_id: &str,
        decide: impl FnOnce(&CurriculumReader<'_>) -> EllaResult<AssessmentWrite>,
        keep: impl FnOnce(&CurriculumReader<'_>) -> EllaResult<Option<String>>,
    ) -> EllaResult<String> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let kept: Option<String> = transaction
            .query_row(
                "SELECT assessment FROM sessions WHERE id = ?1",
                [session_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| EllaError::NotFound("That conversation could not be found.".into()))?;
        if let Some(kept) = kept {
            return Ok(kept);
        }
        let write = decide(&CurriculumReader {
            connection: &transaction,
        })?;
        for skill in &write.skills {
            transaction.execute(
                "INSERT INTO skill_mastery(skill, mastery, sightings, topics, misses, last_seen)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(skill) DO UPDATE SET
                   mastery = excluded.mastery,
                   sightings = excluded.sightings,
                   topics = excluded.topics,
                   misses = excluded.misses,
                   last_seen = excluded.last_seen",
                params![
                    skill.skill,
                    skill.mastery,
                    skill.sightings,
                    serde_json::to_string(&skill.topics)
                        .map_err(|error| EllaError::Engine(error.to_string()))?,
                    skill.misses,
                    skill.last_seen
                ],
            )?;
        }
        if write.placed {
            transaction.execute("UPDATE learner SET placed = 1 WHERE id = 1", [])?;
        }
        if let Some(position) = &write.position {
            // `level_name` is v0.1.6's own column; it follows the level so
            // that release still shows the right one.
            transaction.execute(
                "UPDATE learner SET level_code = ?1, step = ?2, level_name = ?3 WHERE id = 1",
                params![
                    position.level,
                    position.step,
                    curriculum::level_name(&position.level)
                ],
            )?;
        }
        transaction.execute(
            "UPDATE sessions SET assessment = ?2, counted = ?3 WHERE id = ?1",
            params![session_id, write.assessment, write.counted],
        )?;
        let kept = keep(&CurriculumReader {
            connection: &transaction,
        })?;
        transaction.execute(
            "UPDATE sessions SET lesson_skill = ?2 WHERE id = ?1",
            params![session_id, kept],
        )?;
        transaction.commit()?;
        Ok(write.assessment)
    }

    /// Puts `finished` in place of the assessment kept on a talk, if what is
    /// kept is still `kept`: the recap's fixes, filled in once the model has
    /// looked, after the rest of the assessment was committed. Nothing it
    /// changes is counted anywhere else. False when something else changed
    /// the kept assessment first, which then stands.
    pub fn finish_assessment(&self, session_id: &str, kept: &str, finished: &str) -> EllaResult<bool> {
        let changed = self.connection()?.execute(
            "UPDATE sessions SET assessment = ?3 WHERE id = ?1 AND assessment = ?2",
            params![session_id, kept, finished],
        )?;
        Ok(changed == 1)
    }

    pub fn session(&self, id: &str) -> EllaResult<Session> {
        let connection = self.connection()?;
        let mut session = connection
            .query_row(
                "SELECT id, topic_id, topic_label, status, started_at, completed_at
                 FROM sessions WHERE id = ?1",
                [id],
                |row| {
                    Ok(Session {
                        id: row.get(0)?,
                        topic_id: row.get(1)?,
                        topic_label: row.get(2)?,
                        status: row.get(3)?,
                        started_at: row.get(4)?,
                        completed_at: row.get(5)?,
                        messages: Vec::new(),
                        word: None,
                        news: None,
                        guess: None,
                        chain: None,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| EllaError::NotFound("That conversation could not be found.".into()))?;

        let mut statement = connection.prepare(
            "SELECT id, speaker, content, turn_number, created_at
             FROM messages WHERE session_id = ?1 ORDER BY turn_number ASC, created_at ASC",
        )?;
        session.messages = statement
            .query_map([id], |row| {
                let speaker: String = row.get(1)?;
                Ok(Message {
                    id: row.get(0)?,
                    speaker: crate::domain::Speaker::from_db(&speaker),
                    content: row.get(2)?,
                    turn: row.get::<_, u32>(3)?,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(session)
    }

    pub fn recent_sessions(&self, limit: u32) -> EllaResult<Vec<SessionListItem>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT s.id, s.topic_id, s.topic_label, s.status, s.started_at, COUNT(m.id)
             FROM sessions s LEFT JOIN messages m ON m.session_id = s.id
             GROUP BY s.id ORDER BY s.started_at DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| {
            Ok(SessionListItem {
                id: row.get(0)?,
                topic_id: row.get(1)?,
                topic_label: row.get(2)?,
                status: row.get(3)?,
                started_at: row.get(4)?,
                message_count: row.get(5)?,
            })
        })?;
        let sessions = rows.collect::<Result<Vec<_>, _>>()?;
        Ok(sessions)
    }

    /// The topics of the latest talks the learner spoke in, each once, newest
    /// first, and at most `limit` of them: what Home moves to the back of its
    /// topics (`topics::offered`). A placement chat is not a topic, and a talk
    /// opened and left without an answer was not talked about. A chore's talk
    /// keeps its chore's id here, which is no topic's. A Word of the day,
    /// News talk or Guess it talk is left out altogether, so playing it never
    /// changes the topics Home offers.
    pub fn recent_topics(&self, limit: u32) -> EllaResult<Vec<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT topic_id FROM sessions s
             WHERE topic_id != 'placement' AND COALESCE(kind, '') NOT IN ('word', 'news', 'guess', 'chain')
               AND EXISTS (
                 SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
               )
             GROUP BY topic_id
             ORDER BY MAX(julianday(started_at)) DESC, MAX(rowid) DESC
             LIMIT ?1",
        )?;
        let topics = statement
            .query_map([limit], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(topics)
    }

    /// Lifetime figures over every session on the laptop, not just the five
    /// on the home screen: the streak and the badges are computed from these,
    /// and a list that stopped at five made both shrink the more the learner
    /// talked. Every session is the one learner's.
    ///
    /// An answer is a `learner` message, not a button's (Guess it's Yes and
    /// No, and the thing written down: `mark_button_turn`). Days are the
    /// laptop's own calendar: timestamps are stored in UTC, and `'localtime'`
    /// moves each one onto the local day the learner said it on. A talk is counted on the day of its
    /// first answer only, so one that runs past midnight is not two talks.
    ///
    /// A Word of the day talk counts for the streak and its answers, as on the
    /// phone, and nothing else: it is no talk here, finished or not, so it
    /// earns no talk's badge. So do a News talk and a game of Guess it.
    pub fn progress(&self) -> EllaResult<LearnerProgress> {
        let connection = self.connection()?;
        let mut day_statement = connection.prepare(
            "WITH answers AS (
               SELECT session_id, created_at, spoken_ms FROM messages WHERE speaker = 'learner' AND button = 0
             ),
             answer_days AS (
               SELECT date(created_at, 'localtime') AS day, COUNT(*) AS answers,
                      COALESCE(SUM(spoken_ms), 0) AS spoken_ms
               FROM answers GROUP BY 1
             ),
             talk_days AS (
               SELECT day, COUNT(*) AS talks FROM (
                 SELECT date(MIN(julianday(created_at)), 'localtime') AS day
                 FROM answers
                 WHERE session_id NOT IN (SELECT id FROM sessions WHERE kind IN ('word', 'news', 'guess', 'chain'))
                 GROUP BY session_id
               ) GROUP BY day
             )
             SELECT a.day, COALESCE(t.talks, 0), a.answers, a.spoken_ms
             FROM answer_days a LEFT JOIN talk_days t ON t.day = a.day
             WHERE a.day IS NOT NULL
             ORDER BY a.day DESC",
        )?;
        let days = day_statement
            .query_map([], |row| {
                Ok(DayActivity {
                    day: row.get(0)?,
                    talks: row.get(1)?,
                    answers: row.get(2)?,
                    spoken_ms: row.get::<_, i64>(3)?.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let (answers, spoken_answers, spoken_ms) = connection.query_row(
            "SELECT COUNT(*), COUNT(spoken_ms), COALESCE(SUM(spoken_ms), 0)
             FROM messages WHERE speaker = 'learner' AND button = 0",
            [],
            |row| Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?, row.get::<_, i64>(2)?)),
        )?;

        // XP, from every answer said aloud (`crate::xp`). "Today" is the
        // laptop's own day, as the streak's is.
        let mut xp_statement = connection.prepare(
            "SELECT spoken_ms, content,
                    date(created_at, 'localtime') = date('now', 'localtime')
             FROM messages WHERE speaker = 'learner' AND spoken_ms IS NOT NULL",
        )?;
        let spoken = xp_statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?.max(0) as u64,
                    row.get::<_, String>(1)?,
                    // A time SQLite cannot read has no day: not today.
                    row.get::<_, Option<bool>>(2)?.unwrap_or(false),
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let xp = crate::xp::tally(
            spoken
                .iter()
                .map(|(ms, text, today)| (Some(*ms), text.as_str(), *today)),
        );

        // A finished talk is a completed session the learner said something
        // in. One that closed before they answered — a placement talk that
        // never heard them — earns nothing. Each is dated by the day it
        // ended; a completed session with no end time, which no release
        // writes, by its last message.
        let mut finished_statement = connection.prepare(
            "WITH finished AS (
               SELECT s.rowid AS position, s.topic_id, s.chore_id,
                      COALESCE(s.completed_at,
                               (SELECT MAX(m.created_at) FROM messages m WHERE m.session_id = s.id))
                        AS ended_at,
                      l.current, l.agreed
               FROM sessions s LEFT JOIN ledger_state l ON l.session_id = s.id
               WHERE s.status = 'complete' AND COALESCE(s.kind, '') NOT IN ('word', 'news', 'guess', 'chain')
                 AND EXISTS (
                   SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
                 )
             )
             SELECT topic_id, chore_id, date(ended_at, 'localtime'), current, agreed
             FROM finished ORDER BY julianday(ended_at), position",
        )?;
        // A goal met is read off the talk's ledger rather than stored, so
        // every goal met before the recap existed counts as well: the
        // character agreed to a figure at or past the target.
        let mut chores_met = Vec::new();
        let talks = finished_statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<i32>>(3)?,
                    row.get::<_, Option<bool>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(topic_id, chore_id, day, current, agreed)| {
                let goal_met = agreed == Some(true)
                    && chore_id.as_deref().and_then(find_chore).is_some_and(|chore| {
                        match (chore.win, current) {
                            (WinCondition::Ledger(spec), Some(current)) => spec.reached_target(current),
                            _ => false,
                        }
                    });
                if goal_met {
                    chores_met.extend(chore_id);
                }
                FinishedTalk { topic_id, day: day.unwrap_or_default(), goal_met }
            })
            .collect::<Vec<_>>();
        let talks_finished = talks.len() as u32;
        let mut finished_topics = talks.iter().map(|talk| talk.topic_id.clone()).collect::<Vec<_>>();
        finished_topics.sort();
        finished_topics.dedup();
        chores_met.sort();
        chores_met.dedup();

        // The level badges' history: each placement, and each talk that
        // finished a level, by the standing its kept assessment left them on.
        let mut level_statement = connection.prepare(
            "SELECT assessment,
                    date(COALESCE(completed_at, started_at), 'localtime')
             FROM sessions WHERE assessment IS NOT NULL
             ORDER BY julianday(COALESCE(completed_at, started_at)), rowid",
        )?;
        let level_ups = level_statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter_map(|(assessment, day)| level_up_of(&assessment, day?))
            .collect();

        Ok(LearnerProgress {
            days,
            talks_finished,
            answers,
            finished_topics,
            chores_met,
            talks,
            spoken_ms: spoken_ms.max(0) as u64,
            spoken_answers,
            xp,
            level_ups,
        })
    }

    /// How far the learner is with Quick practice since the last lesson they
    /// took (`crate::lesson_steps`): the skills whose step they answered, and
    /// whether a lesson on `skill`, the waiting lesson's, has been begun
    /// since. One begun on another skill and left is no reason to hide the
    /// step before this one: when the lesson moves to another skill before it
    /// is taken, the new skill's step is theirs to do.
    pub fn lesson_step_state(&self, skill: &str) -> EllaResult<crate::lesson_steps::StepState> {
        let connection = self.connection()?;
        let last: i64 = connection.query_row(LAST_LESSON, [], |row| row.get(0))?;
        let mut statement = connection.prepare("SELECT skill FROM lesson_steps WHERE after_seq = ?1")?;
        let written = statement
            .query_map([last], |row| row.get::<_, String>(0))?
            .collect::<Result<_, _>>()?;
        let begun: bool = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM sessions WHERE rowid > ?1 AND kind = 'lesson' AND target_skill = ?2)",
            params![last, skill],
            |row| row.get(0),
        )?;
        Ok(crate::lesson_steps::StepState { begun, written })
    }

    /// Keeps the learner's `answers`, as JSON, to the written step before a
    /// lesson on `skill`, once for each lesson: false when that skill's was
    /// kept already since the last lesson they took, and then nothing is
    /// added.
    pub fn keep_lesson_step(&self, skill: &str, answers: &str, kept_at: &str) -> EllaResult<bool> {
        let connection = self.connection()?;
        let added = connection.execute(
            &format!(
                "INSERT OR IGNORE INTO lesson_steps (after_seq, skill, answers, kept_at)
                 SELECT ({LAST_LESSON}), ?1, ?2, ?3"
            ),
            params![skill, answers, kept_at],
        )?;
        Ok(added == 1)
    }

    /// The islands the learner has stepped onto (`crate::islands`), in the
    /// order of their ids.
    pub fn islands(&self) -> EllaResult<Vec<IslandRow>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT island, entered_seq, entered_words, crossed_at IS NOT NULL, stats, laps
             FROM islands ORDER BY island",
        )?;
        let rows = statement
            .query_map([], |row| {
                Ok(IslandRow {
                    island: row.get(0)?,
                    entered_seq: row.get(1)?,
                    entered_words: row.get(2)?,
                    crossed: row.get(3)?,
                    stats: row.get(4)?,
                    laps: row.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Steps the learner onto `island` from here on, with `words` theirs now;
    /// nothing when they already have.
    pub fn enter_island(&self, island: u32, words: u32) -> EllaResult<()> {
        let connection = self.connection()?;
        insert_island(&connection, island, words, None)
    }

    /// The learner's talks since the talk whose rowid is `seq`, by kind, for
    /// the island they are on (`crate::islands::KindTalks`). A talk is spoken
    /// in once they answered in it, typed or aloud. With `finished_only`, only
    /// those finished.
    pub fn talks_since(&self, seq: i64, finished_only: bool) -> EllaResult<Vec<KindTalks>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT kind, SUM(answers > 0), SUM(counted), COALESCE(SUM(ms), 0)
             FROM (SELECT COALESCE(s.kind, 'talk') AS kind, s.counted AS counted,
                     (SELECT COUNT(*) FROM messages m
                      WHERE m.session_id = s.id AND m.speaker = 'learner') AS answers,
                     (SELECT SUM(m.spoken_ms) FROM messages m
                      WHERE m.session_id = s.id AND m.speaker = 'learner') AS ms
                   FROM sessions s
                   WHERE s.rowid > ?1 AND (?2 = 0 OR s.status = 'complete'))
             GROUP BY kind",
        )?;
        let rows = statement
            .query_map(params![seq, finished_only], |row| {
                Ok(KindTalks {
                    kind: row.get(0)?,
                    spoken: row.get(1)?,
                    counted: row.get(2)?,
                    listening_ms: row.get::<_, i64>(3)?.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The quests kept for `day` (`crate::quests`), as JSON, and when all of
    /// them were first seen done; `None` before the day's were chosen.
    pub fn day_quests(&self, day: &str) -> EllaResult<Option<(String, Option<String>)>> {
        let connection = self.connection()?;
        Ok(connection
            .query_row("SELECT quests, done_at FROM daily_quests WHERE day = ?1", [day], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?)
    }

    /// Keeps `quests`, as JSON, as the quests for `day`, unless the day has
    /// its quests already: what is kept for the day either way, and when all
    /// of them were first seen done.
    pub fn keep_day_quests(&self, day: &str, quests: &str, chosen_at: &str) -> EllaResult<(String, Option<String>)> {
        let connection = self.connection()?;
        connection.execute(
            "INSERT OR IGNORE INTO daily_quests (day, quests, chosen_at) VALUES (?1, ?2, ?3)",
            params![day, quests, chosen_at],
        )?;
        Ok(connection.query_row("SELECT quests, done_at FROM daily_quests WHERE day = ?1", [day], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?)
    }

    /// Keeps that all of `day`'s quests were seen done `at`, the first time.
    pub fn quests_done(&self, day: &str, at: &str) -> EllaResult<()> {
        self.connection()?.execute(
            "UPDATE daily_quests SET done_at = ?2 WHERE day = ?1 AND done_at IS NULL",
            params![day, at],
        )?;
        Ok(())
    }

    /// Whether the learner said anything in the talk `session_id`; false for
    /// no such talk.
    pub fn spoke_in(&self, session_id: &str) -> EllaResult<bool> {
        let connection = self.connection()?;
        Ok(connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM messages WHERE session_id = ?1 AND speaker = 'learner')",
            [session_id],
            |row| row.get(0),
        )?)
    }

    /// The talks the learner spoke in that began on `day`, the laptop's own,
    /// each by its id and the kind it is kept as, in the order they began.
    /// What the day's quests count (`crate::quests::have_of`), as Mobile's
    /// `talksToday` counts them: a talk counts once the learner has said
    /// something in it.
    pub fn day_talks(&self, day: &str) -> EllaResult<Vec<(String, crate::quests::DayTalk)>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT s.id, s.kind FROM sessions s
             WHERE date(s.started_at, 'localtime') = ?1
               AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner')
             ORDER BY s.rowid",
        )?;
        let talks = statement
            .query_map([day], |row| Ok((row.get(0)?, crate::quests::DayTalk { kind: row.get(1)? })))?
            .collect::<Result<_, _>>()?;
        Ok(talks)
    }

    /// The talks the learner finished on `day`, the laptop's own, by when
    /// they ended, as Mobile's talk end counts a day's talks: each that has a
    /// learner's answer in it, by its id and kind, in the order they ended.
    /// A talk left open is not among them, wherever it began.
    pub fn ended_talks(&self, day: &str) -> EllaResult<Vec<(String, crate::quests::DayTalk)>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT s.id, s.kind FROM sessions s
             WHERE s.completed_at IS NOT NULL AND date(s.completed_at, 'localtime') = ?1
               AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner')
             ORDER BY julianday(s.completed_at), s.rowid",
        )?;
        let talks = statement
            .query_map([day], |row| Ok((row.get(0)?, crate::quests::DayTalk { kind: row.get(1)? })))?
            .collect::<Result<_, _>>()?;
        Ok(talks)
    }

    /// The XP the learner earned on `day`, the laptop's own, as `progress`
    /// works out today's (`crate::xp::tally`): what that day's answers added
    /// to the total, leaving out answers in the talks `except`.
    pub fn xp_on(&self, day: &str, except: &[&str]) -> EllaResult<u32> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT m.session_id, m.spoken_ms, m.content, date(m.created_at, 'localtime') = ?1
             FROM messages m
             WHERE m.speaker = 'learner' AND m.spoken_ms IS NOT NULL
               AND date(m.created_at, 'localtime') <= ?1",
        )?;
        let spoken = statement
            .query_map([day], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?.max(0) as u64,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<bool>>(3)?.unwrap_or(false),
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let spoken = spoken.iter().filter(|(session, ..)| !except.contains(&session.as_str()));
        let xp = crate::xp::tally(spoken.map(|(_, ms, text, on_day)| (Some(*ms), text.as_str(), *on_day)));
        Ok(u32::try_from(xp.today).unwrap_or(u32::MAX))
    }

    /// Keeps `shells` earned for `reason` and `of` (`crate::quests`), once:
    /// false when they were kept already, and then nothing is added.
    pub fn keep_shells(&self, reason: &str, of: &str, shells: u32, at: &str) -> EllaResult<bool> {
        let added = self.connection()?.execute(
            "INSERT OR IGNORE INTO shells (reason, ref, shells, earned_at) VALUES (?1, ?2, ?3, ?4)",
            params![reason, of, shells, at],
        )?;
        Ok(added == 1)
    }

    /// The shells kept for `reason` and `of`; `None` before any were.
    pub fn kept_shells(&self, reason: &str, of: &str) -> EllaResult<Option<u32>> {
        let connection = self.connection()?;
        Ok(connection
            .query_row("SELECT shells FROM shells WHERE reason = ?1 AND ref = ?2", params![reason, of], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// When the shells for `reason` and `of` were kept; `None` before they were.
    pub fn shells_kept_at(&self, reason: &str, of: &str) -> EllaResult<Option<chrono::DateTime<chrono::Utc>>> {
        let at: Option<String> = self
            .connection()?
            .query_row(
                "SELECT earned_at FROM shells WHERE reason = ?1 AND ref = ?2",
                params![reason, of],
                |row| row.get(0),
            )
            .optional()?;
        at.as_deref().map(utc_at).transpose()
    }

    /// The shells earned and spent, all told: what the learner has, less the
    /// shells they start with (`crate::pets::shells_of`).
    pub fn shells_kept(&self) -> EllaResult<i64> {
        Ok(self.connection()?.query_row("SELECT COALESCE(SUM(shells), 0) FROM shells", [], |row| row.get(0))?)
    }

    /// Keeps `shells` the end of the talk `session_id` earned for `reason`
    /// and `of` (`crate::pets::earnings`), once: false when they were kept
    /// already, by this talk or anything else, and then nothing is added.
    pub fn keep_talk_shells(&self, session_id: &str, reason: &str, of: &str, shells: u32, at: &str) -> EllaResult<bool> {
        let added = self.connection()?.execute(
            "INSERT OR IGNORE INTO shells (reason, ref, shells, earned_at, session_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![reason, of, shells, at, session_id],
        )?;
        Ok(added == 1)
    }

    /// What the end of the talk `session_id` earned, in shells, as kept: by
    /// reason, what it was for, and how many, in the order kept.
    pub fn talk_shells(&self, session_id: &str) -> EllaResult<Vec<(String, String, u32)>> {
        let connection = self.connection()?;
        let mut statement =
            connection.prepare("SELECT reason, ref, shells FROM shells WHERE session_id = ?1 ORDER BY rowid")?;
        let rows = statement
            .query_map([session_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// The goal kept last for the run that began on `run_start`
    /// (`YYYY-MM-DD`), in days, 0 being "Not now" (`crate::streak_goals`);
    /// `None` for a run with none.
    pub fn streak_goal(&self, run_start: &str) -> EllaResult<Option<u32>> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT days FROM streak_goals WHERE run_start = ?1 ORDER BY seq DESC LIMIT 1",
                [run_start],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Every goal kept for the run that began on `run_start`, in days, 0
    /// being "Not now", whichever is in force (`crate::streak_goals::goals_reached`).
    pub fn streak_goals_of(&self, run_start: &str) -> EllaResult<Vec<u32>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare("SELECT days FROM streak_goals WHERE run_start = ?1 ORDER BY days")?;
        let goals = statement.query_map([run_start], |row| row.get(0))?.collect::<Result<_, _>>()?;
        Ok(goals)
    }

    /// Keeps the goal of `days` for the run that began on `run_start`, set
    /// `at`: the goal in force from now, kept again or not.
    pub fn keep_streak_goal(&self, run_start: &str, days: u32, at: &str) -> EllaResult<()> {
        self.connection()?.execute(
            "INSERT INTO streak_goals (run_start, days, set_at, seq)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(seq), 0) + 1 FROM streak_goals))
             ON CONFLICT (run_start, days) DO UPDATE SET
               set_at = excluded.set_at,
               seq = (SELECT COALESCE(MAX(seq), 0) + 1 FROM streak_goals)",
            params![run_start, days, at],
        )?;
        Ok(())
    }

    /// The things the learner has bought, by id (`crate::pets::BOUGHT_REASON`).
    pub fn bought(&self) -> EllaResult<std::collections::HashSet<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare("SELECT ref FROM shells WHERE reason = ?1")?;
        let rows = statement
            .query_map([crate::pets::BOUGHT_REASON], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Whether the talk `session_id` was a successful one, as its assessment
    /// kept it: what Ella's lessons are counted by.
    pub fn session_counted(&self, session_id: &str) -> EllaResult<bool> {
        let counted: Option<bool> = self.connection()?.query_row(
            "SELECT counted FROM sessions WHERE id = ?1",
            [session_id],
            |row| row.get(0),
        )?;
        Ok(counted.unwrap_or(false))
    }

    /// The learner's pet as kept (`crate::pets::KeptPet`); `None` before
    /// they choose one. Days are the laptop's own.
    pub fn pet(&self) -> EllaResult<Option<crate::pets::KeptPet>> {
        let connection = self.connection()?;
        let Some((animal, wears)) = connection
            .query_row("SELECT animal, wears FROM pet WHERE only = 1", [], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .optional()?
        else {
            return Ok(None);
        };
        let mut statement =
            connection.prepare("SELECT animal, met_at, left_at FROM pet_friends ORDER BY met_at, rowid")?;
        let met: Vec<(String, String, Option<String>)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let mut friends = Vec::with_capacity(met.len());
        let mut away = Vec::new();
        for (friend, met_at, left_at) in met {
            let at = utc_at(&met_at)?;
            if let Some(left_at) = left_at.filter(|_| friend != animal) {
                away.push(crate::pets::Left { animal: friend.clone(), at: utc_at(&left_at)? });
            }
            friends.push(crate::pets::Met { animal: friend, at, on: local_day(at) });
        }
        let mut statement = connection.prepare("SELECT level, step, at FROM pet_growth ORDER BY at, session_id")?;
        let grown: Vec<(String, u8, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let mut growth = Vec::with_capacity(grown.len());
        for (level, step, at) in grown {
            let at = utc_at(&at)?;
            growth.push(crate::pets::Growth { at, on: local_day(at), step: crate::curriculum::Position::new(&level, step) });
        }
        let wears = serde_json::from_str::<std::collections::BTreeMap<String, serde_json::Value>>(&wears)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(slot, id)| id.as_str().map(|id| (slot, id.to_owned())))
            .collect();
        Ok(Some(crate::pets::KeptPet { animal, wears, friends, away, growth }))
    }

    /// Keeps `animal` as the learner's first friend, met `at`: false, keeping
    /// nothing, when they have one already.
    pub fn choose_pet(&self, animal: &str, at: &str) -> EllaResult<bool> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if transaction.execute("INSERT OR IGNORE INTO pet (only, animal) VALUES (1, ?1)", [animal])? != 1 {
            return Ok(false);
        }
        transaction.execute(
            "INSERT OR IGNORE INTO pet_friends (animal, met_at) VALUES (?1, ?2)",
            params![animal, at],
        )?;
        transaction.commit()?;
        Ok(true)
    }

    /// Meets `animal` `at`, unless the learner has met it before; and, but
    /// for `meet_only`, makes it the friend with them, the one with them
    /// until now leaving their side then.
    pub fn switch_pet(&self, animal: &str, meet_only: bool, at: &str) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(
            "INSERT OR IGNORE INTO pet_friends (animal, met_at) VALUES (?1, ?2)",
            params![animal, at],
        )?;
        if !meet_only {
            transaction.execute(
                "UPDATE pet_friends SET left_at = ?2
                 WHERE animal = (SELECT animal FROM pet WHERE only = 1) AND animal <> ?1",
                params![animal, at],
            )?;
            transaction.execute("UPDATE pet_friends SET left_at = NULL WHERE animal = ?1", [animal])?;
            transaction.execute("UPDATE pet SET animal = ?1 WHERE only = 1", [animal])?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Keeps what the learner's pet wears, slot by slot, and with `spend` the
    /// shells `item` cost them, bought `at`, all at once (`crate::pets::buy`).
    /// A thing is bought once: bought again, nothing more is spent.
    pub fn dress_pet(
        &self,
        wears: &std::collections::BTreeMap<String, String>,
        bought: Option<(&str, u32)>,
        at: &str,
    ) -> EllaResult<()> {
        let wears = serde_json::to_string(wears)
            .map_err(|error| EllaError::Conflict(format!("could not keep what the pet wears: {error}")))?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some((item, price)) = bought {
            transaction.execute(
                "INSERT OR IGNORE INTO shells (reason, ref, shells, earned_at) VALUES (?1, ?2, ?3, ?4)",
                params![crate::pets::BOUGHT_REASON, item, -i64::from(price), at],
            )?;
        }
        transaction.execute("UPDATE pet SET wears = ?1 WHERE only = 1", [wears])?;
        transaction.commit()?;
        Ok(())
    }

    /// Keeps that the talk `session_id` grew the learner's pet `at`, by
    /// finishing the step `finished`, once: false, keeping nothing, when it
    /// already did, and for a learner with no pet.
    pub fn pet_grew(&self, session_id: &str, finished: &crate::curriculum::Position, at: &str) -> EllaResult<bool> {
        let added = self.connection()?.execute(
            "INSERT OR IGNORE INTO pet_growth (session_id, level, step, at)
             SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM pet)",
            params![session_id, finished.level, finished.step, at],
        )?;
        Ok(added == 1)
    }

    /// How the talk `session_id` grew the learner's pet, as kept: the step
    /// it finished, and its place among every growing in the order
    /// [`Self::pet`] reads them, from 1. `None` for a talk that grew none.
    pub fn talk_growth(&self, session_id: &str) -> EllaResult<Option<(crate::curriculum::Position, usize)>> {
        let row = self
            .connection()?
            .query_row(
                "SELECT g.level, g.step,
                        (SELECT COUNT(*) FROM pet_growth o
                         WHERE o.at < g.at OR (o.at = g.at AND o.session_id <= g.session_id))
                 FROM pet_growth g WHERE g.session_id = ?1",
                [session_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, u8>(1)?, row.get::<_, i64>(2)?)),
            )
            .optional()?;
        Ok(row.map(|(level, step, place)| {
            (crate::curriculum::Position::new(&level, step), usize::try_from(place).unwrap_or(0))
        }))
    }

    /// The shells kept up to and with the last the talk `session_id` kept:
    /// what the learner had once its end had paid them. `None` for a talk
    /// that kept none.
    pub fn shells_kept_through(&self, session_id: &str) -> EllaResult<Option<i64>> {
        Ok(self.connection()?.query_row(
            "SELECT SUM(shells) FROM shells
             WHERE rowid <= (SELECT MAX(rowid) FROM shells WHERE session_id = ?1)",
            [session_id],
            |row| row.get(0),
        )?)
    }

    /// Keeps the crossing talk `session_id` made (`crate::islands::crossing`),
    /// all at once: the island crossed, or on Andaman a lap finished and the
    /// next begun, the next island stepped onto, and the crossing kept with
    /// the talk. False, keeping nothing, when it was already crossed, or the
    /// lap already finished: the crossing was another talk's.
    pub fn cross_island(&self, session_id: &str, cross: &CrossNow) -> EllaResult<bool> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = chrono::Utc::now().to_rfc3339();
        let stats = serde_json::to_string(&cross.crossing.stats)
            .map_err(|error| EllaError::Conflict(format!("could not keep the crossing: {error}")))?;
        let changed = if cross.andaman {
            // A lap is finished by a finished talk begun on it, once.
            transaction.execute(
                "UPDATE islands
                 SET crossed_at = COALESCE(crossed_at, ?1),
                     stats = COALESCE(stats, ?2),
                     laps = laps + 1,
                     entered_seq = (SELECT rowid FROM sessions WHERE id = ?6),
                     entered_words = ?3
                 WHERE island = ?4 AND laps = ?5
                   AND EXISTS (SELECT 1 FROM sessions WHERE id = ?6 AND status = 'complete'
                               AND rowid > islands.entered_seq)",
                params![now, stats, cross.yours, cross.island, cross.laps, session_id],
            )?
        } else {
            transaction.execute(
                "UPDATE islands SET crossed_at = ?1, stats = ?2 WHERE island = ?3 AND crossed_at IS NULL",
                params![now, stats, cross.island],
            )?
        };
        if changed != 1 {
            return Ok(false);
        }
        if let Some(next) = cross.next {
            insert_island(&transaction, next, cross.yours, Some(session_id))?;
        }
        transaction.execute(
            "INSERT OR IGNORE INTO island_crossings(session_id, island, lap, stats, crossed_at)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![session_id, cross.island, cross.crossing.lap, stats, now],
        )?;
        transaction.commit()?;
        Ok(true)
    }

    /// The crossing talk `session_id` made, if any: the island's id, the lap
    /// on Andaman, and what it took as JSON.
    pub fn island_crossing(&self, session_id: &str) -> EllaResult<Option<(u32, Option<u32>, String)>> {
        let connection = self.connection()?;
        Ok(connection
            .query_row(
                "SELECT island, lap, stats FROM island_crossings WHERE session_id = ?1",
                [session_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?)
    }

    /// Talks done, as Ella Mobile's `talksDone` counts them for My words:
    /// completed sessions the learner said something in, the placement aside.
    /// Word of the day talks count, unlike the badges' finished talks.
    pub fn talks_done(&self) -> EllaResult<u32> {
        let connection = self.connection()?;
        Ok(connection.query_row(
            "SELECT COUNT(*) FROM sessions s
             WHERE s.status = 'complete' AND s.topic_id <> 'placement'
               AND COALESCE(s.kind, '') <> 'placement'
               AND EXISTS (
                 SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
               )",
            [],
            |row| row.get(0),
        )?)
    }

    /// Every answer the learner said aloud, oldest first, with what counting
    /// their words needs (`crate::vocab`): the talk and its topic, Ella's
    /// line just before it, and a Word of the day talk's word. Every Word of
    /// the day talk counts under one topic, `vocab::WORD_TOPIC`. Typed answers
    /// have no spoken time, and are left out. For "How you speak", each also
    /// has the hour it was said in on the laptop's clock (timestamps are kept
    /// in UTC), and how long the mic listened for it.
    pub fn spoken_turns(&self) -> EllaResult<Vec<SpokenTurn>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT m.session_id, s.topic_id, s.kind, s.word_talk, m.content,
                    (SELECT e.content FROM messages e
                     WHERE e.session_id = m.session_id AND e.speaker = 'ella'
                       AND e.turn_number < m.turn_number
                     ORDER BY e.turn_number DESC, e.created_at DESC LIMIT 1),
                    CAST(strftime('%H', m.created_at, 'localtime') AS INTEGER),
                    m.spoken_ms
             FROM messages m JOIN sessions s ON s.id = m.session_id
             WHERE m.speaker = 'learner' AND m.spoken_ms IS NOT NULL
             ORDER BY julianday(s.started_at), s.rowid, m.turn_number, m.created_at",
        )?;
        let turns = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(session, topic, kind, word_talk, text, before, hour, ms)| {
                let word = (kind.as_deref() == Some("word"))
                    .then(|| word_talk.as_deref().and_then(crate::words::read_word_talk))
                    .flatten();
                SpokenTurn {
                    session,
                    topic: if kind.as_deref() == Some("word") { vocab::WORD_TOPIC.into() } else { topic },
                    text,
                    hour: hour.and_then(|hour| u8::try_from(hour).ok()).filter(|hour| *hour < 24),
                    ms: ms.and_then(|ms| u64::try_from(ms).ok()),
                    before,
                    target: word.map(|talk| talk.word),
                }
            })
            .collect();
        Ok(turns)
    }

    /// One exchange. `spoken_ms` is how long the learner's answer lasted when
    /// they said it aloud, and `None` when they typed it. `skill_used` is, in
    /// a lesson, Ella's judgement of the answer: whether it used the lesson's
    /// skill well; `None` everywhere else, and where she gave none.
    pub fn persist_turn(
        &self,
        session_id: &str,
        learner: &Message,
        ella: &Message,
        spoken_ms: Option<u64>,
        skill_used: Option<bool>,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        insert_message(&transaction, session_id, learner)?;
        insert_message(&transaction, session_id, ella)?;
        if let Some(spoken_ms) = spoken_ms {
            transaction.execute(
                "UPDATE messages SET spoken_ms = ?2 WHERE id = ?1",
                params![learner.id, spoken_ms as i64],
            )?;
        }
        if let Some(used) = skill_used {
            transaction.execute(
                "UPDATE messages SET skill_used = ?2 WHERE id = ?1",
                params![learner.id, used],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// A Word of the day talk and its opening line: a session of kind `word`,
    /// pitched at `level_code`, with where it is (`word_talk`). It aims at no
    /// skill and goes past no lesson.
    pub fn create_word_session(
        &self,
        session: &Session,
        opening: &Message,
        level_code: &str,
        word_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO sessions(id, topic_id, topic_label, status, started_at, kind, level_code, word_talk)
             VALUES(?1, ?2, ?3, 'active', ?4, 'word', ?5, ?6)",
            params![
                session.id,
                session.topic_id,
                session.topic_label,
                session.started_at,
                level_code,
                word_talk
            ],
        )?;
        insert_message(&transaction, &session.id, opening)?;
        transaction.commit()?;
        Ok(())
    }

    /// One exchange of a Word of the day talk, and where the talk is after it,
    /// together: a turn saved without its state would ask the same question
    /// again.
    pub fn persist_word_turn(
        &self,
        session_id: &str,
        learner: &Message,
        ella: &Message,
        spoken_ms: Option<u64>,
        word_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        insert_message(&transaction, session_id, learner)?;
        insert_message(&transaction, session_id, ella)?;
        if let Some(spoken_ms) = spoken_ms {
            transaction.execute(
                "UPDATE messages SET spoken_ms = ?2 WHERE id = ?1",
                params![learner.id, spoken_ms as i64],
            )?;
        }
        transaction.execute(
            "UPDATE sessions SET word_talk = ?2 WHERE id = ?1",
            params![session_id, word_talk],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// What the learner's Word of the day talks from before `today` (the
    /// laptop's own `YYYY-MM-DD`) kept, oldest first: those they spoke in,
    /// for `words::plan_word`. A talk is dated by the day it began.
    pub fn words_before(&self, today: &str) -> EllaResult<Vec<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT word_talk FROM sessions s
             WHERE kind = 'word' AND word_talk IS NOT NULL
               AND date(started_at, 'localtime') < ?1
               AND EXISTS (
                 SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
               )
             ORDER BY julianday(started_at), rowid",
        )?;
        let kept = statement
            .query_map([today], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(kept)
    }

    /// Every word talk the learner spoke in, `(id, day, kept)`, oldest first,
    /// today's too: what `word_cards` reads which words come back, and when,
    /// from. A talk is dated by the laptop's own day it began on.
    pub fn word_history(&self) -> EllaResult<Vec<KeptWordTalk>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT id, date(started_at, 'localtime'), level_code, word_talk FROM sessions s
             WHERE kind = 'word' AND word_talk IS NOT NULL
               AND EXISTS (
                 SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
               )
             ORDER BY julianday(started_at), rowid",
        )?;
        let kept = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
            .collect::<Result<Vec<KeptWordTalk>, _>>()?;
        Ok(kept)
    }

    /// Whether the learner has played Word of the day on `today`: a word talk
    /// begun that day that they spoke in.
    pub fn word_played_on(&self, today: &str) -> EllaResult<bool> {
        Ok(self.connection()?.query_row(
            "SELECT EXISTS (
               SELECT 1 FROM sessions s
               WHERE kind = 'word' AND date(started_at, 'localtime') = ?1
                 AND EXISTS (
                   SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
                 )
             )",
            [today],
            |row| row.get(0),
        )?)
    }

    /// A News talk and its opening line: a session of kind `news`, pitched at
    /// `level_code`, with where it is (`news_talk`). Like a word talk, it aims
    /// at no skill and goes past no lesson.
    pub fn create_news_session(
        &self,
        session: &Session,
        opening: &Message,
        level_code: &str,
        news_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO sessions(id, topic_id, topic_label, status, started_at, kind, level_code, news_talk)
             VALUES(?1, ?2, ?3, 'active', ?4, 'news', ?5, ?6)",
            params![
                session.id,
                session.topic_id,
                session.topic_label,
                session.started_at,
                level_code,
                news_talk
            ],
        )?;
        insert_message(&transaction, &session.id, opening)?;
        transaction.commit()?;
        Ok(())
    }

    /// One exchange of a News talk, and where the talk is after it, together.
    pub fn persist_news_turn(
        &self,
        session_id: &str,
        learner: &Message,
        ella: &Message,
        spoken_ms: Option<u64>,
        news_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        insert_message(&transaction, session_id, learner)?;
        insert_message(&transaction, session_id, ella)?;
        if let Some(spoken_ms) = spoken_ms {
            transaction.execute(
                "UPDATE messages SET spoken_ms = ?2 WHERE id = ?1",
                params![learner.id, spoken_ms as i64],
            )?;
        }
        transaction.execute(
            "UPDATE sessions SET news_talk = ?2 WHERE id = ?1",
            params![session_id, news_talk],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The days of the stories the learner has talked about in a News talk,
    /// `YYYY-MM-DD`: one of Ella's own, with no day, is left out.
    pub fn news_days_talked(&self) -> EllaResult<std::collections::HashSet<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT news_talk FROM sessions s
             WHERE kind = 'news' AND news_talk IS NOT NULL
               AND EXISTS (
                 SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
               )",
        )?;
        let kept = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(kept
            .iter()
            .filter_map(|kept| crate::news::read_news_talk(kept))
            .map(|talk| talk.day)
            .filter(|day| !day.is_empty())
            .collect())
    }

    /// A Guess it talk, its opening line and where it is (`guess_talk`), at
    /// `level_code`. Like a word talk, it aims at no skill.
    pub fn create_guess_session(
        &self,
        session: &Session,
        opening: &Message,
        level_code: &str,
        guess_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO sessions(id, topic_id, topic_label, status, started_at, kind, level_code, guess_talk)
             VALUES(?1, ?2, ?3, 'active', ?4, 'guess', ?5, ?6)",
            params![session.id, session.topic_id, session.topic_label, session.started_at, level_code, guess_talk],
        )?;
        insert_message(&transaction, &session.id, opening)?;
        transaction.commit()?;
        Ok(())
    }

    /// One exchange of a Guess it talk, and where the talk is after it,
    /// together; a button's move has Ella's line alone (`learner` `None`).
    pub fn persist_guess_turn(
        &self,
        session_id: &str,
        learner: Option<&Message>,
        ella: &Message,
        spoken_ms: Option<u64>,
        guess_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        if let Some(learner) = learner {
            insert_message(&transaction, session_id, learner)?;
            if let Some(spoken_ms) = spoken_ms {
                transaction.execute(
                    "UPDATE messages SET spoken_ms = ?2 WHERE id = ?1",
                    params![learner.id, spoken_ms as i64],
                )?;
            }
        }
        insert_message(&transaction, session_id, ella)?;
        transaction.execute(
            "UPDATE sessions SET guess_talk = ?2 WHERE id = ?1",
            params![session_id, guess_talk],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Marks the learner turn `message_id` as a button's, not their words.
    pub fn mark_button_turn(&self, message_id: &str) -> EllaResult<()> {
        self.connection()?.execute("UPDATE messages SET button = 1 WHERE id = ?1", params![message_id])?;
        Ok(())
    }

    /// The learner turns in `session_id` that were buttons' (`mark_button_turn`).
    pub fn button_turns(&self, session_id: &str) -> EllaResult<std::collections::HashSet<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare("SELECT id FROM messages WHERE session_id = ?1 AND button = 1")?;
        let ids = statement.query_map(params![session_id], |row| row.get::<_, String>(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// A Word chain talk, its opening line and where it is (`chain_talk`), at
    /// `level_code`. Like a word talk, it aims at no skill.
    pub fn create_chain_session(
        &self,
        session: &Session,
        opening: &Message,
        level_code: &str,
        chain_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO sessions(id, topic_id, topic_label, status, started_at, kind, level_code, chain_talk)
             VALUES(?1, ?2, ?3, 'active', ?4, 'chain', ?5, ?6)",
            params![session.id, session.topic_id, session.topic_label, session.started_at, level_code, chain_talk],
        )?;
        insert_message(&transaction, &session.id, opening)?;
        transaction.commit()?;
        Ok(())
    }

    /// One exchange of a Word chain talk, and where the talk is after it,
    /// together; a move with no word of the learner's has Ella's line alone
    /// (`learner` `None`).
    pub fn persist_chain_turn(
        &self,
        session_id: &str,
        learner: Option<&Message>,
        ella: &Message,
        spoken_ms: Option<u64>,
        chain_talk: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        if let Some(learner) = learner {
            insert_message(&transaction, session_id, learner)?;
            if let Some(spoken_ms) = spoken_ms {
                transaction.execute(
                    "UPDATE messages SET spoken_ms = ?2 WHERE id = ?1",
                    params![learner.id, spoken_ms as i64],
                )?;
            }
        }
        insert_message(&transaction, session_id, ella)?;
        transaction.execute(
            "UPDATE sessions SET chain_talk = ?2 WHERE id = ?1",
            params![session_id, chain_talk],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// How many Guess it talks the learner has had, which picks the general
    /// scene a new one plays.
    pub fn guess_talks(&self) -> EllaResult<u32> {
        Ok(self
            .connection()?
            .query_row("SELECT COUNT(*) FROM sessions WHERE kind = 'guess'", [], |row| row.get(0))?)
    }

    /// Whether the learner has talked about the news on `today`: a news talk
    /// begun that day that they spoke in.
    pub fn news_played_on(&self, today: &str) -> EllaResult<bool> {
        Ok(self.connection()?.query_row(
            "SELECT EXISTS (
               SELECT 1 FROM sessions s
               WHERE kind = 'news' AND date(started_at, 'localtime') = ?1
                 AND EXISTS (
                   SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner'
                 )
             )",
            [today],
            |row| row.get(0),
        )?)
    }

    /// A chore session: the same row as a free conversation plus the chore and
    /// character it belongs to, and — for ledger chores — the opening figure.
    #[allow(clippy::too_many_arguments)]
    pub fn create_chore_session(
        &self,
        session: &Session,
        opening: &Message,
        chore_id: &str,
        character_id: &str,
        ledger_opening: Option<i32>,
        level_code: &str,
        now: &str,
        lesson_ready: bool,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO sessions(
               id, topic_id, topic_label, status, started_at, chore_id, character_id, level_code,
               lesson_ready
             )
             VALUES(?1, ?2, ?3, 'active', ?4, ?5, ?6, ?7, ?8)",
            params![
                session.id,
                session.topic_id,
                session.topic_label,
                session.started_at,
                chore_id,
                character_id,
                level_code,
                lesson_ready
            ],
        )?;
        if let Some(current) = ledger_opening {
            transaction.execute(
                "INSERT INTO ledger_state(session_id, current, agreed, updated_at)
                 VALUES(?1, ?2, 0, ?3)",
                params![session.id, current, now],
            )?;
        }
        insert_message(&transaction, &session.id, opening)?;
        transaction.execute(
            "INSERT INTO chore_progress(chore_id, attempts) VALUES(?1, 1)
             ON CONFLICT(chore_id) DO UPDATE SET attempts = attempts + 1",
            params![chore_id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// `(chore_id, character_id)` for a session, or `None` for a free topic.
    pub fn session_chore(&self, session_id: &str) -> EllaResult<Option<(String, String)>> {
        let connection = self.connection()?;
        let row = connection
            .query_row(
                "SELECT chore_id, character_id FROM sessions WHERE id = ?1",
                params![session_id],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .optional()?;
        Ok(match row {
            Some((Some(chore), Some(character))) => Some((chore, character)),
            _ => None,
        })
    }

    /// Where each finished talk of a chore left its ledger: the figure, and
    /// whether the character agreed to it.
    pub fn finished_ledgers(&self, chore_id: &str) -> EllaResult<Vec<(i32, bool)>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT l.current, l.agreed FROM ledger_state l JOIN sessions s ON s.id = l.session_id
             WHERE s.chore_id = ?1 AND s.status = 'complete'",
        )?;
        let ledgers = statement
            .query_map(params![chore_id], |row| Ok((row.get::<_, i32>(0)?, row.get::<_, i64>(1)? != 0)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ledgers)
    }

    pub fn ledger_state(&self, session_id: &str) -> EllaResult<Option<(i32, bool)>> {
        let connection = self.connection()?;
        let row = connection
            .query_row(
                "SELECT current, agreed FROM ledger_state WHERE session_id = ?1",
                params![session_id],
                |row| Ok((row.get::<_, i32>(0)?, row.get::<_, i32>(1)? != 0)),
            )
            .optional()?;
        Ok(row)
    }

    pub fn save_ledger_state(
        &self,
        session_id: &str,
        current: i32,
        agreed: bool,
        now: &str,
    ) -> EllaResult<()> {
        self.connection()?.execute(
            "UPDATE ledger_state SET current = ?2, agreed = ?3, updated_at = ?4
             WHERE session_id = ?1",
            params![session_id, current, i32::from(agreed), now],
        )?;
        Ok(())
    }

    /// Written by the grader after a session ends; `passed` also stamps the
    /// chore as cleared. A failed attempt still keeps its observations.
    pub fn record_outcome(
        &self,
        session_id: &str,
        chore_id: &str,
        outcome: &str,
        best: Option<&str>,
        now: &str,
    ) -> EllaResult<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute(
            "UPDATE sessions SET outcome = ?2 WHERE id = ?1",
            params![session_id, outcome],
        )?;
        if outcome == "passed" {
            transaction.execute(
                "UPDATE chore_progress SET passed_at = COALESCE(passed_at, ?2), best = ?3
                 WHERE chore_id = ?1",
                params![chore_id, now, best],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Finished talks still to send for review, oldest first, at most
    /// `limit`: those never sent, and those whose assessment changed since
    /// they were. Only talks finished since this laptop first had review
    /// sending (`talk_reviews_since`): nothing from before leaves it. A word
    /// or news talk, or a game of Guess it, nobody answered in, closed on a
    /// later day (`finish_own_talks_before`) or ended at once, has nothing to
    /// review and is never sent. A game of Word chain is sent only once it
    /// turned to support (`safety::in_support` over Ella's lines): its words
    /// were judged as they came, so it is the help Ella gave that a reviewer
    /// reads it for.
    pub fn talks_to_review(&self, limit: u32) -> EllaResult<Vec<String>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT s.id, COALESCE(s.kind, '') = 'chain'
               FROM sessions s
               JOIN talk_reviews_since since ON since.id = 1
               LEFT JOIN talk_reviews sent ON sent.session_id = s.id
              WHERE s.status = 'complete'
                AND s.completed_at >= since.since
                AND (sent.session_id IS NULL OR sent.assessment IS NOT s.assessment)
                AND (
                  COALESCE(s.kind, '') NOT IN ('word', 'news', 'guess', 'chain')
                  OR EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner')
                )
              ORDER BY s.completed_at",
        )?;
        let found = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        // The games that never turned to support are left out before the
        // limit, so they never hold up the talks after them.
        let mut said = connection.prepare(
            "SELECT content FROM messages WHERE session_id = ?1 AND speaker = 'ella' ORDER BY rowid",
        )?;
        let mut ids = Vec::new();
        for (id, chain) in found {
            if ids.len() as u32 >= limit {
                break;
            }
            if chain {
                let lines = said
                    .query_map([&id], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
                if !super::safety::in_support(&lines) {
                    continue;
                }
            }
            ids.push(id);
        }
        Ok(ids)
    }

    /// That a talk was sent for review, with the assessment it had then.
    pub fn talk_reviewed(&self, session_id: &str, assessment: Option<&str>, at: &str) -> EllaResult<()> {
        self.connection()?.execute(
            "INSERT INTO talk_reviews(session_id, assessment, sent_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(session_id) DO UPDATE SET assessment = excluded.assessment, sent_at = excluded.sent_at",
            params![session_id, assessment, at],
        )?;
        Ok(())
    }

    /// Closes every word or news talk, or game of Guess it, still open that began before `today`,
    /// as of its last line, and says how many it closed. One closed this way
    /// ended when it was last spoken in: a talk from before talk reviews
    /// began is never sent for one. A talk nobody answered in, a card opened
    /// and backed out of, closes too, so Continue never opens an earlier
    /// day's word or story: it counts for nothing, as it never did, and is
    /// never sent for review (`talks_to_review`).
    pub fn finish_own_talks_before(&self, today: &str) -> EllaResult<usize> {
        Ok(self.connection()?.execute(
            "UPDATE sessions SET status = 'complete', completed_at = COALESCE((
               SELECT m.created_at FROM messages m WHERE m.session_id = sessions.id
               ORDER BY julianday(m.created_at) DESC, m.rowid DESC LIMIT 1
             ), started_at)
             WHERE kind IN ('word', 'news', 'guess', 'chain') AND status = 'active' AND date(started_at, 'localtime') < ?1",
            params![today],
        )?)
    }

    pub fn complete_session(&self, id: &str, completed_at: &str) -> EllaResult<()> {
        let changed = self.connection()?.execute(
            "UPDATE sessions SET status = 'complete', completed_at = ?2 WHERE id = ?1",
            params![id, completed_at],
        )?;
        if changed == 0 {
            return Err(EllaError::NotFound(
                "That conversation could not be found.".into(),
            ));
        }
        Ok(())
    }

    /// Fold the write-ahead log back into `ella.sqlite3` and empty it.
    ///
    /// Every commit is already safe in `ella.sqlite3-wal`. While the app runs,
    /// SQLite folds the log in by itself only once it passes about 1000 pages
    /// (some 4 MB), so the newest talks can live only in the log, and a young
    /// database can be almost empty beside it. The app exits without closing
    /// this connection, so SQLite's own fold-in on close never happens either.
    /// Doing it on quit means `ella.sqlite3` alone is the learner's whole
    /// history, which is what somebody copying it to another laptop expects.
    /// Harmless to repeat: a second call finds nothing to move.
    pub fn checkpoint(&self) -> EllaResult<()> {
        let connection = self.connection()?;
        let busy = connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            row.get::<_, i64>(0)
        })?;
        if busy != 0 {
            return Err(EllaError::Conflict(
                "The database was still in use, so its write-ahead log was not folded in.".into(),
            ));
        }
        Ok(())
    }
}

/// The one learner row and whether it is signed in. Shared by the reads and
/// by the writes that hand the row back from inside their own transaction.
fn saved_learner(connection: &Connection) -> rusqlite::Result<Option<(Learner, bool)>> {
    connection
        .query_row(
            "SELECT name, age, level_name, created_at, avatar_color, pin_hash IS NOT NULL,
                    signed_out = 0
             FROM learner WHERE id = 1",
            [],
            |row| Ok((learner_from_row(row)?, row.get::<_, bool>(6)?)),
        )
        .optional()
}

fn read_position(connection: &Connection) -> EllaResult<Option<Position>> {
    let row = connection
        .query_row(
            "SELECT level_code, step FROM learner WHERE id = 1",
            [],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<i64>>(1)?)),
        )
        .optional()?;
    Ok(row.and_then(|(code, step)| {
        code.map(|level| Position {
            level,
            step: step.unwrap_or(1).clamp(1, i64::from(u8::MAX)) as u8,
        })
    }))
}

fn read_placed(connection: &Connection) -> EllaResult<bool> {
    Ok(connection
        .query_row("SELECT placed FROM learner WHERE id = 1", [], |row| row.get::<_, bool>(0))
        .optional()?
        .unwrap_or(false))
}

fn read_skill_progress(connection: &Connection, keys: &[String]) -> EllaResult<Vec<SkillProgress>> {
    let mut statement = connection.prepare(
        "SELECT mastery, sightings, topics, misses, last_seen FROM skill_mastery WHERE skill = ?1",
    )?;
    keys.iter()
        .map(|key| {
            let found = statement
                .query_row([key], |row| {
                    Ok(SkillProgress {
                        skill: key.clone(),
                        mastery: row.get(0)?,
                        sightings: row.get(1)?,
                        // Written by `commit_assessment` alone; anything
                        // unreadable counts as no topics rather than failing.
                        topics: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
                        misses: row.get(3)?,
                        last_seen: row.get(4)?,
                    })
                })
                .optional()?;
            Ok(found.unwrap_or_else(|| SkillProgress::fresh(key)))
        })
        .collect()
}

fn learner_from_row(row: &Row<'_>) -> rusqlite::Result<Learner> {
    Ok(Learner {
        name: row.get(0)?,
        age: row.get(1)?,
        level_name: row.get(2)?,
        created_at: row.get(3)?,
        avatar_color: row.get(4)?,
        has_pin: row.get(5)?,
    })
}

/// Steps the learner onto `island`, as `Database::enter_island` does: from
/// the talk `after` that crossed the island before it, so a talk begun since
/// counts on this one; else from their latest talk.
fn insert_island(connection: &Connection, island: u32, words: u32, after: Option<&str>) -> EllaResult<()> {
    connection.execute(
        "INSERT OR IGNORE INTO islands(island, entered_seq, entered_words, entered_at)
         VALUES(?1, COALESCE((SELECT rowid FROM sessions WHERE id = ?4),
                             (SELECT COALESCE(MAX(rowid), 0) FROM sessions)), ?2, ?3)",
        params![island, words, chrono::Utc::now().to_rfc3339(), after],
    )?;
    Ok(())
}

/// A time kept as RFC 3339, in UTC.
fn utc_at(text: &str) -> EllaResult<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(text)
        .map(|at| at.with_timezone(&chrono::Utc))
        .map_err(|error| EllaError::Conflict(format!("could not read a kept time: {error}")))
}

/// The laptop's own day of `at`, `YYYY-MM-DD`.
fn local_day(at: chrono::DateTime<chrono::Utc>) -> String {
    at.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()
}

fn has_column(connection: &Connection, table: &str, column: &str) -> EllaResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
        params![table, column],
        |row| row.get(0),
    )?)
}

fn has_table(connection: &Connection, table: &str) -> EllaResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        params![table],
        |row| row.get(0),
    )?)
}

/// Whether the learner table still carries the `CHECK (id = 1)` that every
/// release has made it with, which is what keeps the laptop to one learner.
fn learner_is_pinned(connection: &Connection) -> EllaResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM sqlite_master
           WHERE type = 'table' AND name = 'learner'
             AND replace(sql, ' ', '') LIKE '%CHECK(id=1)%'
         )",
        [],
        |row| row.get(0),
    )?)
}

/// Databases written before the Zoe -> Ella rename store `speaker = 'zoe'` and
/// carry a CHECK constraint that rejects `'ella'`. SQLite cannot alter a CHECK
/// in place, so rebuild the table once and copy the rows across.
fn rename_legacy_speaker(connection: &Connection) -> EllaResult<()> {
    let legacy: bool = connection.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM sqlite_master
           WHERE type = 'table' AND name = 'messages' AND sql LIKE '%''zoe''%'
         )",
        [],
        |row| row.get(0),
    )?;
    if !legacy {
        return Ok(());
    }
    connection.execute_batch(
        "PRAGMA foreign_keys = OFF;
         BEGIN IMMEDIATE;
         CREATE TABLE messages_migrated (
           id TEXT PRIMARY KEY,
           session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           speaker TEXT NOT NULL CHECK (speaker IN ('learner', 'ella')),
           content TEXT NOT NULL,
           turn_number INTEGER NOT NULL,
           created_at TEXT NOT NULL
         );
         INSERT INTO messages_migrated(id, session_id, speaker, content, turn_number, created_at)
           SELECT id, session_id,
                  CASE speaker WHEN 'zoe' THEN 'ella' ELSE speaker END,
                  content, turn_number, created_at
           FROM messages;
         DROP TABLE messages;
         ALTER TABLE messages_migrated RENAME TO messages;
         CREATE INDEX IF NOT EXISTS idx_messages_session_turn
           ON messages(session_id, turn_number, created_at);
         COMMIT;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

/// `age` arrived with the v6 onboarding flow; older databases predate the column.
fn add_learner_age(connection: &Connection) -> EllaResult<()> {
    let present: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('learner') WHERE name = 'age')",
        [],
        |row| row.get(0),
    )?;
    if !present {
        connection.execute_batch("ALTER TABLE learner ADD COLUMN age INTEGER;")?;
    }
    Ok(())
}

fn insert_message(
    transaction: &Transaction<'_>,
    session_id: &str,
    message: &Message,
) -> EllaResult<()> {
    transaction.execute(
        "INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            message.id,
            session_id,
            message.speaker.as_str(),
            message.content,
            message.turn,
            message.created_at
        ],
    )?;
    Ok(())
}

fn widen_message_speaker(connection: &Connection) -> EllaResult<()> {
    let narrow: bool = connection.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM sqlite_master
           WHERE type = 'table' AND name = 'messages' AND sql LIKE '%''ella''%'
         )",
        [],
        |row| row.get(0),
    )?;
    if !narrow {
        return Ok(());
    }
    connection.execute_batch(
        "PRAGMA foreign_keys = OFF;
         BEGIN IMMEDIATE;
         CREATE TABLE messages_widened (
           id TEXT PRIMARY KEY,
           session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           speaker TEXT NOT NULL CHECK (length(speaker) > 0),
           content TEXT NOT NULL,
           turn_number INTEGER NOT NULL,
           created_at TEXT NOT NULL
         );
         INSERT INTO messages_widened(id, session_id, speaker, content, turn_number, created_at)
           SELECT id, session_id, speaker, content, turn_number, created_at FROM messages;
         DROP TABLE messages;
         ALTER TABLE messages_widened RENAME TO messages;
         CREATE INDEX IF NOT EXISTS idx_messages_session_turn
           ON messages(session_id, turn_number, created_at);
         COMMIT;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

/// Chore, ledger, observation and character state. Additive: `skill_progress`
/// is left in place for one release of overlap rather than dropped here.
fn add_chore_tables(connection: &Connection) -> EllaResult<()> {
    for (table, column, ddl) in [
        ("learner", "name_spoken", "ALTER TABLE learner ADD COLUMN name_spoken TEXT"),
        ("learner", "interests", "ALTER TABLE learner ADD COLUMN interests TEXT"),
        ("sessions", "chore_id", "ALTER TABLE sessions ADD COLUMN chore_id TEXT"),
        ("sessions", "character_id", "ALTER TABLE sessions ADD COLUMN character_id TEXT"),
        ("sessions", "outcome", "ALTER TABLE sessions ADD COLUMN outcome TEXT"),
    ] {
        let present: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            params![table, column],
            |row| row.get(0),
        )?;
        if !present {
            connection.execute(ddl, [])?;
        }
    }
    // `outcome` cannot carry a CHECK because it arrives via ALTER; the enum is
    // enforced in Rust where the value is written.
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS ledger_state (
           session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
           current INTEGER NOT NULL,
           agreed INTEGER NOT NULL DEFAULT 0,
           updated_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS observations (
           id TEXT PRIMARY KEY,
           session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           kind TEXT NOT NULL CHECK (kind IN ('grammar','vocabulary','fluency','pronunciation')),
           tag TEXT NOT NULL,
           said TEXT NOT NULL,
           better TEXT,
           meant TEXT,
           confirmed_by TEXT,
           addressed_in TEXT REFERENCES sessions(id),
           created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_observations_open ON observations(tag, addressed_in);
         CREATE TABLE IF NOT EXISTS chore_progress (
           chore_id TEXT PRIMARY KEY,
           attempts INTEGER NOT NULL DEFAULT 0,
           passed_at TEXT,
           best TEXT
         );
         CREATE TABLE IF NOT EXISTS character_state (
           character_id TEXT PRIMARY KEY,
           turns_talked INTEGER NOT NULL DEFAULT 0,
           last_hook TEXT,
           last_met_at TEXT,
           memory TEXT
         );",
    )?;
    Ok(())
}

/// Two things the learner row has gained since v0.1.6, added the way `age`
/// and `name_spoken` were, so v0.1.6's own statements still work on it: the
/// avatar colour, which used to live only in the window, and whether the
/// learner has logged out. "Log out" used to delete the learner and every
/// talk they had had; now it only sets `signed_out`.
fn add_learner_profile(connection: &Connection) -> EllaResult<()> {
    for (column, ddl) in [
        ("avatar_color", "ALTER TABLE learner ADD COLUMN avatar_color TEXT"),
        (
            "signed_out",
            "ALTER TABLE learner ADD COLUMN signed_out INTEGER NOT NULL DEFAULT 0",
        ),
    ] {
        if !has_column(connection, "learner", column)? {
            connection.execute(ddl, [])?;
        }
    }
    Ok(())
}

/// What the learner tapped in Ella's introduction (`crate::onboarding_intro`),
/// each one of its question's choices, or null: not asked, or skipped. Added
/// the way `age` was, so v0.1.6 can still open the database.
fn add_onboarding_answers(connection: &Connection) -> EllaResult<()> {
    for (column, ddl) in [
        ("mother_tongue", "ALTER TABLE learner ADD COLUMN mother_tongue TEXT"),
        ("practice_time", "ALTER TABLE learner ADD COLUMN practice_time TEXT"),
        ("daily_minutes", "ALTER TABLE learner ADD COLUMN daily_minutes INTEGER"),
    ] {
        if !has_column(connection, "learner", column)? {
            connection.execute(ddl, [])?;
        }
    }
    Ok(())
}

/// The learner's PIN (`crate::pin`), hashed. Null until they choose one:
/// learners saved before PINs choose theirs the next time they are in.
/// Added the way `age` was, so v0.1.6 can still open the database.
fn add_learner_pin(connection: &Connection) -> EllaResult<()> {
    if !has_column(connection, "learner", "pin_hash")? {
        connection.execute("ALTER TABLE learner ADD COLUMN pin_hash TEXT", [])?;
    }
    Ok(())
}

/// The island map (`crate::islands`), as Ella Mobile keeps it, one learner
/// to a database:
/// - `islands` is one row per island the learner has stepped onto: the
///   newest talk then, by its `rowid` (`entered_seq`), the words theirs
///   then, when it was crossed and what that took, and on Andaman the laps
///   finished.
/// - `island_crossings` is the crossing each talk made, by the talk, so the
///   recap asked again shows the same one.
///
/// New tables, so v0.1.6 can still open the database. Nothing is written to
/// them until the learner is shown the map.
fn add_islands(connection: &Connection) -> EllaResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS islands (
           island INTEGER PRIMARY KEY,
           entered_seq INTEGER NOT NULL,
           entered_words INTEGER NOT NULL,
           entered_at TEXT NOT NULL,
           crossed_at TEXT,
           stats TEXT,
           laps INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS island_crossings (
           session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
           island INTEGER NOT NULL,
           lap INTEGER,
           stats TEXT NOT NULL,
           crossed_at TEXT NOT NULL
         );",
    )?;
    Ok(())
}

/// Daily quests and chests (`crate::quests`):
///
/// - `daily_quests`: a row for each day the learner was shown their quests,
///   the three chosen for it, as JSON, kept as first chosen so they hold
///   still through the day; and when all three were first seen done, which
///   lets yesterday's chest still open.
/// - `shells`: every shell earned, a row for each thing that earned them, by
///   its reason and what it was for (`quest` by the day, `island` and `chest`
///   by the island), so each is earned once. What the learner has is their
///   sum. Nothing spends them yet: the pet's closet will.
///
/// New tables, so an older release can still open the database. Nothing is
/// written to them unless the learner is shown the map.
fn add_quests(connection: &Connection) -> EllaResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS daily_quests (
           day TEXT PRIMARY KEY,
           quests TEXT NOT NULL,
           chosen_at TEXT NOT NULL,
           done_at TEXT
         );
         CREATE TABLE IF NOT EXISTS shells (
           reason TEXT NOT NULL,
           ref TEXT NOT NULL,
           shells INTEGER NOT NULL,
           earned_at TEXT NOT NULL,
           PRIMARY KEY (reason, ref)
         );",
    )?;
    Ok(())
}

/// Quick practice (`crate::lesson_steps`): a row for each written step the
/// learner answered to its end, for the lesson it came before. `after_seq` is
/// the last lesson they had taken then, by its talk's rowid, or 0 before
/// their first, so the step before the next lesson is a new row; and should
/// the lesson move to another skill before it is taken, so is that skill's.
/// `answers` is what they picked for each question, as JSON
/// (`lesson_steps::KeptAnswer`). Nothing reads it to score the learner.
///
/// A new table, so an older release can still open the database. Nothing is
/// written to it unless the learner is shown the map.
fn add_lesson_steps(connection: &Connection) -> EllaResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS lesson_steps (
           after_seq INTEGER NOT NULL,
           skill TEXT NOT NULL,
           answers TEXT NOT NULL,
           kept_at TEXT NOT NULL,
           PRIMARY KEY (after_seq, skill)
         );",
    )?;
    Ok(())
}

/// Pets (`crate::pets`), as Ella Mobile keeps them, one learner to a
/// database:
///
/// - `pet`: the friend with the learner, by its id, and what it wears, a
///   JSON object of slot to the id of the thing in it. One row, once they
///   choose their first.
/// - `pet_friends`: every friend they have met, and when, from which it
///   grows; and when it last left their side, for a friend not with them
///   now, so coming back to it can say how it grew while it was away.
/// - `pet_growth`: each talk that finished a step once they had a pet, and
///   the step it finished, kept by the talk, so it grows the pet once.
/// - `shells.session_id`: the talk whose end earned them, for its recap to
///   say; none for a chest opened on Home, or a thing bought.
///
/// New tables and a new column, so an older release can still open the
/// database. Nothing is written to them unless the learner is shown the map.
fn add_pets(connection: &Connection) -> EllaResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS pet (
           only INTEGER PRIMARY KEY CHECK (only = 1),
           animal TEXT NOT NULL,
           wears TEXT NOT NULL DEFAULT '{}'
         );
         CREATE TABLE IF NOT EXISTS pet_friends (
           animal TEXT PRIMARY KEY,
           met_at TEXT NOT NULL,
           left_at TEXT
         );
         CREATE TABLE IF NOT EXISTS pet_growth (
           session_id TEXT PRIMARY KEY,
           level TEXT NOT NULL,
           step INTEGER NOT NULL,
           at TEXT NOT NULL
         );",
    )?;
    if !has_column(connection, "shells", "session_id")? {
        connection.execute_batch("ALTER TABLE shells ADD COLUMN session_id TEXT;")?;
    }
    Ok(())
}

/// Adds `streak_goals` (`crate::streak_goals`): each goal the learner set
/// for a run of days talked, by the run's first day and the goal's days, 0
/// being "Not now". A run can hold several, the one kept last (`seq`) being
/// in force; whether one was reached or missed is never kept, but read off
/// the run. A new table, so an older release can still open the database.
fn add_streak_goals(connection: &Connection) -> EllaResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS streak_goals (
           run_start TEXT NOT NULL,
           days INTEGER NOT NULL CHECK (days >= 0),
           set_at TEXT NOT NULL,
           seq INTEGER NOT NULL,
           PRIMARY KEY (run_start, days)
         );",
    )?;
    Ok(())
}

/// The rowid of the last lesson the learner took (a counted lesson), or 0
/// before their first: what Quick practice counts its steps since.
const LAST_LESSON: &str =
    "SELECT COALESCE(MAX(rowid), 0) FROM sessions WHERE counted = 1 AND kind = 'lesson'";

/// Where the learner is in the curriculum and how each skill is going, as on
/// the phone. Added the way `age` was, so v0.1.6 can still open the database:
/// it never reads these columns, and `level_name` keeps the level's name for
/// it.
///
/// - `learner.level_code` and `learner.step` are the learner's place. A null
///   code means nothing has put them anywhere yet, and they stand at the
///   curriculum's start. `learner.placed` says whether a placement chat has
///   read a level for them — a learner can move on through talks without
///   ever having one, and is still offered it.
/// - `sessions.kind` marks the placement chat; `target_skill` is the skill a
///   talk quietly aims at; `level_code` is the level it was pitched at when it
///   began; `assessment` is what judging the talk decided, kept so it is
///   decided once.
/// - `skill_mastery` is one row per skill a talk has been scored on. It is a
///   new name on purpose: the first releases' garden left a `skill_progress`
///   table of their own on some laptops, and it stays as it was.
fn add_curriculum(connection: &Connection) -> EllaResult<()> {
    for (table, column, ddl) in [
        ("learner", "level_code", "ALTER TABLE learner ADD COLUMN level_code TEXT"),
        ("learner", "step", "ALTER TABLE learner ADD COLUMN step INTEGER"),
        (
            "learner",
            "placed",
            "ALTER TABLE learner ADD COLUMN placed INTEGER NOT NULL DEFAULT 0",
        ),
        ("sessions", "kind", "ALTER TABLE sessions ADD COLUMN kind TEXT"),
        ("sessions", "target_skill", "ALTER TABLE sessions ADD COLUMN target_skill TEXT"),
        ("sessions", "assessment", "ALTER TABLE sessions ADD COLUMN assessment TEXT"),
        ("sessions", "level_code", "ALTER TABLE sessions ADD COLUMN level_code TEXT"),
    ] {
        if !has_column(connection, table, column)? {
            connection.execute(ddl, [])?;
        }
    }
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS skill_mastery (
           skill TEXT PRIMARY KEY,
           mastery REAL NOT NULL DEFAULT 0,
           sightings INTEGER NOT NULL DEFAULT 0,
           topics TEXT NOT NULL DEFAULT '[]',
           misses INTEGER NOT NULL DEFAULT 0,
           last_seen TEXT
         );",
    )?;
    Ok(())
}

/// The level a kept assessment left the learner on, when it was a placement
/// or a talk that finished a level; `None` for any other talk, and for one
/// kept as `null`.
fn level_up_of(assessment: &str, day: String) -> Option<LevelUp> {
    let value: serde_json::Value = serde_json::from_str(assessment).ok()?;
    let placement = value.get("kind")?.as_str() == Some("placement");
    let levelled = value.get("advanced").and_then(|advanced| advanced.as_str()) == Some("level");
    if !placement && !levelled {
        return None;
    }
    let level_number = value.get("standing")?.get("level_number")?.as_u64()?;
    Some(LevelUp { level_number: u8::try_from(level_number).ok()?, day, placement })
}

/// How long each spoken answer lasted, for the time the profile and Home say
/// the learner has spoken. Added the way `age` was, so v0.1.6 can still open
/// the database: its inserts name their columns and leave this one empty, as
/// every typed answer and every answer from before it does.
fn add_spoken_time(connection: &Connection) -> EllaResult<()> {
    if !has_column(connection, "messages", "spoken_ms")? {
        connection.execute("ALTER TABLE messages ADD COLUMN spoken_ms INTEGER", [])?;
    }
    Ok(())
}

/// Where each Word of the day talk is (`words::WordTalk`, as JSON): its word,
/// which of the word's questions Ella asked last, and what the learner's
/// answers did. Added the way `age` was, so v0.1.6 can still open the
/// database. Only a word talk (`kind = 'word'`) has one.
fn add_words(connection: &Connection) -> EllaResult<()> {
    if !has_column(connection, "sessions", "word_talk")? {
        connection.execute("ALTER TABLE sessions ADD COLUMN word_talk TEXT", [])?;
    }
    Ok(())
}

/// Where each News talk is (`news::NewsTalk`, as JSON): a copy of its story
/// and which question Ella asked last. Added the way `word_talk` was. Only a
/// news talk (`kind = 'news'`) has one.
fn add_news(connection: &Connection) -> EllaResult<()> {
    if !has_column(connection, "sessions", "news_talk")? {
        connection.execute("ALTER TABLE sessions ADD COLUMN news_talk TEXT", [])?;
    }
    Ok(())
}

/// Where each Guess it talk is (`guess::GuessTalk`, as JSON). Added the way
/// `news_talk` was. Only a Guess it talk (`kind = 'guess'`) has one.
fn add_guess(connection: &Connection) -> EllaResult<()> {
    if !has_column(connection, "sessions", "guess_talk")? {
        connection.execute("ALTER TABLE sessions ADD COLUMN guess_talk TEXT", [])?;
    }
    // A learner turn the window sent for a button (Guess it's Yes and No, and
    // the thing written), which is no English of theirs.
    if !has_column(connection, "messages", "button")? {
        connection.execute("ALTER TABLE messages ADD COLUMN button INTEGER NOT NULL DEFAULT 0", [])?;
    }
    Ok(())
}

/// Where each Word chain talk is (`chain::ChainTalk`, as JSON). Added the
/// way `guess_talk` was. Only a Word chain talk (`kind = 'chain'`) has one.
fn add_chain(connection: &Connection) -> EllaResult<()> {
    if !has_column(connection, "sessions", "chain_talk")? {
        connection.execute("ALTER TABLE sessions ADD COLUMN chain_talk TEXT", [])?;
    }
    Ok(())
}

/// What Ella's mentor lessons are counted and paced by (`crate::lesson`),
/// added the way `age` was, so v0.1.6 can still open the database:
/// - `sessions.counted` marks a successful talk, as its assessment decides:
///   not a placement, long enough for notes, and scored. Ella has a lesson
///   ready after two of them since the last lesson taken (a counted lesson),
///   as well as when a skill is stuck.
/// - `sessions.lesson_ready` says a lesson was already waiting when the talk
///   began; a counted talk like that, since the last lesson, means the
///   learner went past it, and Ella asks to talk first before the next.
/// - `sessions.lesson_strengths` is set on a lesson that builds on what went
///   well rather than one on a stuck skill: the JSON array of skill labels
///   she praises.
/// - `sessions.lesson_skill` is the skill a talk kept for the lesson it left
///   ready, so the lesson teaches what Home named.
/// - `messages.skill_used` is Ella's judgement of a learner's answer in a
///   lesson: whether it used the lesson's skill well. The lesson's pacing
///   counts these, so the model never has to count.
///
/// Talks that ended before this are counted by the same measure, once, so a
/// learner who has been talking to Ella finds a lesson ready straight away.
/// Whether a lesson was waiting when they began is not known, so none of
/// them makes it overdue. All of it is one transaction: a launch cut short
/// before the count leaves the columns to be added again, count and all.
/// Which finished talks have been sent for review, and from when this laptop
/// sends them: the moment the first launch that could send them opened the
/// database. Talks finished before it are never sent.
fn add_talk_reviews(connection: &Connection) -> EllaResult<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS talk_reviews_since (
           id INTEGER PRIMARY KEY CHECK (id = 1),
           since TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS talk_reviews (
           session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
           assessment TEXT,
           sent_at TEXT NOT NULL
         );",
    )?;
    connection.execute(
        "INSERT OR IGNORE INTO talk_reviews_since(id, since) VALUES(1, ?1)",
        [chrono::Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

fn add_lessons(connection: &Connection) -> EllaResult<()> {
    if has_column(connection, "sessions", "counted")? {
        return Ok(());
    }
    let transaction = connection.unchecked_transaction()?;
    for (table, column, ddl) in [
        (
            "sessions",
            "lesson_ready",
            "ALTER TABLE sessions ADD COLUMN lesson_ready INTEGER NOT NULL DEFAULT 0",
        ),
        ("sessions", "lesson_strengths", "ALTER TABLE sessions ADD COLUMN lesson_strengths TEXT"),
        ("sessions", "lesson_skill", "ALTER TABLE sessions ADD COLUMN lesson_skill TEXT"),
        ("messages", "skill_used", "ALTER TABLE messages ADD COLUMN skill_used INTEGER"),
    ] {
        if !has_column(&transaction, table, column)? {
            transaction.execute(ddl, [])?;
        }
    }
    // Last, so its presence says the rest is done.
    transaction.execute(
        "ALTER TABLE sessions ADD COLUMN counted INTEGER NOT NULL DEFAULT 0",
        [],
    )?;
    let finished = {
        let mut statement = transaction.prepare(
            "SELECT id, assessment FROM sessions
             WHERE status = 'complete' AND COALESCE(kind, '') <> 'placement'
               AND assessment IS NOT NULL",
        )?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    for (id, assessment) in finished {
        let scored = serde_json::from_str::<serde_json::Value>(&assessment)
            .ok()
            .and_then(|value| value["scored"].as_bool())
            .unwrap_or(false);
        if !scored {
            continue;
        }
        let answers = {
            let mut statement = transaction.prepare(
                "SELECT content FROM messages WHERE session_id = ?1 AND speaker = 'learner'",
            )?;
            let rows = statement
                .query_map([&id], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
        if !crate::notes::too_short(&answers) {
            transaction.execute("UPDATE sessions SET counted = 1 WHERE id = ?1", [&id])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

/// The skills the newest talks aimed at, newest first.
fn read_recent_targets(connection: &Connection) -> EllaResult<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT target_skill FROM sessions WHERE target_skill IS NOT NULL
         ORDER BY started_at DESC, rowid DESC LIMIT ?1",
    )?;
    let targets = statement
        .query_map([crate::progress::RECENT_TARGETS as i64], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(targets)
}

/// The learner's talks since the last lesson they took: how many were
/// successful, whether any of those began with a lesson waiting, whether any
/// at all did, what grew in the latest two successful ones, and the skill
/// kept for the lesson they made ready. A lesson counts as taken once it is a
/// successful talk itself. Talks are in the order they started, which is the
/// order their rows were written in.
/// Once a level check has moved the learner to another level, lessons count
/// at the level where they were taken, as on Ella Mobile: the talks since the
/// last lesson are the ones at their level now, and the lessons already
/// taken there are kept in `completed_targets`. Before any check moved them,
/// every talk counts, as it always has.
fn read_lesson_cadence(connection: &Connection, island_map: bool) -> EllaResult<LessonCadence> {
    let moved: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sessions WHERE kind = 'placement'
           AND json_extract(assessment, '$.recheck.previous.level')
               <> json_extract(assessment, '$.recheck.position.level'))",
        [],
        |row| row.get(0),
    )?;
    // Every talk keeps the level it was pitched at (`sessions.level_code`).
    let level: Option<String> = if moved {
        read_position(connection)?.map(|position| position.level)
    } else {
        None
    };
    let last: i64 = connection.query_row(
        "SELECT COALESCE(MAX(rowid), 0) FROM sessions
         WHERE counted = 1 AND kind = 'lesson' AND (?1 IS NULL OR level_code = ?1)",
        [&level],
        |row| row.get(0),
    )?;
    // On Andaman, the island map's last island, the count of talks to the
    // next lesson starts afresh on arrival and with each lap, as on Ella
    // Mobile (`andamanLessonStart`): only while the map is switched on, so a
    // learner who reached it before the map was switched off counts as
    // everyone else does.
    let andaman: i64 = if island_map {
        connection.query_row(
            "SELECT COALESCE(MAX(entered_seq), 0) FROM islands WHERE island = ?1",
            [crate::islands::ANDAMAN.id],
            |row| row.get(0),
        )?
    } else {
        0
    };
    let last = last.max(andaman);
    let (talks, overdue): (u32, bool) = connection.query_row(
        "SELECT COUNT(*), COALESCE(MAX(lesson_ready), 0) FROM sessions
         WHERE rowid > ?1 AND counted = 1 AND COALESCE(kind, '') <> 'lesson'
           AND (?2 IS NULL OR level_code = ?2)",
        params![last, level],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let held: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sessions WHERE rowid > ?1 AND lesson_ready = 1
           AND (?2 IS NULL OR level_code = ?2))",
        params![last, level],
        |row| row.get(0),
    )?;
    let latest = {
        let mut statement = connection.prepare(
            "SELECT assessment FROM sessions
             WHERE rowid > ?1 AND counted = 1 AND COALESCE(kind, '') <> 'lesson'
               AND (?2 IS NULL OR level_code = ?2)
             ORDER BY rowid DESC LIMIT 2",
        )?;
        let rows = statement
            .query_map(params![last, level], |row| row.get::<_, Option<String>>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    let mut strengths: Vec<String> = Vec::new();
    for assessment in latest.into_iter().flatten() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&assessment) else {
            continue;
        };
        for skill in value["skills"].as_array().into_iter().flatten() {
            if let Some(label) = skill["label"].as_str().filter(|label| !label.is_empty()) {
                if !strengths.iter().any(|known| known == label) {
                    strengths.push(label.to_owned());
                }
            }
        }
    }
    let kept = connection
        .query_row(
            "SELECT lesson_skill FROM sessions WHERE rowid > ?1 AND lesson_skill IS NOT NULL
               AND (?2 IS NULL OR level_code = ?2)
             ORDER BY rowid DESC LIMIT 1",
            params![last, level],
            |row| row.get(0),
        )
        .optional()?;
    let completed_targets = match &level {
        Some(level) => {
            let mut statement = connection.prepare(
                "SELECT DISTINCT target_skill FROM sessions
                 WHERE level_code = ?1 AND counted = 1 AND kind = 'lesson' AND target_skill IS NOT NULL
                 ORDER BY target_skill",
            )?;
            let targets = statement
                .query_map([level], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Some(targets)
        }
        None => None,
    };
    Ok(LessonCadence {
        talks,
        overdue,
        held,
        strengths,
        kept,
        completed_targets,
    })
}

fn read_placement_recheck_due(connection: &Connection, before: &str) -> EllaResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (
           SELECT 1 FROM sessions s
           WHERE s.kind = 'placement' AND s.status = 'complete'
             AND julianday(s.completed_at) <= julianday(?1)
             AND json_extract(s.assessment, '$.scored') = 1
             AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.speaker = 'learner')
         ) AND NOT EXISTS (
           SELECT 1 FROM sessions s
           WHERE s.kind = 'placement' AND json_extract(s.assessment, '$.recheck.before') = ?1
         )",
        [before],
        |row| row.get(0),
    )?)
}

fn read_highest_step_at(connection: &Connection, level: &str) -> EllaResult<u8> {
    let Some(number) = curriculum::level_index(level).map(|index| index as i64 + 1) else {
        return Ok(1);
    };
    let highest: Option<i64> = connection.query_row(
        "SELECT MAX(step) FROM (
           SELECT json_extract(assessment, '$.standing.step') AS step FROM sessions
           WHERE json_extract(assessment, '$.standing.level_number') = ?1
           UNION ALL
           SELECT json_extract(assessment, '$.recheck.previous.step') FROM sessions
           WHERE json_extract(assessment, '$.recheck.previous.level') = ?2
         )",
        params![number, level],
        |row| row.get(0),
    )?;
    Ok(highest.and_then(|step| u8::try_from(step).ok()).unwrap_or(1).max(1))
}

/// A JSON array of skill labels, as `lesson_strengths` keeps it; strings
/// only, and none from anything else.
fn labels(kept: &str) -> Vec<String> {
    serde_json::from_str::<Vec<serde_json::Value>>(kept)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|label| label.as_str().map(str::to_owned))
        .collect()
}

/// For a few hours of development, and never in a release, the laptop could
/// hold several learners: the learner table lost its `CHECK (id = 1)`, a
/// `device_state` row named whoever was signed in, sessions carried a
/// `learner_id`, and chore and character state were keyed by learner too.
/// There is one learner per laptop, so a database a development build left in
/// that layout is folded back, once, into the one v0.1.6 reads and writes.
///
/// The learner who stays, as id 1, is whoever was signed in; with nobody
/// signed in it is whoever was active last, and they stay logged out, as
/// they were. Every session and message stays, whoever's it was: the
/// laptop's history is the one learner's. Chore attempts are added up per
/// chore, keeping the earliest pass and the highest `best`.
/// `sessions.learner_id` is emptied rather than dropped, because SQLite will
/// not drop a column that carries a REFERENCES clause; nothing reads it.
///
/// All of it happens in one transaction, so a crash part-way leaves the old
/// layout whole and the next launch starts again from the top. Each step
/// checks for itself what is left to do, which also covers a database whose
/// move into that layout was itself cut short. A `device_state` table is
/// taken as a sign of that layout and dropped, so the name is not free for
/// anything new.
fn keep_one_learner(connection: &Connection) -> EllaResult<()> {
    let several = !learner_is_pinned(connection)?
        || has_table(connection, "device_state")?
        || has_column(connection, "chore_progress", "learner_id")?
        || has_column(connection, "character_state", "learner_id")?;
    if !several {
        return Ok(());
    }
    // As in the other rebuilds here, foreign keys go off outside the
    // transaction, the only place SQLite honours the pragma, so dropping the
    // old tables does not touch the rows that point at them.
    connection.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let folded = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)
        .map_err(EllaError::from)
        .and_then(|transaction| {
            fold_into_one_learner(&transaction)?;
            transaction.commit()?;
            Ok(())
        });
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    folded
}

/// The steps of `keep_one_learner`, run inside its transaction.
fn fold_into_one_learner(connection: &Connection) -> EllaResult<()> {
    if !learner_is_pinned(connection)? {
        let signed_in = if has_table(connection, "device_state")? {
            connection
                .query_row(
                    "SELECT l.id FROM device_state d JOIN learner l ON l.id = CAST(d.value AS INTEGER)
                     WHERE d.key = 'signed_in_learner'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .optional()?
        } else {
            None
        };
        // Both learner tables the development build made, new and upgraded,
        // have every column read here.
        connection.execute_batch(
            "CREATE TABLE learner_single (
               id INTEGER PRIMARY KEY CHECK (id = 1),
               name TEXT NOT NULL,
               age INTEGER,
               level_name TEXT NOT NULL,
               created_at TEXT NOT NULL,
               name_spoken TEXT,
               interests TEXT,
               avatar_color TEXT,
               signed_out INTEGER NOT NULL DEFAULT 0
             );",
        )?;
        connection.execute(
            "INSERT INTO learner_single(
               id, name, age, level_name, created_at, name_spoken, interests, avatar_color, signed_out
             )
               SELECT 1, name, age, level_name, created_at, name_spoken, interests, avatar_color, ?2
               FROM learner
               WHERE id = COALESCE(
                 ?1,
                 (SELECT id FROM learner ORDER BY last_active_at DESC, id DESC LIMIT 1)
               )",
            params![signed_in, signed_in.is_none()],
        )?;
        connection.execute_batch(
            "DROP TABLE learner;
             ALTER TABLE learner_single RENAME TO learner;",
        )?;
    }
    if has_column(connection, "chore_progress", "learner_id")? {
        connection.execute_batch(
            "CREATE TABLE chore_progress_by_chore (
               chore_id TEXT PRIMARY KEY,
               attempts INTEGER NOT NULL DEFAULT 0,
               passed_at TEXT,
               best TEXT
             );
             INSERT INTO chore_progress_by_chore(chore_id, attempts, passed_at, best)
               SELECT chore_id, SUM(attempts), MIN(passed_at), MAX(best)
               FROM chore_progress GROUP BY chore_id;
             DROP TABLE chore_progress;
             ALTER TABLE chore_progress_by_chore RENAME TO chore_progress;",
        )?;
    }
    if has_column(connection, "character_state", "learner_id")? {
        connection.execute_batch(
            "CREATE TABLE character_state_by_character (
               character_id TEXT PRIMARY KEY,
               turns_talked INTEGER NOT NULL DEFAULT 0,
               last_hook TEXT,
               last_met_at TEXT,
               memory TEXT
             );
             INSERT INTO character_state_by_character(
               character_id, turns_talked, last_hook, last_met_at, memory
             )
               SELECT character_id, MAX(turns_talked), MAX(last_hook), MAX(last_met_at), MAX(memory)
               FROM character_state GROUP BY character_id;
             DROP TABLE character_state;
             ALTER TABLE character_state_by_character RENAME TO character_state;",
        )?;
    }
    if has_column(connection, "sessions", "learner_id")? {
        connection.execute(
            "UPDATE sessions SET learner_id = NULL WHERE learner_id IS NOT NULL",
            [],
        )?;
    }
    connection.execute_batch(
        "DROP INDEX IF EXISTS idx_sessions_learner;
         DROP TABLE IF EXISTS device_state;",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Speaker;
    use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
    use rusqlite::types::Value;
    use std::fs;
    use uuid::Uuid;

    /// A finished talk, written as the app writes one, ended at `ended`.
    fn finished_talk(database: &Database, id: &str, ended: &str, assessment: Option<&str>) {
        database
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at, assessment)
                 VALUES(?1, 'street-food', 'Street food stories', 'complete', ?2, ?2, ?3)",
                params![id, ended, assessment],
            )
            .unwrap();
    }

    #[test]
    fn a_talk_is_sent_for_review_once_and_again_when_its_assessment_changes() {
        let database = Database::in_memory().unwrap();
        let later = (Utc::now() + Duration::minutes(1)).to_rfc3339();
        finished_talk(&database, "before", "2020-01-01T00:00:00+00:00", None);
        finished_talk(&database, "after", &later, None);
        assert_eq!(database.talks_to_review(10).unwrap(), ["after"], "nothing from before");

        database.talk_reviewed("after", None, &later).unwrap();
        assert!(database.talks_to_review(10).unwrap().is_empty());

        database
            .connection()
            .unwrap()
            .execute("UPDATE sessions SET assessment = '{}' WHERE id = 'after'", [])
            .unwrap();
        assert_eq!(database.talks_to_review(10).unwrap(), ["after"], "judged since it went");
        database.talk_reviewed("after", Some("{}"), &later).unwrap();
        assert!(database.talks_to_review(10).unwrap().is_empty());
    }

    #[test]
    fn when_a_laptop_starts_sending_talks_is_kept_across_launches() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("ella.sqlite3");
        let since = |database: &Database| -> String {
            database
                .connection()
                .unwrap()
                .query_row("SELECT since FROM talk_reviews_since", [], |row| row.get(0))
                .unwrap()
        };
        let first = since(&Database::open(&path).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(since(&Database::open(&path).unwrap()), first);
    }

    /// v0.1.6's base schema, run on every launch of that release.
    const V0_1_6_BASE: &str = "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS learner (
               id INTEGER PRIMARY KEY CHECK (id = 1),
               name TEXT NOT NULL,
               age INTEGER,
               level_name TEXT NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
               id TEXT PRIMARY KEY,
               topic_id TEXT NOT NULL,
               topic_label TEXT NOT NULL,
               status TEXT NOT NULL CHECK (status IN ('active', 'complete')),
               started_at TEXT NOT NULL,
               completed_at TEXT
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               speaker TEXT NOT NULL CHECK (speaker IN ('learner', 'ella')),
               content TEXT NOT NULL,
               turn_number INTEGER NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session_turn
               ON messages(session_id, turn_number, created_at);
";

    /// v0.1.6's speaker widening, which also ran unchanged in the
    /// multi-learner development build.
    const WIDEN_MESSAGE_SPEAKER: &str = "PRAGMA foreign_keys = OFF;
         BEGIN IMMEDIATE;
         CREATE TABLE messages_widened (
           id TEXT PRIMARY KEY,
           session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           speaker TEXT NOT NULL CHECK (length(speaker) > 0),
           content TEXT NOT NULL,
           turn_number INTEGER NOT NULL,
           created_at TEXT NOT NULL
         );
         INSERT INTO messages_widened(id, session_id, speaker, content, turn_number, created_at)
           SELECT id, session_id, speaker, content, turn_number, created_at FROM messages;
         DROP TABLE messages;
         ALTER TABLE messages_widened RENAME TO messages;
         CREATE INDEX IF NOT EXISTS idx_messages_session_turn
           ON messages(session_id, turn_number, created_at);
         COMMIT;
         PRAGMA foreign_keys = ON;";

    const SESSION_CHORE_COLUMNS: [&str; 3] = [
        "ALTER TABLE sessions ADD COLUMN chore_id TEXT",
        "ALTER TABLE sessions ADD COLUMN character_id TEXT",
        "ALTER TABLE sessions ADD COLUMN outcome TEXT",
    ];

    /// What a v0.1.6 install ran against a fresh file, statement for
    /// statement: its base schema, the speaker widening, then the chore
    /// columns and tables. Copied from that release so the migrations are
    /// tested against the shape every existing install really has on disk.
    fn create_v0_1_6_schema(connection: &Connection) {
        connection.execute_batch(V0_1_6_BASE).unwrap();
        connection.execute_batch(WIDEN_MESSAGE_SPEAKER).unwrap();
        for ddl in [
            "ALTER TABLE learner ADD COLUMN name_spoken TEXT",
            "ALTER TABLE learner ADD COLUMN interests TEXT",
        ]
        .into_iter()
        .chain(SESSION_CHORE_COLUMNS)
        {
            connection.execute(ddl, []).unwrap();
        }
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS ledger_state (
           session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
           current INTEGER NOT NULL,
           agreed INTEGER NOT NULL DEFAULT 0,
           updated_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS observations (
           id TEXT PRIMARY KEY,
           session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           kind TEXT NOT NULL CHECK (kind IN ('grammar','vocabulary','fluency','pronunciation')),
           tag TEXT NOT NULL,
           said TEXT NOT NULL,
           better TEXT,
           meant TEXT,
           confirmed_by TEXT,
           addressed_in TEXT REFERENCES sessions(id),
           created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_observations_open ON observations(tag, addressed_in);
         CREATE TABLE IF NOT EXISTS chore_progress (
           chore_id TEXT PRIMARY KEY,
           attempts INTEGER NOT NULL DEFAULT 0,
           passed_at TEXT,
           best TEXT
         );
         CREATE TABLE IF NOT EXISTS character_state (
           character_id TEXT PRIMARY KEY,
           turns_talked INTEGER NOT NULL DEFAULT 0,
           last_hook TEXT,
           last_met_at TEXT,
           memory TEXT
         );",
            )
            .unwrap();
    }

    /// The very first builds: a Zoe-era speaker CHECK, no age column, and the
    /// garden's `skill_progress` table.
    fn create_first_release_schema(connection: &Connection) {
        connection
            .execute_batch(
                "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS learner (
               id INTEGER PRIMARY KEY CHECK (id = 1),
               name TEXT NOT NULL,
               level_name TEXT NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
               id TEXT PRIMARY KEY,
               topic_id TEXT NOT NULL,
               topic_label TEXT NOT NULL,
               status TEXT NOT NULL CHECK (status IN ('active', 'complete')),
               started_at TEXT NOT NULL,
               completed_at TEXT
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               speaker TEXT NOT NULL CHECK (speaker IN ('learner', 'zoe')),
               content TEXT NOT NULL,
               turn_number INTEGER NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session_turn
               ON messages(session_id, turn_number, created_at);
             CREATE TABLE IF NOT EXISTS skill_progress (
               skill_id TEXT PRIMARY KEY,
               label TEXT NOT NULL,
               strand TEXT NOT NULL,
               evidence_count INTEGER NOT NULL DEFAULT 0,
               last_evidence TEXT,
               updated_at TEXT NOT NULL
             );",
            )
            .unwrap();
    }

    /// The multi-learner development build's base schema, copied from it:
    /// learners without `CHECK (id = 1)`, and the signed-in pointer table.
    const MULTI_BASE: &str = "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA fullfsync = ON;
             PRAGMA checkpoint_fullfsync = ON;
             CREATE TABLE IF NOT EXISTS learner (
               id INTEGER PRIMARY KEY,
               name TEXT NOT NULL,
               age INTEGER,
               level_name TEXT NOT NULL,
               created_at TEXT NOT NULL,
               name_spoken TEXT,
               interests TEXT,
               avatar_color TEXT,
               last_active_at TEXT
             );
             CREATE TABLE IF NOT EXISTS sessions (
               id TEXT PRIMARY KEY,
               topic_id TEXT NOT NULL,
               topic_label TEXT NOT NULL,
               status TEXT NOT NULL CHECK (status IN ('active', 'complete')),
               started_at TEXT NOT NULL,
               completed_at TEXT
             );
             CREATE TABLE IF NOT EXISTS messages (
               id TEXT PRIMARY KEY,
               session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               speaker TEXT NOT NULL CHECK (speaker IN ('learner', 'ella')),
               content TEXT NOT NULL,
               turn_number INTEGER NOT NULL,
               created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session_turn
               ON messages(session_id, turn_number, created_at);
             CREATE TABLE IF NOT EXISTS device_state (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );
";

    /// The development build's chore tables, keyed by learner.
    const MULTI_CHORE_TABLES: &str = "CREATE TABLE IF NOT EXISTS ledger_state (
           session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
           current INTEGER NOT NULL,
           agreed INTEGER NOT NULL DEFAULT 0,
           updated_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS observations (
           id TEXT PRIMARY KEY,
           session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
           kind TEXT NOT NULL CHECK (kind IN ('grammar','vocabulary','fluency','pronunciation')),
           tag TEXT NOT NULL,
           said TEXT NOT NULL,
           better TEXT,
           meant TEXT,
           confirmed_by TEXT,
           addressed_in TEXT REFERENCES sessions(id),
           created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_observations_open ON observations(tag, addressed_in);
         CREATE TABLE IF NOT EXISTS chore_progress (
           learner_id INTEGER NOT NULL REFERENCES learner(id),
           chore_id TEXT NOT NULL,
           attempts INTEGER NOT NULL DEFAULT 0,
           passed_at TEXT,
           best TEXT,
           PRIMARY KEY (learner_id, chore_id)
         );
         CREATE TABLE IF NOT EXISTS character_state (
           learner_id INTEGER NOT NULL REFERENCES learner(id),
           character_id TEXT NOT NULL,
           turns_talked INTEGER NOT NULL DEFAULT 0,
           last_hook TEXT,
           last_met_at TEXT,
           memory TEXT,
           PRIMARY KEY (learner_id, character_id)
         );";

    /// The development build's `allow_many_learners`, which rebuilt a v0.1.6
    /// learner table without its CHECK and signed its learner in.
    const MULTI_ALLOW_MANY_LEARNERS: &str = "PRAGMA foreign_keys = OFF;
         BEGIN IMMEDIATE;
         CREATE TABLE learner_many (
           id INTEGER PRIMARY KEY,
           name TEXT NOT NULL,
           age INTEGER,
           level_name TEXT NOT NULL,
           created_at TEXT NOT NULL,
           name_spoken TEXT,
           interests TEXT,
           avatar_color TEXT,
           last_active_at TEXT
         );
         INSERT INTO learner_many(id, name, age, level_name, created_at, name_spoken, interests, last_active_at)
           SELECT id, name, age, level_name, created_at, name_spoken, interests,
                  COALESCE((SELECT MAX(started_at) FROM sessions), created_at)
           FROM learner;
         DROP TABLE learner;
         ALTER TABLE learner_many RENAME TO learner;
         INSERT OR IGNORE INTO device_state(key, value)
           SELECT 'signed_in_learner', CAST(id AS TEXT) FROM learner ORDER BY id LIMIT 1;
         COMMIT;
         PRAGMA foreign_keys = ON;";

    /// The development build's `add_session_learner`.
    const MULTI_ADD_SESSION_LEARNER: [&str; 2] = [
        "BEGIN IMMEDIATE;
             ALTER TABLE sessions ADD COLUMN learner_id INTEGER REFERENCES learner(id);
             UPDATE sessions SET learner_id = (SELECT MIN(id) FROM learner);
             COMMIT;",
        "CREATE INDEX IF NOT EXISTS idx_sessions_learner ON sessions(learner_id, started_at);",
    ];

    /// The development build's `key_chore_state_by_learner`.
    const MULTI_KEY_CHORE_STATE_BY_LEARNER: [&str; 2] = [
        "PRAGMA foreign_keys = OFF;
             BEGIN IMMEDIATE;
             CREATE TABLE chore_progress_by_learner (
               learner_id INTEGER NOT NULL REFERENCES learner(id),
               chore_id TEXT NOT NULL,
               attempts INTEGER NOT NULL DEFAULT 0,
               passed_at TEXT,
               best TEXT,
               PRIMARY KEY (learner_id, chore_id)
             );
             INSERT INTO chore_progress_by_learner(learner_id, chore_id, attempts, passed_at, best)
               SELECT (SELECT MIN(id) FROM learner), chore_id, attempts, passed_at, best
               FROM chore_progress WHERE EXISTS (SELECT 1 FROM learner);
             DROP TABLE chore_progress;
             ALTER TABLE chore_progress_by_learner RENAME TO chore_progress;
             COMMIT;
             PRAGMA foreign_keys = ON;",
        "PRAGMA foreign_keys = OFF;
             BEGIN IMMEDIATE;
             CREATE TABLE character_state_by_learner (
               learner_id INTEGER NOT NULL REFERENCES learner(id),
               character_id TEXT NOT NULL,
               turns_talked INTEGER NOT NULL DEFAULT 0,
               last_hook TEXT,
               last_met_at TEXT,
               memory TEXT,
               PRIMARY KEY (learner_id, character_id)
             );
             INSERT INTO character_state_by_learner(
               learner_id, character_id, turns_talked, last_hook, last_met_at, memory
             )
               SELECT (SELECT MIN(id) FROM learner),
                      character_id, turns_talked, last_hook, last_met_at, memory
               FROM character_state WHERE EXISTS (SELECT 1 FROM learner);
             DROP TABLE character_state;
             ALTER TABLE character_state_by_learner RENAME TO character_state;
             COMMIT;
             PRAGMA foreign_keys = ON;",
    ];

    /// What the multi-learner development build ran against a fresh file, in
    /// its order, so the fold back is tested against the layout it really left.
    fn create_intermediate_schema(connection: &Connection) {
        connection.execute_batch(MULTI_BASE).unwrap();
        connection.execute_batch(WIDEN_MESSAGE_SPEAKER).unwrap();
        for ddl in SESSION_CHORE_COLUMNS {
            connection.execute(ddl, []).unwrap();
        }
        connection.execute_batch(MULTI_CHORE_TABLES).unwrap();
        for batch in MULTI_ADD_SESSION_LEARNER {
            connection.execute_batch(batch).unwrap();
        }
    }

    /// What the development build did to a v0.1.6 laptop when it opened it,
    /// which is how the one developer database in that layout got there.
    fn upgrade_v0_1_6_to_intermediate(connection: &Connection) {
        connection.execute_batch(MULTI_BASE).unwrap();
        connection.execute_batch(MULTI_CHORE_TABLES).unwrap();
        connection.execute_batch(MULTI_ALLOW_MANY_LEARNERS).unwrap();
        for batch in MULTI_ADD_SESSION_LEARNER
            .into_iter()
            .chain(MULTI_KEY_CHORE_STATE_BY_LEARNER)
        {
            connection.execute_batch(batch).unwrap();
        }
    }

    /// A tester's v0.1.6 laptop: one learner, two free talks (one finished,
    /// one left open), a finished chore with its ledger, and the chore and
    /// character state that went with it.
    const V0_1_6_LEARNER_DATA: &str = "
        INSERT INTO learner(id, name, age, level_name, created_at)
          VALUES (1, 'Meera', 15, 'Morning Meadow', '2026-09-01T08:00:00+00:00');
        INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at)
          VALUES ('s1', 'street-food', 'Street food stories', 'complete',
                  '2026-09-02T12:00:00+00:00', '2026-09-02T12:10:00+00:00'),
                 ('s2', 'restaurant-order', 'Ordering at a restaurant', 'active',
                  '2026-09-03T12:00:00+00:00', NULL);
        INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at,
                             chore_id, character_id, outcome)
          VALUES ('s3', 'market-cloth-price', 'Talk a stall price down', 'complete',
                  '2026-09-04T12:00:00+00:00', '2026-09-04T12:20:00+00:00',
                  'market-cloth-price', 'stall-owner', 'passed');
        INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at) VALUES
          ('m1', 's1', 'ella', 'What did you eat today?', 0, '2026-09-02T12:00:00+00:00'),
          ('m2', 's1', 'learner', 'I ate poha', 1, '2026-09-02T12:01:00+00:00'),
          ('m3', 's1', 'ella', 'Was it spicy?', 1, '2026-09-02T12:01:00+00:00'),
          ('m4', 's1', 'learner', 'A little spicy', 2, '2026-09-02T12:02:00+00:00'),
          ('m5', 's1', 'ella', 'Lovely.', 2, '2026-09-02T12:02:00+00:00'),
          ('m6', 's2', 'ella', 'What would you like?', 0, '2026-09-03T12:00:00+00:00'),
          ('m7', 's2', 'learner', 'One dosa please', 1, '2026-09-03T12:01:00+00:00'),
          ('m8', 's2', 'ella', 'Anything to drink?', 1, '2026-09-03T12:01:00+00:00'),
          ('m9', 's3', 'stall-owner', 'Six hundred rupees.', 0, '2026-09-04T12:00:00+00:00'),
          ('m10', 's3', 'learner', 'Four hundred?', 1, '2026-09-04T12:01:00+00:00'),
          ('m11', 's3', 'stall-owner', 'Alright, four hundred.', 1, '2026-09-04T12:01:00+00:00');
        INSERT INTO ledger_state(session_id, current, agreed, updated_at)
          VALUES ('s3', 400, 1, '2026-09-04T12:01:00+00:00');
        INSERT INTO observations(id, session_id, kind, tag, said, better, created_at)
          VALUES ('o1', 's3', 'grammar', 'question-form', 'Four hundred?',
                  'Could you do four hundred?', '2026-09-04T12:20:00+00:00');
        INSERT INTO chore_progress(chore_id, attempts, passed_at, best)
          VALUES ('market-cloth-price', 2, '2026-09-04T12:20:00+00:00', '400');
        INSERT INTO character_state(character_id, turns_talked, last_hook, last_met_at, memory)
          VALUES ('stall-owner', 5, 'the blue shirt', '2026-09-04T12:20:00+00:00', NULL);
    ";

    /// Two learners on a development build: Asha, active most recently, and
    /// Ravi. Each has free talks and a go at the same chore, and Ravi has a
    /// second chore of his own. Whether and to whom `device_state` points is
    /// left to each test.
    const INTERMEDIATE_DATA: &str = "
        INSERT INTO learner(id, name, age, level_name, created_at, name_spoken, interests,
                            avatar_color, last_active_at) VALUES
          (1, 'Asha', 14, 'Morning Meadow', '2026-09-20T08:00:00+00:00', 'AH-sha', 'cricket',
           '#7C5CFF', '2026-09-25T10:00:00+00:00'),
          (2, 'Ravi', 20, 'Morning Meadow', '2026-09-21T08:00:00+00:00', NULL, 'films',
           '#FF8800', '2026-09-24T10:00:00+00:00');
        INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at, learner_id)
          VALUES ('a1', 'street-food', 'Street food stories', 'complete',
                  '2026-09-20T12:00:00+00:00', '2026-09-20T12:10:00+00:00', 1),
                 ('r1', 'booking-a-cab', 'Booking a cab', 'complete',
                  '2026-09-21T12:00:00+00:00', '2026-09-21T12:10:00+00:00', 2),
                 ('r2', 'restaurant-order', 'Ordering at a restaurant', 'active',
                  '2026-09-22T12:00:00+00:00', NULL, 2);
        INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at,
                             chore_id, character_id, outcome, learner_id)
          VALUES ('a2', 'market-cloth-price', 'Talk a stall price down', 'complete',
                  '2026-09-23T12:00:00+00:00', '2026-09-23T12:20:00+00:00',
                  'market-cloth-price', 'stall-owner', 'passed', 1),
                 ('r3', 'market-cloth-price', 'Talk a stall price down', 'complete',
                  '2026-09-24T12:00:00+00:00', '2026-09-24T12:20:00+00:00',
                  'market-cloth-price', 'stall-owner', 'passed', 2);
        INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at) VALUES
          ('m1', 'a1', 'ella', 'What did you eat today?', 0, '2026-09-20T12:00:00+00:00'),
          ('m2', 'a1', 'learner', 'I ate poha', 1, '2026-09-20T12:01:00+00:00'),
          ('m3', 'a1', 'ella', 'Was it spicy?', 1, '2026-09-20T12:01:00+00:00'),
          ('m4', 'a1', 'learner', 'A little spicy', 2, '2026-09-20T12:02:00+00:00'),
          ('m5', 'a1', 'ella', 'Lovely.', 2, '2026-09-20T12:02:00+00:00'),
          ('m6', 'r1', 'ella', 'Where are you going?', 0, '2026-09-21T12:00:00+00:00'),
          ('m7', 'r1', 'learner', 'To the station', 1, '2026-09-21T12:01:00+00:00'),
          ('m8', 'r1', 'ella', 'Right away.', 1, '2026-09-21T12:01:00+00:00'),
          ('m9', 'r2', 'ella', 'What would you like?', 0, '2026-09-22T12:00:00+00:00'),
          ('m10', 'r2', 'learner', 'One dosa please', 1, '2026-09-22T12:01:00+00:00'),
          ('m11', 'r2', 'ella', 'Anything to drink?', 1, '2026-09-22T12:01:00+00:00'),
          ('m12', 'a2', 'stall-owner', 'Six hundred rupees.', 0, '2026-09-23T12:00:00+00:00'),
          ('m13', 'a2', 'learner', 'Four hundred?', 1, '2026-09-23T12:01:00+00:00'),
          ('m14', 'a2', 'stall-owner', 'Alright, four hundred.', 1, '2026-09-23T12:01:00+00:00'),
          ('m15', 'r3', 'stall-owner', 'Six hundred rupees.', 0, '2026-09-24T12:00:00+00:00');
        INSERT INTO ledger_state(session_id, current, agreed, updated_at) VALUES
          ('a2', 400, 1, '2026-09-23T12:01:00+00:00'),
          ('r3', 600, 0, '2026-09-24T12:00:00+00:00');
        INSERT INTO observations(id, session_id, kind, tag, said, better, created_at)
          VALUES ('o1', 'a2', 'grammar', 'question-form', 'Four hundred?',
                  'Could you do four hundred?', '2026-09-23T12:20:00+00:00');
        INSERT INTO chore_progress(learner_id, chore_id, attempts, passed_at, best) VALUES
          (1, 'market-cloth-price', 2, '2026-09-23T12:20:00+00:00', '400'),
          (2, 'market-cloth-price', 1, '2026-09-24T12:20:00+00:00', '380'),
          (2, 'metro-card-topup', 1, NULL, NULL);
        INSERT INTO character_state(learner_id, character_id, turns_talked, last_hook,
                                    last_met_at, memory) VALUES
          (1, 'stall-owner', 5, 'the blue shirt', '2026-09-23T12:20:00+00:00', NULL),
          (2, 'stall-owner', 3, 'the red scarf', '2026-09-24T12:20:00+00:00', 'haggles hard');
    ";

    const V0_1_6_TABLES: [&str; 7] = [
        "learner",
        "sessions",
        "messages",
        "ledger_state",
        "observations",
        "chore_progress",
        "character_state",
    ];

    fn count(connection: &Connection, table: &str) -> i64 {
        connection
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .unwrap()
    }

    /// Every row a query returns, each written out whole.
    fn rows(connection: &Connection, sql: &str) -> Vec<String> {
        let mut statement = connection.prepare(sql).unwrap();
        let columns = statement.column_count();
        statement
            .query_map([], |row| {
                Ok((0..columns)
                    .map(|index| format!("{:?}", row.get::<_, Value>(index).unwrap()))
                    .collect::<Vec<_>>()
                    .join(" | "))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    /// Every table, index and definition on file, in a stable order.
    fn schema(connection: &Connection) -> Vec<String> {
        rows(
            connection,
            "SELECT type, name, sql FROM sqlite_master
             WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
        )
    }

    /// Every table's definition and every row in it, in a stable order, so two
    /// launches can be compared whole.
    fn dump(database: &Database) -> Vec<String> {
        let connection = database.connection().unwrap();
        let mut lines = schema(&connection);
        let tables = rows(
            &connection,
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        );
        for table in tables {
            // `rows` writes each name out as `Text("...")`.
            let table = table.trim_start_matches("Text(\"").trim_end_matches("\")");
            // Stamped with the moment the database was first opened, so two
            // made a moment apart differ there and nowhere else.
            if table == "talk_reviews_since" {
                continue;
            }
            lines.extend(
                rows(&connection, &format!("SELECT * FROM {table} ORDER BY rowid"))
                    .into_iter()
                    .map(|row| format!("{table}: {row}")),
            );
        }
        lines
    }

    /// Both of SQLite's own checks, which a rebuild that dropped or mangled
    /// anything would fail.
    fn assert_sound(connection: &Connection) {
        let integrity: String = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");
        assert!(
            rows(connection, "PRAGMA foreign_key_check").is_empty(),
            "no row points at something that is not there"
        );
    }

    /// v0.1.6's own statements, copied from that release, run against a
    /// database this version has opened: somebody who goes back to v0.1.6
    /// finds a laptop it can still read and write. Its `reset` is left out;
    /// nothing here still has one.
    fn use_as_v0_1_6(path: &Path) {
        let mut connection = Connection::open(path).unwrap();
        // Its launch: the base schema, then checks that all find their
        // columns already there.
        connection.execute_batch(V0_1_6_BASE).unwrap();
        let sessions_before = count(&connection, "sessions");
        let attempts_before: i64 = connection
            .query_row(
                "SELECT COALESCE(SUM(attempts), 0) FROM chore_progress
                 WHERE chore_id = 'market-cloth-price'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        // `learner()` and `save_learner()`, run again without the age step.
        let learner = |connection: &Connection| {
            connection
                .query_row(
                    "SELECT name, age, level_name, created_at FROM learner WHERE id = 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<u8>>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                        ))
                    },
                )
                .unwrap()
        };
        let (name, age, _, created_at) = learner(&connection);
        connection
            .execute(
                "INSERT INTO learner(id, name, age, level_name, created_at)
             VALUES(1, ?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               age = COALESCE(excluded.age, learner.age),
               level_name = excluded.level_name",
                params![
                    format!("{name} again"),
                    Option::<u8>::None,
                    "Morning Meadow",
                    "2026-10-01T08:00:00+00:00"
                ],
            )
            .unwrap();
        assert_eq!(
            learner(&connection),
            (format!("{name} again"), age, "Morning Meadow".into(), created_at)
        );

        // `create_session`, `persist_turn` and `complete_session`.
        let transaction = connection.transaction().unwrap();
        transaction
            .execute(
                "INSERT INTO sessions(id, topic_id, topic_label, status, started_at)
             VALUES(?1, ?2, ?3, 'active', ?4)",
                params!["v016-free", "street-food", "Street food stories", "2026-10-01T12:00:00+00:00"],
            )
            .unwrap();
        for (id, speaker, content, turn, at) in [
            ("v016-m1", "ella", "What did you eat?", 0, "2026-10-01T12:00:00+00:00"),
            ("v016-m2", "learner", "Idli", 1, "2026-10-01T12:01:00+00:00"),
            ("v016-m3", "ella", "Tasty!", 1, "2026-10-01T12:01:00+00:00"),
        ] {
            transaction
                .execute(
                    "INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                    params![id, "v016-free", speaker, content, turn, at],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
        connection
            .execute(
                "UPDATE sessions SET status = 'complete', completed_at = ?2 WHERE id = ?1",
                params!["v016-free", "2026-10-01T12:05:00+00:00"],
            )
            .unwrap();

        // `create_chore_session` and `record_outcome`.
        let transaction = connection.transaction().unwrap();
        transaction
            .execute(
                "INSERT INTO sessions(id, topic_id, topic_label, status, started_at, chore_id, character_id)
             VALUES(?1, ?2, ?3, 'active', ?4, ?5, ?6)",
                params![
                    "v016-chore",
                    "market-cloth-price",
                    "Talk a stall price down",
                    "2026-10-02T12:00:00+00:00",
                    "market-cloth-price",
                    "stall-owner"
                ],
            )
            .unwrap();
        transaction
            .execute(
                "INSERT INTO ledger_state(session_id, current, agreed, updated_at)
                 VALUES(?1, ?2, 0, ?3)",
                params!["v016-chore", 600, "2026-10-02T12:00:00+00:00"],
            )
            .unwrap();
        transaction
            .execute(
                "INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    "v016-m4",
                    "v016-chore",
                    "stall-owner",
                    "Six hundred.",
                    0,
                    "2026-10-02T12:00:00+00:00"
                ],
            )
            .unwrap();
        transaction
            .execute(
                "INSERT INTO chore_progress(chore_id, attempts) VALUES(?1, 1)
             ON CONFLICT(chore_id) DO UPDATE SET attempts = attempts + 1",
                params!["market-cloth-price"],
            )
            .unwrap();
        transaction.commit().unwrap();
        let transaction = connection.transaction().unwrap();
        transaction
            .execute(
                "UPDATE sessions SET outcome = ?2 WHERE id = ?1",
                params!["v016-chore", "passed"],
            )
            .unwrap();
        transaction
            .execute(
                "UPDATE chore_progress SET passed_at = COALESCE(passed_at, ?2), best = ?3
                 WHERE chore_id = ?1",
                params!["market-cloth-price", "2026-10-02T12:20:00+00:00", "350"],
            )
            .unwrap();
        transaction.commit().unwrap();

        // `recent_sessions(5)` and `completed_conversations()`.
        let recent = rows(
            &connection,
            "SELECT s.id, s.topic_id, s.topic_label, s.status, s.started_at, COUNT(m.id)
             FROM sessions s LEFT JOIN messages m ON m.session_id = s.id
             GROUP BY s.id ORDER BY s.started_at DESC LIMIT 5",
        );
        assert!(recent[0].starts_with("Text(\"v016-chore\")"), "{recent:?}");
        assert!(recent[1].starts_with("Text(\"v016-free\")"), "{recent:?}");
        assert!(recent[1].ends_with("Integer(3)"), "{recent:?}");
        let completed: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE status = 'complete'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(completed >= 1);

        assert_eq!(count(&connection, "sessions"), sessions_before + 2);
        let (attempts, best): (i64, String) = connection
            .query_row(
                "SELECT attempts, best FROM chore_progress WHERE chore_id = 'market-cloth-price'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((attempts, best.as_str()), (attempts_before + 1, "350"));
        assert_sound(&connection);
    }

    fn message(speaker: Speaker, turn: u32, at: DateTime<Utc>) -> Message {
        Message {
            id: Uuid::new_v4().to_string(),
            speaker,
            content: format!("turn {turn}"),
            turn,
            created_at: at.to_rfc3339(),
        }
    }

    /// A talk started at `at`, with `answers` answers given twenty seconds
    /// apart, and completed five minutes in when `complete` is set.
    fn talk(
        database: &Database,
        topic: &str,
        at: DateTime<Utc>,
        answers: u32,
        complete: bool,
    ) -> String {
        let id = Uuid::new_v4().to_string();
        let session = Session {
            id: id.clone(),
            topic_id: topic.into(),
            topic_label: topic.into(),
            status: "active".into(),
            started_at: at.to_rfc3339(),
            completed_at: None,
            messages: Vec::new(),
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        database
            .create_session(&session, &message(Speaker::Ella, 0, at), None, None, None, &LessonMark::default())
            .unwrap();
        for turn in 1..=answers {
            let when = at + Duration::seconds(20 * i64::from(turn));
            database
                .persist_turn(
                    &id,
                    &message(Speaker::Learner, turn, when),
                    &message(Speaker::Ella, turn, when),
                    None,
                    None,
                )
                .unwrap();
        }
        if complete {
            database
                .complete_session(&id, &(at + Duration::minutes(5)).to_rfc3339())
                .unwrap();
        }
        id
    }

    fn noon_utc(year: i32, month: u32, day: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, 12, 0, 0).unwrap()
    }

    /// The laptop's own calendar day for a moment, worked out by chrono rather
    /// than SQLite, so the tests hold in whatever timezone they run in.
    fn local_day(at: DateTime<Utc>) -> String {
        at.with_timezone(&Local).format("%Y-%m-%d").to_string()
    }

    fn save_asha(database: &Database) -> Learner {
        database
            .save_learner("Asha", Some(14), "Morning Meadow", &Utc::now().to_rfc3339())
            .unwrap()
    }

    #[test]
    fn a_fresh_laptop_gets_v0_1_6_tables_with_only_columns_and_a_table_added() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let database = Database::open(&path).unwrap();
        {
            let connection = database.connection().unwrap();
            let synchronous: i64 = connection
                .query_row("PRAGMA synchronous", [], |row| row.get(0))
                .unwrap();
            assert_eq!(synchronous, 2, "FULL");
            for pragma in ["fullfsync", "checkpoint_fullfsync", "foreign_keys"] {
                let on: i64 = connection
                    .query_row(&format!("PRAGMA {pragma}"), [], |row| row.get(0))
                    .unwrap();
                assert_eq!(on, 1, "{pragma}");
            }
            let journal: String = connection
                .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .unwrap();
            assert_eq!(journal, "wal");

            assert!(learner_is_pinned(&connection).unwrap(), "CHECK (id = 1)");
            assert_eq!(
                rows(&connection, "SELECT name FROM pragma_table_info('learner') ORDER BY cid"),
                [
                    "id",
                    "name",
                    "age",
                    "level_name",
                    "created_at",
                    "name_spoken",
                    "interests",
                    "avatar_color",
                    "signed_out",
                    "level_code",
                    "step",
                    "placed",
                    "pin_hash",
                    "mother_tongue",
                    "practice_time",
                    "daily_minutes"
                ]
                .map(|column| format!("Text({column:?})"))
            );
            assert!(!has_table(&connection, "device_state").unwrap());
            for (table, column) in [
                ("sessions", "learner_id"),
                ("chore_progress", "learner_id"),
                ("character_state", "learner_id"),
                ("learner", "last_active_at"),
            ] {
                assert!(!has_column(&connection, table, column).unwrap(), "{table}.{column}");
            }

            // Table for table, what v0.1.6 made of an empty file, with only
            // columns added to the learner, the sessions and the messages,
            // and the curriculum's own table beside them.
            let old = tempfile::tempdir().unwrap();
            let old_path = old.path().join("ella.sqlite3");
            let old_schema = {
                let v0_1_6 = Connection::open(&old_path).unwrap();
                create_v0_1_6_schema(&v0_1_6);
                schema(&v0_1_6)
            };
            let fresh = schema(&connection);
            assert_eq!(fresh, schema(&Database::open(&old_path).unwrap().connection().unwrap()));
            let changed = fresh
                .iter()
                .filter(|line| !old_schema.contains(line))
                .collect::<Vec<_>>();
            // Six, the island map's two (`add_islands`), the daily quests'
            // two (`add_quests`) and Quick practice's one (`add_lesson_steps`).
            assert_eq!(changed.len(), 15, "{changed:?}");
            assert!(
                changed.iter().any(|line| line.contains("\"learner\"")
                    && line.contains(
                        ", avatar_color TEXT, signed_out INTEGER NOT NULL DEFAULT 0, \
                         level_code TEXT, step INTEGER, placed INTEGER NOT NULL DEFAULT 0"
                    )),
                "{changed:?}"
            );
            assert!(
                changed.iter().any(|line| line.contains("\"sessions\"")
                    && line.contains(
                        ", kind TEXT, target_skill TEXT, assessment TEXT, level_code TEXT, \
                         lesson_ready INTEGER NOT NULL DEFAULT 0, lesson_strengths TEXT, \
                         lesson_skill TEXT, counted INTEGER NOT NULL DEFAULT 0"
                    )),
                "{changed:?}"
            );
            assert!(
                changed.iter().any(|line| line.contains("\"messages\"")
                    && line.contains(", spoken_ms INTEGER, skill_used INTEGER")),
                "{changed:?}"
            );
            for table in [
                "skill_mastery",
                "talk_reviews",
                "talk_reviews_since",
                "islands",
                "island_crossings",
                "daily_quests",
                "shells",
                "lesson_steps",
                "pet",
                "pet_friends",
                "pet_growth",
                "streak_goals",
            ] {
                assert!(
                    changed.iter().any(|line| line.contains(&format!("\"{table}\""))),
                    "{table}: {changed:?}"
                );
            }
            assert_eq!(fresh.len(), old_schema.len() + 12, "twelve tables added, none taken away");
        }
        assert_eq!(database.learner().unwrap(), None);
        assert_eq!(database.signed_in_learner().unwrap(), None);
        assert_eq!(database.progress().unwrap(), LearnerProgress::default());
        let first_launch = dump(&database);
        drop(database);
        assert_eq!(dump(&Database::open(&path).unwrap()), first_launch);
    }

    #[test]
    fn a_v0_1_6_laptop_keeps_every_row_and_its_learner_stays_signed_in() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let (counts, before, schema_before) = {
            let connection = Connection::open(&path).unwrap();
            create_v0_1_6_schema(&connection);
            connection.execute_batch(V0_1_6_LEARNER_DATA).unwrap();
            let counts = V0_1_6_TABLES
                .iter()
                .map(|table| count(&connection, table))
                .collect::<Vec<_>>();
            let before = V0_1_6_TABLES
                .iter()
                .filter(|table| **table != "learner")
                .flat_map(|table| rows(&connection, &format!("SELECT * FROM {table} ORDER BY rowid")))
                .collect::<Vec<_>>();
            (counts, before, schema(&connection))
        };

        let database = Database::open(&path).unwrap();
        {
            let connection = database.connection().unwrap();
            for (table, rows_before) in V0_1_6_TABLES.iter().zip(&counts) {
                assert_eq!(count(&connection, table), *rows_before, "rows lost from {table}");
            }
            // Every row outside the learner's is exactly as it was: nothing
            // was rebuilt, only columns added. The sessions gained four and
            // the messages one, empty on every talk v0.1.6 had.
            let after = V0_1_6_TABLES
                .iter()
                .filter(|table| **table != "learner")
                .flat_map(|table| {
                    let columns = match *table {
                        "sessions" => {
                            "id, topic_id, topic_label, status, started_at, completed_at, \
                             chore_id, character_id, outcome"
                        }
                        "messages" => "id, session_id, speaker, content, turn_number, created_at",
                        _ => "*",
                    };
                    rows(&connection, &format!("SELECT {columns} FROM {table} ORDER BY rowid"))
                })
                .collect::<Vec<_>>();
            assert_eq!(after, before);
            let untouched: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM sessions
                     WHERE kind IS NULL AND target_skill IS NULL AND assessment IS NULL
                       AND level_code IS NULL",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(untouched, count(&connection, "sessions"));
            let unmeasured: i64 = connection
                .query_row("SELECT COUNT(*) FROM messages WHERE spoken_ms IS NULL", [], |row| row.get(0))
                .unwrap();
            assert_eq!(unmeasured, count(&connection, "messages"), "no answer v0.1.6 kept has a length");
            let schema_after = schema(&connection);
            let changed = schema_after
                .iter()
                .filter(|line| !schema_before.contains(line))
                .collect::<Vec<_>>();
            assert_eq!(
                changed.len(),
                15,
                "the learner, sessions and messages grow, and twelve tables are new: {changed:?}"
            );
            assert!(changed.iter().any(|line| line.contains("\"learner\"")), "{changed:?}");
            assert!(changed.iter().any(|line| line.contains("\"sessions\"")), "{changed:?}");
            assert!(changed.iter().any(|line| line.contains("\"messages\"")), "{changed:?}");
            for table in [
                "skill_mastery",
                "talk_reviews",
                "talk_reviews_since",
                "islands",
                "island_crossings",
                "daily_quests",
                "shells",
                "lesson_steps",
                "pet",
                "pet_friends",
                "pet_growth",
                "streak_goals",
            ] {
                assert!(changed.iter().any(|line| line.contains(&format!("\"{table}\""))), "{table}: {changed:?}");
            }
            assert_eq!(schema_after.len(), schema_before.len() + 12);
            assert!(learner_is_pinned(&connection).unwrap());
            assert!(!has_table(&connection, "device_state").unwrap());
            assert_sound(&connection);
        }

        let meera = database.signed_in_learner().unwrap().expect("still signed in");
        assert_eq!(
            meera,
            Learner {
                name: "Meera".into(),
                age: Some(15),
                level_name: "Morning Meadow".into(),
                created_at: "2026-09-01T08:00:00+00:00".into(),
                avatar_color: None,
                has_pin: false,
            }
        );
        assert_eq!(database.recent_sessions(5).unwrap().len(), 3);
        let progress = database.progress().unwrap();
        assert_eq!(progress.talks_finished, 2);
        assert_eq!(progress.answers, 4);
        assert_eq!(
            progress.finished_topics,
            vec!["market-cloth-price".to_string(), "street-food".to_string()]
        );
        assert_eq!(progress.days.len(), 3);
        assert_eq!(
            database.session("s3").unwrap().messages.len(),
            3,
            "a chore transcript reads back whole"
        );
        assert_eq!(database.ledger_state("s3").unwrap(), Some((400, true)));

        // Launching again finds nothing left to do.
        let first_launch = dump(&database);
        drop(database);
        let database = Database::open(&path).unwrap();
        assert_eq!(dump(&database), first_launch);

        // Logging out survives a restart and deletes nothing.
        database.sign_out().unwrap();
        drop(database);
        let database = Database::open(&path).unwrap();
        assert_eq!(database.signed_in_learner().unwrap(), None);
        assert_eq!(database.learner().unwrap(), Some((meera.clone(), false)));
        assert_eq!(database.progress().unwrap(), progress);
        assert_eq!(database.sign_in().unwrap(), Some(meera));
        drop(database);

        // v0.1.6 can still use the file, and what it writes shows up here.
        use_as_v0_1_6(&path);
        let database = Database::open(&path).unwrap();
        let (again, signed_in) = database.learner().unwrap().unwrap();
        assert_eq!((again.name.as_str(), again.age, signed_in), ("Meera again", Some(15), true));
        assert_eq!(database.progress().unwrap().talks_finished, 3);
        assert_eq!(database.recent_sessions(5).unwrap()[0].id, "v016-chore");
    }

    #[test]
    fn a_v0_1_6_laptop_with_nobody_saved_opens_signed_out() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        {
            let connection = Connection::open(&path).unwrap();
            create_v0_1_6_schema(&connection);
            // Left behind by the old "Log out", which cleared the learner but
            // not the chore counts.
            connection
                .execute(
                    "INSERT INTO chore_progress(chore_id, attempts) VALUES ('market-cloth-price', 3)",
                    [],
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        assert_eq!(database.learner().unwrap(), None);
        assert_eq!(database.sign_in().unwrap(), None, "nobody to sign in");
        assert_eq!(database.learner().unwrap(), None, "and nobody made up");
        assert_eq!(count(&database.connection().unwrap(), "chore_progress"), 1);

        let asha = save_asha(&database);
        let first_launch = dump(&database);
        drop(database);
        let database = Database::open(&path).unwrap();
        assert_eq!(dump(&database), first_launch);
        assert_eq!(database.signed_in_learner().unwrap(), Some(asha));
    }

    #[test]
    fn a_first_release_laptop_opens_with_its_learner_and_zoe_lines() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        {
            let connection = Connection::open(&path).unwrap();
            create_first_release_schema(&connection);
            connection
                .execute_batch(
                    "INSERT INTO learner(id, name, level_name, created_at)
                       VALUES (1, 'Kabir', 'Morning Meadow', '2026-05-01T08:00:00+00:00');
                     INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at)
                       VALUES ('old', 'street-food', 'Street food stories', 'complete',
                               '2026-05-02T12:00:00+00:00', '2026-05-02T12:05:00+00:00');
                     INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at)
                       VALUES ('a', 'old', 'zoe', 'Hello!', 0, '2026-05-02T12:00:00+00:00'),
                              ('b', 'old', 'learner', 'Hi Zoe', 1, '2026-05-02T12:01:00+00:00');
                     INSERT INTO skill_progress(skill_id, label, strand, updated_at)
                       VALUES ('greetings', 'Greetings', 'social', '2026-05-02T12:05:00+00:00');",
                )
                .unwrap();
        }
        let database = Database::open(&path).unwrap();
        let kabir = database.signed_in_learner().unwrap().expect("signed in");
        assert_eq!((kabir.name.as_str(), kabir.age), ("Kabir", None));
        let old = database.session("old").unwrap();
        assert_eq!(old.messages[0].speaker, Speaker::Ella);
        assert_eq!(old.messages[1].content, "Hi Zoe");
        assert_eq!(database.progress().unwrap().talks_finished, 1);
        {
            let connection = database.connection().unwrap();
            assert_eq!(count(&connection, "skill_progress"), 1);
            assert!(learner_is_pinned(&connection).unwrap());
            assert_sound(&connection);
        }

        let first_launch = dump(&database);
        drop(database);
        assert_eq!(dump(&Database::open(&path).unwrap()), first_launch);
    }

    /// The development build's two learners on file, Ravi signed in when
    /// `signed_in` names him.
    fn intermediate_laptop(path: &Path, signed_in: Option<i64>) -> (Vec<String>, Vec<String>) {
        let connection = Connection::open(path).unwrap();
        create_intermediate_schema(&connection);
        connection.execute_batch(INTERMEDIATE_DATA).unwrap();
        if let Some(id) = signed_in {
            connection
                .execute(
                    "INSERT INTO device_state(key, value) VALUES ('signed_in_learner', ?1)",
                    params![id.to_string()],
                )
                .unwrap();
        }
        assert!(!learner_is_pinned(&connection).unwrap());
        assert_sound(&connection);
        kept_rows(&connection)
    }

    /// Everything the fold back must keep exactly: every session (bar the
    /// owner it no longer needs) and every message, ledger and observation.
    fn kept_rows(connection: &Connection) -> (Vec<String>, Vec<String>) {
        let sessions = rows(
            connection,
            "SELECT id, topic_id, topic_label, status, started_at, completed_at,
                    chore_id, character_id, outcome
             FROM sessions ORDER BY id",
        );
        let mut rest = rows(
            connection,
            "SELECT id, session_id, speaker, content, turn_number, created_at
             FROM messages ORDER BY id",
        );
        rest.extend(rows(connection, "SELECT * FROM ledger_state ORDER BY session_id"));
        rest.extend(rows(connection, "SELECT * FROM observations ORDER BY id"));
        (sessions, rest)
    }

    /// The fold back of `INTERMEDIATE_DATA` came out whole: one learner, as
    /// `kept` says, and the history of both.
    fn assert_folded(database: &Database, kept: &(Vec<String>, Vec<String>), learner_row: &str) {
        let connection = database.connection().unwrap();
        assert_eq!(&kept_rows(&connection), kept, "every session and message stays");
        assert_eq!(count(&connection, "sessions"), 5);
        assert_eq!(count(&connection, "messages"), 15);

        assert!(learner_is_pinned(&connection).unwrap(), "CHECK (id = 1) is back");
        assert_eq!(rows(&connection, "SELECT * FROM learner"), vec![learner_row.to_string()]);
        assert!(!has_column(&connection, "learner", "last_active_at").unwrap());
        assert!(!has_table(&connection, "device_state").unwrap());
        let owned: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE learner_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(owned, 0, "the leftover column is emptied");
        let index: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'idx_sessions_learner'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(index, 0);

        // Keyed by chore and character again, both learners' rows added up.
        assert!(!has_column(&connection, "chore_progress", "learner_id").unwrap());
        assert_eq!(
            rows(&connection, "SELECT * FROM chore_progress ORDER BY chore_id"),
            vec![
                "Text(\"market-cloth-price\") | Integer(3) | Text(\"2026-09-23T12:20:00+00:00\") | Text(\"400\")",
                "Text(\"metro-card-topup\") | Integer(1) | Null | Null",
            ]
        );
        assert!(!has_column(&connection, "character_state", "learner_id").unwrap());
        assert_eq!(
            rows(&connection, "SELECT * FROM character_state"),
            vec![
                "Text(\"stall-owner\") | Integer(5) | Text(\"the red scarf\") | Text(\"2026-09-24T12:20:00+00:00\") | Text(\"haggles hard\")"
            ]
        );
        assert_sound(&connection);
        drop(connection);

        // The one learner's figures are the whole laptop's history.
        assert_eq!(database.recent_sessions(5).unwrap().len(), 5);
        let progress = database.progress().unwrap();
        assert_eq!(progress.talks_finished, 3, "r3 was never answered");
        assert_eq!(progress.answers, 5);
        assert_eq!(
            progress.finished_topics,
            vec!["booking-a-cab", "market-cloth-price", "street-food"]
        );
        assert_eq!(progress.days.len(), 4);
        assert_eq!(database.ledger_state("a2").unwrap(), Some((400, true)));
    }

    const RAVI_SIGNED_IN: &str = "Integer(1) | Text(\"Ravi\") | Integer(20) | Text(\"Morning Meadow\") | Text(\"2026-09-21T08:00:00+00:00\") | Null | Text(\"films\") | Text(\"#FF8800\") | Integer(0) | Null | Null | Integer(0) | Null | Null | Null | Null";
    const ASHA_SIGNED_OUT: &str = "Integer(1) | Text(\"Asha\") | Integer(14) | Text(\"Morning Meadow\") | Text(\"2026-09-20T08:00:00+00:00\") | Text(\"AH-sha\") | Text(\"cricket\") | Text(\"#7C5CFF\") | Integer(1) | Null | Null | Integer(0) | Null | Null | Null | Null";

    #[test]
    fn the_multi_learner_layout_folds_back_into_whoever_was_signed_in() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        // Ravi is signed in, though Asha was active more recently and has
        // the lower id: the pointer decides.
        let kept = intermediate_laptop(&path, Some(2));

        let database = Database::open(&path).unwrap();
        assert_folded(&database, &kept, RAVI_SIGNED_IN);
        let ravi = database.signed_in_learner().unwrap().expect("still signed in");
        assert_eq!(
            ravi,
            Learner {
                name: "Ravi".into(),
                age: Some(20),
                level_name: "Morning Meadow".into(),
                created_at: "2026-09-21T08:00:00+00:00".into(),
                avatar_color: Some("#FF8800".into()),
                has_pin: false,
            }
        );

        // Done once: the next launch finds nothing to fold.
        let first_launch = dump(&database);
        drop(database);
        let database = Database::open(&path).unwrap();
        assert_eq!(dump(&database), first_launch);
        drop(database);

        // And v0.1.6 can use the file it left.
        use_as_v0_1_6(&path);
        let database = Database::open(&path).unwrap();
        assert_eq!(database.signed_in_learner().unwrap().unwrap().name, "Ravi again");
        assert_eq!(database.progress().unwrap().talks_finished, 4);
    }

    #[test]
    fn the_multi_learner_layout_with_nobody_signed_in_folds_back_signed_out() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let kept = intermediate_laptop(&path, None);

        let database = Database::open(&path).unwrap();
        // Nobody was signed in, so the most recently active learner stays,
        // and stays logged out.
        assert_folded(&database, &kept, ASHA_SIGNED_OUT);
        assert_eq!(database.signed_in_learner().unwrap(), None);
        let (asha, signed_in) = database.learner().unwrap().unwrap();
        assert_eq!((asha.name.as_str(), signed_in), ("Asha", false));

        let first_launch = dump(&database);
        drop(database);
        let database = Database::open(&path).unwrap();
        assert_eq!(dump(&database), first_launch);

        // Logging in brings her back to the whole history.
        assert_eq!(database.sign_in().unwrap(), Some(asha));
        assert_eq!(database.progress().unwrap().talks_finished, 3);
    }

    #[test]
    fn a_pointer_to_a_learner_who_is_not_there_counts_as_signed_out() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let kept = intermediate_laptop(&path, Some(7));
        let database = Database::open(&path).unwrap();
        assert_folded(&database, &kept, ASHA_SIGNED_OUT);
    }

    #[test]
    fn the_developer_laptop_in_the_multi_learner_layout_comes_back_as_it_was() {
        // How the one real database in that layout got there: v0.1.6 wrote
        // it, with one learner and one talk ended before they answered, and
        // the development build then moved it into its own layout.
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let kept = {
            let connection = Connection::open(&path).unwrap();
            create_v0_1_6_schema(&connection);
            connection
                .execute_batch(
                    "INSERT INTO learner(id, name, age, level_name, created_at)
                       VALUES (1, 'Souvik', 27, 'Morning Meadow', '2026-09-25T09:22:30.294180+00:00');
                     INSERT INTO sessions(id, topic_id, topic_label, status, started_at, completed_at)
                       VALUES ('only', 'street-food', 'Street food stories', 'complete',
                               '2026-09-25T09:22:54.461353+00:00', '2026-09-25T09:23:30+00:00');
                     INSERT INTO messages(id, session_id, speaker, content, turn_number, created_at)
                       VALUES ('hello', 'only', 'ella', 'What did you eat today?', 0,
                               '2026-09-25T09:22:54.461353+00:00');",
                )
                .unwrap();
            upgrade_v0_1_6_to_intermediate(&connection);
            assert!(has_table(&connection, "device_state").unwrap());
            assert!(has_column(&connection, "chore_progress", "learner_id").unwrap());
            assert_eq!(count(&connection, "device_state"), 1);
            kept_rows(&connection)
        };

        let database = Database::open(&path).unwrap();
        {
            let connection = database.connection().unwrap();
            assert_eq!(&kept_rows(&connection), &kept);
            assert!(learner_is_pinned(&connection).unwrap());
            assert!(!has_table(&connection, "device_state").unwrap());
            assert!(!has_column(&connection, "chore_progress", "learner_id").unwrap());
            assert_sound(&connection);
        }
        let souvik = database.signed_in_learner().unwrap().expect("still signed in");
        assert_eq!((souvik.name.as_str(), souvik.age), ("Souvik", Some(27)));
        assert_eq!(souvik.created_at, "2026-09-25T09:22:30.294180+00:00");
        assert_eq!(database.recent_sessions(5).unwrap().len(), 1);
        assert_eq!(database.session("only").unwrap().messages.len(), 1);
        assert_eq!(
            database.progress().unwrap(),
            LearnerProgress::default(),
            "a talk with no answers counts for nothing"
        );
        let first_launch = dump(&database);
        drop(database);
        assert_eq!(dump(&Database::open(&path).unwrap()), first_launch);
    }

    #[test]
    fn a_crash_part_way_through_the_fold_back_leaves_it_to_the_next_launch() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let kept = intermediate_laptop(&path, Some(2));

        // Run every step of the fold back and stop short of the commit, then
        // copy the files as they stand: what the app being killed at that
        // moment would leave on disk.
        let crashed = tempfile::tempdir().unwrap();
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute_batch("PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE;")
                .unwrap();
            fold_into_one_learner(&connection).unwrap();
            assert!(!has_table(&connection, "device_state").unwrap(), "the work was done");
            for file in ["ella.sqlite3", "ella.sqlite3-wal"] {
                let from = directory.path().join(file);
                if from.exists() {
                    fs::copy(from, crashed.path().join(file)).unwrap();
                }
            }
        }

        // The copy still has the old layout whole, and opening it finishes
        // the job.
        let copy = crashed.path().join("ella.sqlite3");
        {
            let connection = Connection::open(&copy).unwrap();
            assert!(has_table(&connection, "device_state").unwrap());
            assert!(!learner_is_pinned(&connection).unwrap());
            assert_eq!(count(&connection, "learner"), 2);
        }
        let recovered = Database::open(&copy).unwrap();
        assert_folded(&recovered, &kept, RAVI_SIGNED_IN);

        // So does the original, whose unfinished fold was rolled back.
        let database = Database::open(&path).unwrap();
        assert_folded(&database, &kept, RAVI_SIGNED_IN);
        assert_eq!(dump(&database), dump(&recovered));
    }

    #[test]
    fn progress_counts_the_whole_history_not_the_five_newest() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        // A week of one two-answer talk a day.
        let week = (0..7).map(|offset| noon_utc(2026, 1, 10 + offset)).collect::<Vec<_>>();
        let topics = [
            "street-food",
            "restaurant-order",
            "booking-a-cab",
            "street-food",
            "doctor-clinic",
            "asking-directions",
            "market-bargaining",
        ];
        for (at, topic) in week.iter().zip(topics) {
            talk(&database, topic, *at, 2, true);
        }
        let progress = database.progress().unwrap();
        assert_eq!(progress.days.len(), 7);
        let expected_days = week.iter().rev().map(|at| local_day(*at)).collect::<Vec<_>>();
        assert_eq!(
            progress.days.iter().map(|day| day.day.clone()).collect::<Vec<_>>(),
            expected_days,
            "every talk day, newest first"
        );
        assert!(progress.days.iter().all(|day| day.talks == 1 && day.answers == 2));
        assert_eq!(progress.talks_finished, 7);
        assert_eq!(progress.answers, 14);
        assert_eq!(
            progress.finished_topics,
            vec![
                "asking-directions",
                "booking-a-cab",
                "doctor-clinic",
                "market-bargaining",
                "restaurant-order",
                "street-food"
            ]
        );
        // The home list still stops at five; the figures above did not.
        assert_eq!(database.recent_sessions(5).unwrap().len(), 5);

        // Three more talks on the last day add to it and take nothing away.
        let last = week[6];
        for minute in 1..=3 {
            talk(&database, "job-interview", last + Duration::seconds(30 * minute), 1, true);
        }
        let busier = database.progress().unwrap();
        assert_eq!(busier.days.len(), 7);
        assert_eq!(busier.days[0].day, local_day(last));
        assert_eq!((busier.days[0].talks, busier.days[0].answers), (4, 5));
        assert_eq!(busier.days[1..], progress.days[1..]);
        assert_eq!(busier.talks_finished, 10);
        assert_eq!(busier.answers, 17);
        assert!(busier.finished_topics.contains(&"job-interview".to_string()));

        // A talk closed before anything was said changes nothing at all.
        talk(&database, "doctor-clinic", noon_utc(2026, 1, 20), 0, true);
        assert_eq!(database.progress().unwrap(), busier);

        // An unfinished talk with an answer is a talk day and an answer, but
        // not a finished talk.
        talk(&database, "doctor-clinic", noon_utc(2026, 1, 21), 1, false);
        let open = database.progress().unwrap();
        assert_eq!(open.days.len(), 8);
        assert_eq!(open.days[0].day, local_day(noon_utc(2026, 1, 21)));
        assert_eq!((open.days[0].talks, open.days[0].answers), (1, 1));
        assert_eq!(open.talks_finished, 10);
        assert_eq!(open.answers, 18);

        // Logging out and back in changes none of it.
        database.sign_out().unwrap();
        database.sign_in().unwrap();
        assert_eq!(database.progress().unwrap(), open);
    }

    /// Keeps `assessment` on a talk, with its kind, level and lesson marks,
    /// as an assessment and a start leave it.
    fn keep(database: &Database, id: &str, kind: Option<&str>, level: Option<&str>, assessment: serde_json::Value) {
        database
            .connection()
            .unwrap()
            .execute(
                "UPDATE sessions SET kind = ?2, level_code = ?3, assessment = ?4 WHERE id = ?1",
                params![id, kind, level, assessment.to_string()],
            )
            .unwrap();
    }

    /// Marks a talk counted, as a successful one's assessment does.
    fn counted_as(database: &Database, id: &str, kind: Option<&str>) {
        database
            .connection()
            .unwrap()
            .execute("UPDATE sessions SET kind = ?2, counted = 1 WHERE id = ?1", params![id, kind])
            .unwrap();
    }

    #[test]
    fn talks_since_an_island_began_are_counted_by_kind_and_a_crossing_is_kept_once() {
        use crate::islands::{self, CrossNow, Crossing, IslandStats};
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        let before = talk(&database, "street-food", noon_utc(2026, 1, 10), 2, true);
        counted_as(&database, &before, Some("lesson"));
        database.enter_island(0, 0).unwrap();
        database.enter_island(0, 9).unwrap();
        let rows = database.islands().unwrap();
        assert_eq!(rows.len(), 1, "stepped onto once");
        assert_eq!((rows[0].entered_words, rows[0].crossed, rows[0].laps), (0, false, 0));

        let lesson = talk(&database, "street-food", noon_utc(2026, 1, 11), 3, true);
        counted_as(&database, &lesson, Some("lesson"));
        let word = talk(&database, "word", noon_utc(2026, 1, 11), 1, true);
        counted_as(&database, &word, Some("word"));
        talk(&database, "street-food", noon_utc(2026, 1, 12), 0, true);
        let open = talk(&database, "street-food", noon_utc(2026, 1, 12), 2, false);
        let mut since = database.talks_since(rows[0].entered_seq, false).unwrap();
        since.sort_by(|a, b| a.kind.cmp(&b.kind));
        let summary: Vec<_> = since.iter().map(|t| (t.kind.as_str(), t.spoken, t.counted)).collect();
        assert_eq!(summary, [("lesson", 1, 1), ("talk", 1, 0), ("word", 1, 1)], "the lesson before is not the island's");
        let finished = database.talks_since(rows[0].entered_seq, true).unwrap();
        assert!(finished.iter().all(|t| t.kind != "talk" || t.spoken == 0), "{finished:?}");

        let cross = CrossNow {
            crossing: Crossing {
                island: 0,
                name: "Sri Lanka".into(),
                stats: IslandStats { talks: 2, lessons: 4, words: 10, minutes: 1 },
                lap: None,
                unlocks: Some("guess".into()),
                chest: None,
                friend: None,
            },
            island: 0,
            laps: 0,
            andaman: false,
            next: Some(1),
            yours: 10,
        };
        assert!(database.cross_island(&lesson, &cross).unwrap());
        assert!(!database.cross_island(&word, &cross).unwrap(), "crossed once, by the talk that did");
        let rows = database.islands().unwrap();
        assert!(rows[0].crossed);
        assert_eq!((rows[1].island, rows[1].entered_words), (1, 10));
        // The next island counts from the crossing talk: the talks after it,
        // begun before the crossing was made, are on it.
        let next = database.talks_since(rows[1].entered_seq, false).unwrap();
        assert!(next.iter().any(|t| t.kind == "word"), "{next:?}");
        assert_eq!(islands::kept_stats(rows[0].stats.as_deref()), cross.crossing.stats);
        assert_eq!(database.island_crossing(&lesson).unwrap().map(|(id, lap, _)| (id, lap)), Some((0, None)));
        assert_eq!(database.island_crossing(&word).unwrap(), None);

        // Andaman: a lap is finished by a finished talk begun on it, once,
        // and Ella's count of talks to her next lesson starts again.
        database.enter_island(islands::ANDAMAN.id, 200).unwrap();
        let on_andaman = talk(&database, "street-food", noon_utc(2026, 1, 13), 3, true);
        counted_as(&database, &on_andaman, None);
        assert_eq!(database.lesson_cadence(true).unwrap().talks, 1, "only the talk since Andaman began");
        // With the map switched off, Andaman starts nothing afresh.
        assert!(database.lesson_cadence(false).unwrap().talks > 1, "every talk since the last lesson");
        let lap = CrossNow {
            crossing: Crossing { lap: Some(1), ..cross.crossing.clone() },
            island: islands::ANDAMAN.id,
            laps: 0,
            andaman: true,
            next: None,
            yours: 210,
        };
        assert!(!database.cross_island(&open, &lap).unwrap(), "an open talk finishes no lap");
        // A talk begun after the one that finishes the lap, before it is kept.
        talk(&database, "street-food", noon_utc(2026, 1, 14), 1, false);
        assert!(database.cross_island(&on_andaman, &lap).unwrap());
        assert!(!database.cross_island(&on_andaman, &lap).unwrap(), "nor the same lap twice");
        let andaman = database.islands().unwrap().into_iter().find(|row| row.island == islands::ANDAMAN.id).unwrap();
        assert_eq!((andaman.laps, andaman.entered_words, andaman.crossed), (1, 210, true));
        // The next lap counts from the talk that finished this one.
        let next_lap = database.talks_since(andaman.entered_seq, false).unwrap();
        assert_eq!(next_lap.iter().map(|t| t.spoken).sum::<u32>(), 1, "{next_lap:?}");
        assert_eq!(database.lesson_cadence(true).unwrap().talks, 0, "a new lap, a new count");
        assert_eq!(database.island_crossing(&on_andaman).unwrap().map(|(id, lap, _)| (id, lap)), Some((16, Some(1))));
    }

    const CUTOFF: &str = "2026-02-01T00:00:00.000Z";

    #[test]
    fn a_level_check_is_owed_by_whoever_a_placement_read_by_the_cut_off_until_one_answers_it() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        assert!(!database.placement_recheck_due(CUTOFF).unwrap(), "never placed");

        // Skipped: answered nothing, read nothing.
        let skipped = talk(&database, "placement", noon_utc(2026, 1, 10), 0, true);
        keep(&database, &skipped, Some("placement"), None, serde_json::json!({"kind": "placement", "scored": false}));
        assert!(!database.placement_recheck_due(CUTOFF).unwrap(), "a skipped placement owes nothing");
        // Too short to read a level.
        let short = talk(&database, "placement", noon_utc(2026, 1, 11), 2, true);
        keep(&database, &short, Some("placement"), None, serde_json::json!({"kind": "placement", "scored": false}));
        assert!(!database.placement_recheck_due(CUTOFF).unwrap(), "nor one that read no level");

        let placed = talk(&database, "placement", noon_utc(2026, 1, 12), 6, true);
        keep(&database, &placed, Some("placement"), None, serde_json::json!({"kind": "placement", "scored": true}));
        assert!(database.placement_recheck_due(CUTOFF).unwrap());
        assert!(
            !database.placement_recheck_due("2026-01-12T00:00:00.000Z").unwrap(),
            "placed after that cut-off"
        );

        // A check that could not be read answers nothing.
        let unread = talk(&database, "placement", noon_utc(2026, 2, 2), 3, true);
        keep(&database, &unread, Some("placement"), None, serde_json::json!({"kind": "placement", "scored": false}));
        assert!(database.placement_recheck_due(CUTOFF).unwrap());
        // One that read a level answers it, and only it.
        let check = talk(&database, "placement", noon_utc(2026, 2, 3), 6, true);
        keep(
            &database,
            &check,
            Some("placement"),
            None,
            serde_json::json!({"kind": "placement", "scored": true, "recheck": {
                "before": CUTOFF,
                "previous": {"level": "B1", "step": 2},
                "position": {"level": "A2", "step": 4},
            }}),
        );
        assert!(!database.placement_recheck_due(CUTOFF).unwrap());
        assert!(database.placement_recheck_due("2026-03-01T00:00:00.000Z").unwrap(), "a later campaign asks again");
    }

    #[test]
    fn the_highest_step_reached_on_a_level_counts_every_talk_and_where_a_check_found_them() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        assert_eq!(database.highest_step_at("A2").unwrap(), 1, "never there");
        let a2 = curriculum::level_index("A2").unwrap() as u8 + 1;
        for step in [2, 4, 3] {
            let id = talk(&database, "street-food", noon_utc(2026, 1, 10), 3, true);
            keep(&database, &id, None, Some("A2"), serde_json::json!({"standing": {"level_number": a2, "step": step}}));
        }
        assert_eq!(database.highest_step_at("A2").unwrap(), 4);
        assert_eq!(database.highest_step_at("B1").unwrap(), 1);
        let check = talk(&database, "placement", noon_utc(2026, 2, 3), 6, true);
        keep(
            &database,
            &check,
            Some("placement"),
            None,
            serde_json::json!({"kind": "placement", "standing": {"level_number": a2, "step": 4},
                "recheck": {"before": CUTOFF, "previous": {"level": "B1", "step": 3}, "position": {"level": "A2", "step": 4}}}),
        );
        assert_eq!(database.highest_step_at("B1").unwrap(), 3, "where the check found them");
        assert_eq!(database.highest_step_at("Z9").unwrap(), 1);
    }

    #[test]
    fn after_a_check_moves_levels_lessons_count_at_the_level_they_were_taken() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        let mark = |id: &str, kind: Option<&str>, level: &str, counted: bool, target: Option<&str>| {
            database
                .connection()
                .unwrap()
                .execute(
                    "UPDATE sessions SET kind = ?2, level_code = ?3, counted = ?4, target_skill = ?5,
                       assessment = '{}' WHERE id = ?1",
                    params![id, kind, level, counted, target],
                )
                .unwrap();
        };
        let set_level = |level: &str, step: u8| {
            database
                .connection()
                .unwrap()
                .execute("UPDATE learner SET level_code = ?1, step = ?2 WHERE id = 1", params![level, step])
                .unwrap();
        };
        // At A2: a lesson on a skill, then two talks.
        set_level("A2", 3);
        let lesson = talk(&database, "street-food", noon_utc(2026, 1, 10), 4, true);
        mark(&lesson, Some("lesson"), "A2", true, Some("A2:U3-GRA-01"));
        for day in [11, 12] {
            let id = talk(&database, "street-food", noon_utc(2026, 1, day), 3, true);
            mark(&id, None, "A2", true, None);
        }
        assert_eq!(database.lesson_cadence(false).unwrap().talks, 2);
        assert_eq!(database.lesson_cadence(false).unwrap().completed_targets, None, "no check has moved them");

        // A check that keeps them at their level changes nothing.
        let same = talk(&database, "placement", noon_utc(2026, 2, 2), 6, true);
        keep(&database, &same, Some("placement"), None, serde_json::json!({"recheck": {
            "before": CUTOFF, "previous": {"level": "A2", "step": 3}, "position": {"level": "A2", "step": 3}}}));
        assert_eq!(database.lesson_cadence(false).unwrap().completed_targets, None);

        // A check that moves them to B1: only B1's talks and lessons count.
        let moved = talk(&database, "placement", noon_utc(2026, 2, 3), 6, true);
        keep(&database, &moved, Some("placement"), None, serde_json::json!({"recheck": {
            "before": "2026-03-01T00:00:00.000Z", "previous": {"level": "A2", "step": 3},
            "position": {"level": "B1", "step": 1}}}));
        set_level("B1", 1);
        let cadence = database.lesson_cadence(false).unwrap();
        assert_eq!((cadence.talks, cadence.completed_targets.clone()), (0, Some(Vec::new())));
        let b1 = talk(&database, "street-food", noon_utc(2026, 2, 4), 3, true);
        mark(&b1, None, "B1", true, None);
        assert_eq!(database.lesson_cadence(false).unwrap().talks, 1);

        // Back at A2, its own talks since its last lesson, and that lesson's skill.
        set_level("A2", 3);
        let cadence = database.lesson_cadence(false).unwrap();
        assert_eq!(cadence.talks, 2);
        assert_eq!(cadence.completed_targets, Some(vec!["A2:U3-GRA-01".to_string()]));
    }

    #[test]
    fn the_lesson_cadence_counts_successful_talks_since_the_last_lesson_taken() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        // How the assessment and the start leave a talk.
        let mark = |id: &str, kind: Option<&str>, ready: bool, counted: bool, grew: &[&str]| {
            let skills: Vec<serde_json::Value> =
                grew.iter().map(|label| serde_json::json!({"label": label, "count": 1})).collect();
            database
                .connection()
                .unwrap()
                .execute(
                    "UPDATE sessions SET kind = ?2, lesson_ready = ?3, counted = ?4, assessment = ?5
                     WHERE id = ?1",
                    params![id, kind, ready, counted, serde_json::json!({"skills": skills}).to_string()],
                )
                .unwrap();
        };
        assert_eq!(database.lesson_cadence(false).unwrap(), LessonCadence::default());

        let first = talk(&database, "street-food", noon_utc(2026, 1, 10), 3, true);
        mark(&first, None, false, true, &["Saying hello"]);
        let short = talk(&database, "gbu", noon_utc(2026, 1, 11), 1, true);
        mark(&short, None, false, false, &[]);
        let placement = talk(&database, "placement", noon_utc(2026, 1, 11), 5, true);
        mark(&placement, Some("placement"), false, false, &[]);
        let second = talk(&database, "a2-cricket", noon_utc(2026, 1, 12), 3, true);
        mark(&second, None, false, true, &["Past time words", "Saying hello"]);
        assert_eq!(
            database.lesson_cadence(false).unwrap(),
            LessonCadence {
                talks: 2,
                strengths: vec!["Past time words".into(), "Saying hello".into()],
                ..LessonCadence::default()
            },
            "newest first, each once"
        );

        // A lesson begun but left too short is not taken: it is still waiting.
        let left = talk(&database, "street-food", noon_utc(2026, 1, 13), 1, true);
        mark(&left, Some("lesson"), true, false, &[]);
        let cadence = database.lesson_cadence(false).unwrap();
        assert!(cadence.held && !cadence.overdue);
        assert_eq!(cadence.talks, 2);

        // Taken: the count starts again.
        let lesson = talk(&database, "street-food", noon_utc(2026, 1, 14), 4, true);
        mark(&lesson, Some("lesson"), true, true, &["Saying hello"]);
        assert_eq!(database.lesson_cadence(false).unwrap(), LessonCadence::default());

        // A talk that began with the next lesson waiting, and was not counted,
        // keeps it ready; one that was counted went past it.
        let waited = talk(&database, "gbu", noon_utc(2026, 1, 15), 1, true);
        mark(&waited, None, true, false, &[]);
        database
            .connection()
            .unwrap()
            .execute("UPDATE sessions SET lesson_skill = 'A1:U1-GRA-01' WHERE id = ?1", [&waited])
            .unwrap();
        let cadence = database.lesson_cadence(false).unwrap();
        assert!(cadence.held && !cadence.overdue);
        assert_eq!(cadence.kept.as_deref(), Some("A1:U1-GRA-01"));
        let past = talk(&database, "a2-cricket", noon_utc(2026, 1, 16), 3, true);
        mark(&past, None, true, true, &[]);
        let cadence = database.lesson_cadence(false).unwrap();
        assert_eq!((cadence.talks, cadence.overdue), (1, true));
    }

    #[test]
    fn a_lesson_keeps_ellas_judgement_of_each_answer_and_what_she_praises() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        let at = noon_utc(2026, 1, 10);
        let session = Session {
            id: "lesson".into(),
            topic_id: "street-food".into(),
            topic_label: "Street food".into(),
            status: "active".into(),
            started_at: at.to_rfc3339(),
            completed_at: None,
            messages: Vec::new(),
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        let praised = LessonMark {
            ready: true,
            strengths: Some(vec!["Saying hello".into()]),
        };
        database
            .create_session(&session, &message(Speaker::Ella, 0, at), Some("lesson"), Some("A1:U1-GRA-01"), Some("A1"), &praised)
            .unwrap();
        let meta = database.session_curriculum("lesson").unwrap();
        assert_eq!(meta.kind.as_deref(), Some("lesson"));
        assert_eq!(meta.lesson_strengths, Some(vec!["Saying hello".to_string()]));

        let judged = message(Speaker::Learner, 1, at);
        database
            .persist_turn("lesson", &judged, &message(Speaker::Ella, 1, at), None, Some(true))
            .unwrap();
        let unjudged = message(Speaker::Learner, 2, at);
        database
            .persist_turn("lesson", &unjudged, &message(Speaker::Ella, 2, at), None, None)
            .unwrap();
        let judgements = database.lesson_judgements("lesson").unwrap();
        assert_eq!(judgements.len(), 1);
        assert_eq!(judgements.get(&judged.id), Some(&true));
    }

    #[test]
    fn talks_finished_before_lessons_existed_are_counted_once_by_the_same_measure() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        {
            let database = Database::open(&path).unwrap();
            save_asha(&database);
            let long = talk(&database, "street-food", noon_utc(2026, 1, 10), 3, true);
            let unscored = talk(&database, "gbu", noon_utc(2026, 1, 11), 3, true);
            let brief = talk(&database, "a2-cricket", noon_utc(2026, 1, 12), 2, true);
            let placement = talk(&database, "placement", noon_utc(2026, 1, 13), 5, true);
            let connection = database.connection().unwrap();
            // Three answers of four words each: long enough for notes.
            connection
                .execute("UPDATE messages SET content = 'I ate pani puri' WHERE speaker = 'learner'", [])
                .unwrap();
            for (id, scored) in [(&long, true), (&unscored, false), (&brief, true), (&placement, true)] {
                connection
                    .execute(
                        "UPDATE sessions SET assessment = ?2 WHERE id = ?1",
                        params![id, serde_json::json!({"scored": scored, "skills": []}).to_string()],
                    )
                    .unwrap();
            }
            connection
                .execute("UPDATE sessions SET kind = 'placement' WHERE id = ?1", [&placement])
                .unwrap();
            // As a database from before lessons has it.
            for (table, column) in [
                ("sessions", "counted"),
                ("sessions", "lesson_ready"),
                ("sessions", "lesson_strengths"),
                ("sessions", "lesson_skill"),
                ("messages", "skill_used"),
            ] {
                connection
                    .execute(&format!("ALTER TABLE {table} DROP COLUMN {column}"), [])
                    .unwrap();
            }
        }
        let database = Database::open(&path).unwrap();
        let counted = rows(
            &database.connection().unwrap(),
            "SELECT topic_id FROM sessions WHERE counted = 1 ORDER BY rowid",
        );
        assert_eq!(counted, ["Text(\"street-food\")"]);
        assert_eq!(database.lesson_cadence(false).unwrap().talks, 1);
        assert!(!database.lesson_cadence(false).unwrap().overdue, "nothing was waiting then");

        // Once: a talk counted later is not counted again on the next launch,
        // nor is one the measure would count but the assessment did not.
        database
            .connection()
            .unwrap()
            .execute("UPDATE sessions SET counted = 0", [])
            .unwrap();
        drop(database);
        assert_eq!(Database::open(&path).unwrap().lesson_cadence(false).unwrap().talks, 0);
    }

    #[test]
    fn the_recent_topics_are_the_latest_talked_about_each_once() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        talk(&database, "street-food", noon_utc(2026, 1, 10), 2, true);
        talk(&database, "a2-cricket", noon_utc(2026, 1, 11), 1, true);
        talk(&database, "placement", noon_utc(2026, 1, 12), 5, true);
        // Opened and left without a word: not talked about.
        talk(&database, "gbu", noon_utc(2026, 1, 13), 0, false);
        // Talked about again, and left open: newest now.
        talk(&database, "street-food", noon_utc(2026, 1, 14), 1, false);
        talk(&database, "market-cloth-price", noon_utc(2026, 1, 15), 3, true);
        assert_eq!(
            database.recent_topics(20).unwrap(),
            vec!["market-cloth-price", "street-food", "a2-cricket"]
        );
        assert_eq!(database.recent_topics(2).unwrap(), vec!["market-cloth-price", "street-food"]);
    }

    #[test]
    fn a_talk_past_midnight_counts_once_on_the_day_it_began() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        let local = |day: u32, hour: u32, minute: u32| {
            Local
                .from_local_datetime(
                    &NaiveDate::from_ymd_opt(2026, 1, day)
                        .unwrap()
                        .and_hms_opt(hour, minute, 0)
                        .unwrap(),
                )
                .earliest()
                .unwrap()
                .with_timezone(&Utc)
        };
        let evening = local(15, 23, 50);
        let after_midnight = local(16, 0, 10);
        let id = talk(&database, "street-food", evening, 1, false);
        database
            .persist_turn(
                &id,
                &message(Speaker::Learner, 2, after_midnight),
                &message(Speaker::Ella, 2, after_midnight),
                None,
                None,
            )
            .unwrap();
        database
            .complete_session(&id, &after_midnight.to_rfc3339())
            .unwrap();

        let progress = database.progress().unwrap();
        assert_eq!(
            progress.days,
            vec![
                DayActivity { day: "2026-01-16".into(), talks: 0, answers: 1, spoken_ms: 0 },
                DayActivity { day: "2026-01-15".into(), talks: 1, answers: 1, spoken_ms: 0 },
            ]
        );
        assert_eq!(progress.days.iter().map(|day| day.talks).sum::<u32>(), 1);
        assert_eq!(progress.talks_finished, 1);
    }

    #[test]
    fn log_out_changes_one_flag_and_log_in_changes_it_back() {
        let database = Database::in_memory().unwrap();
        save_asha(&database);
        let session = talk(&database, "street-food", noon_utc(2026, 1, 10), 2, true);
        let asha = database.save_avatar_color("#FF8800").unwrap().unwrap();
        assert_eq!(asha.avatar_color.as_deref(), Some("#FF8800"));
        let before = dump(&database);

        database.sign_out().unwrap();
        assert_eq!(database.signed_in_learner().unwrap(), None);
        assert_eq!(database.learner().unwrap(), Some((asha.clone(), false)));
        let after = dump(&database);
        let changed = before
            .iter()
            .filter(|line| !after.contains(line))
            .collect::<Vec<_>>();
        assert_eq!(changed.len(), 1, "only the learner row changes: {changed:?}");
        // `signed_out` was 0, followed by the level, the step and the placement
        // nothing has set yet, and no PIN.
        assert!(changed[0].starts_with("learner:") && changed[0].ends_with("Integer(0) | Null | Null | Integer(0) | Null | Null | Null | Null"));
        assert_eq!(after.len(), before.len(), "nothing was deleted");
        assert_eq!(database.session(&session).unwrap().messages.len(), 5);

        // Signed out, the colour cannot be changed.
        assert_eq!(database.save_avatar_color("#000000").unwrap(), None);
        assert_eq!(dump(&database), after);

        assert_eq!(database.sign_in().unwrap(), Some(asha.clone()));
        assert_eq!(dump(&database), before);
        assert_eq!(database.progress().unwrap().talks_finished, 1);
    }

    #[test]
    fn the_name_step_keeps_when_the_learner_started_and_their_colour() {
        let database = Database::in_memory().unwrap();
        let asha = save_asha(&database);
        database.save_avatar_color("#FF8800").unwrap();
        database.sign_out().unwrap();

        let again = database
            .save_learner("Asha Rao", None, "Morning Meadow", "2030-01-01T00:00:00+00:00")
            .unwrap();
        assert_eq!(
            again,
            Learner {
                name: "Asha Rao".into(),
                age: Some(14),
                avatar_color: Some("#FF8800".into()),
                ..asha
            }
        );
        assert_eq!(database.signed_in_learner().unwrap(), Some(again));
    }

    #[test]
    fn a_saved_talk_survives_the_app_being_killed() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let wal = directory.path().join("ella.sqlite3-wal");
        let database = Database::open(&path).unwrap();
        let asha = save_asha(&database);
        let session = talk(&database, "street-food", noon_utc(2026, 1, 10), 2, true);
        assert!(
            fs::metadata(&wal).unwrap().len() > 0,
            "the writes are still in the log, which is the case worth testing"
        );

        // Copy the files as they stand with the app still running and the
        // connection never closed: what a crash or a force-quit leaves on
        // disk. A power cut is a matter for the drive's cache, which is what
        // `fullfsync` is for; a test cannot pull the plug.
        let crashed = tempfile::tempdir().unwrap();
        fs::copy(&path, crashed.path().join("ella.sqlite3")).unwrap();
        fs::copy(&wal, crashed.path().join("ella.sqlite3-wal")).unwrap();
        let recovered = Database::open(&crashed.path().join("ella.sqlite3")).unwrap();
        assert_eq!(recovered.signed_in_learner().unwrap(), Some(asha.clone()));
        assert_eq!(recovered.session(&session).unwrap().messages.len(), 5);
        assert_eq!(recovered.progress().unwrap().talks_finished, 1);
        drop(recovered);
        drop(database);

        // And a plain restart of the real file sees the same.
        let reopened = Database::open(&path).unwrap();
        assert_eq!(reopened.signed_in_learner().unwrap(), Some(asha));
        assert_eq!(reopened.session(&session).unwrap().messages.len(), 5);
    }

    #[test]
    fn a_checkpoint_leaves_the_whole_history_in_the_main_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let wal = directory.path().join("ella.sqlite3-wal");
        let database = Database::open(&path).unwrap();
        save_asha(&database);
        talk(&database, "street-food", noon_utc(2026, 1, 10), 2, true);

        database.checkpoint().unwrap();
        let log = fs::metadata(&wal).map(|metadata| metadata.len()).unwrap_or(0);
        assert_eq!(log, 0, "the log is emptied");
        database.checkpoint().unwrap();

        // Only the main file, with no log beside it to lean on.
        let copied = tempfile::tempdir().unwrap();
        let alone = copied.path().join("ella.sqlite3");
        fs::copy(&path, &alone).unwrap();
        let connection = Connection::open(&alone).unwrap();
        let name: String = connection
            .query_row("SELECT name FROM learner", [], |row| row.get(0))
            .unwrap();
        assert_eq!(name, "Asha");
        assert_eq!(count(&connection, "messages"), 5);

        // Writing after a checkpoint still works and is still durable.
        talk(&database, "booking-a-cab", noon_utc(2026, 1, 11), 1, true);
        drop(database);
        let reopened = Database::open(&path).unwrap();
        assert_eq!(reopened.progress().unwrap().talks_finished, 2);
    }
}
