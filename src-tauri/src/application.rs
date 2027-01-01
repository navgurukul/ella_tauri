use chrono::{DateTime, Local, Utc};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};
use ella_prompts::{
    domain::{focus_for, strand_of},
    judges::scorable,
};
use uuid::Uuid;

use crate::{
    curriculum::{self, Position},
    domain::{
        chores, find_character, find_chore, topics, Advance, AppSnapshot, Assessment,
        ChoreContext, ChoreRecap, Fix, LedgerTurn, AudioPayload, LedgerView, Learner, LearnerProfile,
        LearnerProgress, LessonTurn, LevelSkillView, LevelState, LevelView, MentorLesson, Message, PhonemeSpan,
        Pitch, PlacementBrief, PlacementReading, PlacementRecheck, Readiness, Session, SessionSummary, SkillAim,
        SpeechStreamEvent, SpokenLine, GuessMoved, ChainMoved, Standing, StepView, TalkNotes, TurnSignal, WinCondition,
        Speaker, Topic, TurnResult, TutorRequest, WordShown, WordSpan,
    },
    error::{EllaError, EllaResult},
    pin,
    profiles::{self, ProfileEntry, Profiles},
    infrastructure::{
        audio::{pause_cut_index, quietest_cut_index, trim_to_speech, VadOutput},
        database::{AssessmentWrite, CurriculumReader, Database, LessonMark},
        engines::{
            joined_recording, sentences, trailing_question, GeneratedReply, NextRecap, NextTalk, SpeechSegment, SpeechSink, TalkSent, TutorEngine,
            FREE_TOPIC_TURNS,
        },
        lesson_prompt::{self, LessonAsk},
        safety,
        guess_prompt,
        news_prompt::{self, NewsReaction, WordMeaning},
        word_prompt::{self, Knowing, Reaction},
    },
    islands,
    lesson::{self, LessonCadence, LessonPlan},
    lesson_steps::{self, KeptStep},
    onboarding_intro::{self, OnboardingAnswers},
    placement_recheck,
    pets,
    quests,
    streak_goals,
    vocab,
    notes,
    progress::{self, ProgressMap, SkillProgress},
    telemetry::{AssessmentTrace, LatencyTrace, SttPiece},
    chain::{self, ChainTalk},
    guess::{self, Game, GuessTalk, Phase},
    news::{self, NewsAnswer, NewsMove, NewsTalk},
    word_cards,
    words::{self, Knew, Meaning, WordAnswer, WordTalk},
};

/// The placement chat is a session like any other, marked with this kind. Its
/// topic id and label are what Home's list shows if it is ever left open.
const PLACEMENT_KIND: &str = "placement";
/// Ella's lesson is a session like any other too, marked with this kind.
const LESSON_KIND: &str = "lesson";
/// Finished talks sent for review in one round (`send_talks_for_review`).
const TALKS_SENT_AT_ONCE: u32 = 10;
/// So is Word of the day (`crate::words`).
const WORD_KIND: &str = "word";
/// So is News talk (`crate::news`).
const NEWS_KIND: &str = "news";
/// So is Guess it (`crate::guess`).
const GUESS_KIND: &str = "guess";
/// So is Word chain (`crate::chain`).
const CHAIN_KIND: &str = "chain";

/// How a learner's turn came: typed, a button the window sent for them, or
/// spoken into the mic (the words being what was heard).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Typed,
    Button,
    Spoken,
}

/// Saves one turn of Ella's own talks, the learner's answer and her line,
/// with where the talk is after it (`AppService::finish_mode_turn`).
type KeepTurn<'a> = dyn Fn(&Message, &Message, Option<u64>) -> EllaResult<()> + 'a;
pub const PLACEMENT_TOPIC_ID: &str = "placement";
const PLACEMENT_LABEL: &str = "First talk";
/// What the level check is called, as on Ella Mobile: it is no first talk.
const RECHECK_LABEL: &str = "Talk with Ella";

/// How the shell delivers a finished sentence to the window mid-turn.
///
/// Registered once at startup. Without one — most tests — nothing streams
/// and every turn returns its audio whole, exactly as before.
pub trait SpeechBroadcast: Send + Sync {
    fn speak(&self, event: SpeechStreamEvent);
}

/// Ties the engine's sentence stream to one session's turn.
struct TurnSpeech {
    broadcast: Arc<dyn SpeechBroadcast>,
    session_id: String,
    turn: u32,
    /// Made before the reply is written (`turn_speech_ahead`), so a free
    /// talk's statements can be said as the laptop writes them. Its text is
    /// then not known until `settle`.
    ahead: bool,
    sent: Mutex<SentSpeech>,
}

/// What a turn's window has been sent so far.
#[derive(Default)]
struct SentSpeech {
    /// The whole reply, sent with the first sentence that goes once it is
    /// known, so the window can show all of it the moment it has it. `None`
    /// for a line that is already on screen, such as the opening, and for a
    /// reply not yet settled.
    /// Taken when it goes, so it goes once.
    reply: Option<String>,
    /// Whether the reply has been settled and saved (`settle`). Always true
    /// for a line made with its text.
    settled: bool,
    /// How many sentences went, which numbers the next: every sentence the
    /// window gets for this line is numbered in the order it got them,
    /// whichever pipeline said it.
    count: u32,
    /// Every sentence sent, in order: what the learner has heard of it.
    said: Vec<SpeechSegment>,
    /// How many of `said` went before the reply was settled.
    early: u32,
    /// When the first sentence went to the window.
    first_sent: Option<Instant>,
}

impl TurnSpeech {
    fn lock(&self) -> std::sync::MutexGuard<'_, SentSpeech> {
        self.sent.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn first_sent(&self) -> Option<Instant> {
        self.lock().first_sent
    }

    /// The reply is written and saved: it goes with the next sentence sent.
    fn settle(&self, reply: &str) {
        let mut sent = self.lock();
        sent.reply = Some(reply.to_owned());
        sent.settled = true;
    }

    /// Every sentence sent so far, in order.
    fn said(&self) -> Vec<SpeechSegment> {
        self.lock().said.clone()
    }

    /// The text of what was said before the reply was settled.
    fn heard_early(&self) -> String {
        let sent = self.lock();
        sent.said[..sent.early as usize]
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether anything was said before the reply was settled.
    fn spoke_early(&self) -> bool {
        self.lock().early > 0
    }

    /// How many sentences the window has been sent.
    fn count(&self) -> u32 {
        self.lock().count
    }
}

impl SpeechSink for TurnSpeech {
    fn segment(&self, segment: SpeechSegment) {
        // Sent under the lock, so sentences from two pipelines can never be
        // numbered or delivered out of order.
        let mut sent = self.lock();
        sent.first_sent.get_or_insert_with(Instant::now);
        let index = sent.count;
        sent.count += 1;
        let text_follows = self.ahead && !sent.settled;
        if text_follows {
            sent.early += 1;
        }
        sent.said.push(segment.clone());
        let reply = if sent.settled { sent.reply.take() } else { None };
        self.broadcast.speak(SpeechStreamEvent {
            session_id: self.session_id.clone(),
            turn: self.turn,
            index,
            reply,
            text: segment.text,
            audio: segment.audio,
            ready_ms: segment.ready_ms,
            words: segment.words,
            phonemes: segment.phonemes,
            text_follows,
        });
    }
}

/// Dispatch a background chunk once this much un-transcribed audio has
/// accumulated, cutting at the quietest point of the trailing window. Kept
/// small so the tail left on the critical path after stop stays short — a
/// Canary tail failure then costs ~2s of Whisper rescue instead of 3-6s.
const STREAM_CHUNK_TARGET_SECS: usize = 6;
const STREAM_CUT_SEARCH_SECS: usize = 3;

/// A pause this long after at least `PAUSE_AFTER_SPEECH_MS` of speech is cut
/// at once, rather than waiting for 6 s to build up. Most answers end in one
/// before the learner presses stop, so what is left to transcribe once they
/// do is the pause, which the VAD skips, and not the last 3-6 s of what they
/// said: on 2026-10-12/13 that took 0.73 s of a slow laptop's 2.7 s wait, and
/// 1.5 s at the 90th percentile. A mid-sentence pause is cut too, between
/// words, which is where `quietest_cut_index` aims anyway.
const PAUSE_CUT_MS: usize = 600;
const PAUSE_AFTER_SPEECH_MS: usize = 1_000;

/// The most one answer may hold, in characters. Kept for the laptop's model:
/// a talk's twelve answers have to fit its 4,096 tokens with Ella's
/// instructions and replies, and its reading time grows with every word.
const ANSWER_CHARS: usize = 800;

/// A spoken answer cut back to `ANSWER_CHARS`: to its last whole sentence
/// that fits, or its last whole word when no sentence ends in time. Typed
/// answers cannot run over (the box stops at 800), and a learner can edit
/// them; a spoken one was refused whole, after it had been transcribed, and
/// on 2026-10-12 a B1 tester lost two 57-second answers that way.
fn within_answer_limit(transcript: &str) -> Option<String> {
    let text = transcript.trim();
    let end = text.char_indices().nth(ANSWER_CHARS)?.0;
    let fits = &text[..end];
    let cut = fits
        .rfind(|c: char| matches!(c, '.' | '?' | '!'))
        .map(|at| at + 1)
        .filter(|at| *at >= end / 2)
        .or_else(|| fits.rfind(char::is_whitespace))
        .unwrap_or(end);
    Some(fits[..cut].trim_end().to_owned())
}

struct StreamChunkOutcome {
    text: String,
    engine: String,
    fell_back: bool,
    /// Why this chunk produced nothing. Kept so a turn where every chunk failed
    /// can report the real cause instead of guessing at the microphone.
    error: Option<String>,
    /// The chunk as it was cut, and the speech left in it after trimming.
    audio_ms: f64,
    speech_ms: f64,
    /// How long speech-to-text took over it, waiting for an earlier chunk
    /// included, and of that the waiting.
    ms: f64,
    queued_ms: Option<f64>,
    attempts: Option<u32>,
    done: Instant,
    /// What was left when the learner stopped, rather than a chunk sent
    /// while they spoke.
    tail: bool,
    /// Cut where the learner paused (`PAUSE_CUT_MS`).
    at_pause: bool,
}

impl StreamChunkOutcome {
    fn piece(&self, trace: &LatencyTrace) -> SttPiece {
        SttPiece {
            part: if self.tail { "tail" } else { "background" },
            audio_ms: self.audio_ms.round() as u64,
            speech_ms: Some(self.speech_ms.round() as u64),
            engine: self.engine.clone(),
            words: self.text.split_whitespace().count(),
            ms: self.ms.round() as u64,
            queued_ms: self.queued_ms.map(|ms| ms.round() as u64),
            attempts: self.attempts,
            done_ms: trace.offset_ms(self.done),
            cut: self.at_pause.then_some("pause"),
        }
    }
}

struct VoiceStream {
    session_id: String,
    sample_rate: u32,
    pending: Vec<i16>,
    total_samples: usize,
    chunks: Vec<thread::JoinHandle<StreamChunkOutcome>>,
}

/// A placement check started after the chat's latest exchange. It runs while
/// Ella speaks and the learner thinks of an answer, and the next turn reads
/// it: see `AppService::placement_closes`.
struct PendingCheck {
    /// How many answers it judged.
    answers: u32,
    verdict: Verdict,
}

enum Verdict {
    Running(thread::JoinHandle<Option<Readiness>>),
    /// Read by a turn that has not been saved yet. Kept, so that if the turn
    /// fails, the answer tried again is judged the same.
    Read(Option<Readiness>),
}

/// The day's practice reminder, when someone is due one
/// (`AppService::practice_nudge`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PracticeNudge {
    /// Who to call by name: none on a laptop several learners share.
    pub name: Option<String>,
    /// Days in a row they have practised up to yesterday: what today keeps.
    pub streak_days: u32,
}

pub struct AppService {
    database: Database,
    engine: Arc<dyn TutorEngine>,
    streams: Mutex<HashMap<String, VoiceStream>>,
    speech: Mutex<Option<Arc<dyn SpeechBroadcast>>>,
    /// At most one per placement chat in progress, by session id.
    placement_checks: Mutex<HashMap<String, PendingCheck>>,
    /// The level check's cut-off (`placement_recheck::cutoff`).
    recheck_cutoff: DateTime<Utc>,
    /// The laptop's learners, one database file each (`crate::profiles`).
    /// `None` keeps the service to the one learner in `database`, as tests do.
    profiles: Option<Profiles>,
    /// Wrong PINs typed, by learner id (`crate::pin`).
    pin_tries: pin::Tries,
    /// Whether this laptop shows the island map (`islands::enabled`).
    island_map: bool,
}

/// What a talk started while the learner owes the level check is refused
/// with, as Ella Mobile's `placement_recheck_required`. The window opens the
/// check instead, so this is only seen by a start it did not route there.
const RECHECK_REQUIRED: &str = "Talk with Ella first so she can check your level.";

impl AppService {
    pub fn new(database: Database, engine: Box<dyn TutorEngine>) -> Self {
        Self {
            database,
            engine: Arc::from(engine),
            streams: Mutex::new(HashMap::new()),
            speech: Mutex::new(None),
            placement_checks: Mutex::new(HashMap::new()),
            recheck_cutoff: placement_recheck::cutoff(),
            profiles: None,
            pin_tries: pin::Tries::default(),
            island_map: islands::enabled(),
        }
    }

    /// The service with the island map shown or not, whatever the switch
    /// says, for tests.
    #[cfg(test)]
    pub fn with_island_map(mut self, shown: bool) -> Self {
        self.island_map = shown;
        self
    }

    /// The service with every learner on the laptop to choose from, `database`
    /// being the one open in `profiles` now.
    pub fn with_profiles(mut self, profiles: Profiles) -> Self {
        self.profiles = Some(profiles);
        self
    }

    /// The service with the level check's cut-off at `cutoff` instead.
    #[cfg(test)]
    fn with_recheck_cutoff(mut self, cutoff: &str) -> Self {
        self.recheck_cutoff = placement_recheck::parse_cutoff(cutoff).expect("an RFC 3339 cut-off");
        self
    }

    /// The cut-off of the level check the learner owes now, if they owe one
    /// (`placement_recheck`). Only while Ella can read a level: without a
    /// model the check could never finish, and every other talk would wait
    /// on it for good.
    fn recheck_due(&self) -> EllaResult<Option<String>> {
        if Utc::now() < self.recheck_cutoff || !self.engine.judges() {
            return Ok(None);
        }
        let before = placement_recheck::label(&self.recheck_cutoff);
        Ok(self.database.placement_recheck_due(&before)?.then_some(before))
    }

    /// Refuses a talk while the level check is owed: it comes first.
    fn check_first(&self) -> EllaResult<()> {
        match self.recheck_due()? {
            Some(_) => Err(EllaError::Conflict(RECHECK_REQUIRED.into())),
            None => Ok(()),
        }
    }

    /// Whether a placement chat for a learner placed already is the level
    /// check: it is while one is owed, the only time a placed learner is
    /// offered the placement chat.
    fn placement_is_recheck(&self) -> EllaResult<bool> {
        Ok(self.database.placed()? && self.recheck_due()?.is_some())
    }

    /// Called from the app's exit event: Tauri never drops managed state, so
    /// this is the only point at which the engine's processes and GPU buffers
    /// can be released, and the only point at which the whole of the
    /// database's write-ahead log is folded into `ella.sqlite3`.
    ///
    /// The checkpoint goes first because it is quick and the engine can take
    /// seconds to let go. Both are safe to run twice, which they are on every
    /// ordinary quit: the exit event calls this, and then Tauri's resource
    /// cleanup drops `EngineShutdownGuard`, which calls it again. The Windows
    /// updater skips the exit event, so there only the guard calls it.
    pub fn shutdown(&self) {
        if let Err(error) = self.database.checkpoint() {
            // Nothing is lost: every commit is already durable in the log.
            // The next launch reads it back from there, and a later
            // checkpoint (at the latest, the next quit) folds it in.
            eprintln!("[database] shutdown: could not fold the write-ahead log into ella.sqlite3: {error}");
        }
        self.engine.shutdown();
    }

    /// Hand the service somewhere to push sentences as they are synthesized.
    /// Called once, after the window exists.
    pub fn set_speech_broadcast(&self, broadcast: Arc<dyn SpeechBroadcast>) {
        *self
            .speech
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(broadcast);
    }

    fn speech_broadcast(&self) -> Option<Arc<dyn SpeechBroadcast>> {
        self.speech
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Where one turn's sentences go on their way to the window, when there is
    /// a window to send them to.
    fn turn_speech(&self, session_id: &str, turn: u32, reply: Option<&str>) -> Option<Arc<TurnSpeech>> {
        self.speech_broadcast().map(|broadcast| {
            Arc::new(TurnSpeech {
                broadcast,
                session_id: session_id.to_owned(),
                turn,
                ahead: false,
                sent: Mutex::new(SentSpeech {
                    reply: reply.map(str::to_owned),
                    settled: true,
                    ..SentSpeech::default()
                }),
            })
        })
    }

    /// `turn_speech` for a reply not written yet, so the engine can say a free
    /// talk's statements while the laptop writes it (early speech). Its text
    /// goes once the turn is saved (`TurnSpeech::settle`). For any other
    /// reply nothing is sent before then, and the window gets exactly what
    /// `turn_speech` with the text would have sent it.
    fn turn_speech_ahead(&self, session_id: &str, turn: u32) -> Option<Arc<TurnSpeech>> {
        self.speech_broadcast().map(|broadcast| {
            Arc::new(TurnSpeech {
                broadcast,
                session_id: session_id.to_owned(),
                turn,
                ahead: true,
                sent: Mutex::new(SentSpeech::default()),
            })
        })
    }

    /// Closes the signed-in learner's word and news talks left open on an
    /// earlier day, and says how many it closed. Such a talk is over: its
    /// revise answers, or its news, count on the day it began, so it is never
    /// taken up again (Ella Mobile's `finishLeftOpen`). The window asks when Home is shown, never
    /// on a snapshot read, which a talk under way can cause: one open in the
    /// window is never closed under it. A database that cannot be written
    /// closes none, and Home carries on.
    pub fn finish_own_talks_left_open(&self) -> EllaResult<usize> {
        if self.database.signed_in_learner()?.is_none() {
            return Ok(0);
        }
        Ok(self.database.finish_own_talks_before(&today()).unwrap_or_else(|error| {
            eprintln!("[talk] could not close the word, news and Guess it talks left open on earlier days: {error}");
            0
        }))
    }

    /// Everything the window needs to draw. Signed out, the only learner
    /// data in it is `saved_learner`, the name and colour the welcome-back
    /// step greets them with; their talks and figures wait for "Log in".
    pub fn bootstrap(&self) -> EllaResult<AppSnapshot> {
        let saved = self.database.learner()?;
        let saved_learner = saved.as_ref().map(|(learner, _)| LearnerProfile::from(learner));
        let learner = saved.and_then(|(learner, signed_in)| signed_in.then_some(learner));
        let (recent_sessions, progress, standing) = if learner.is_some() {
            (
                self.database.recent_sessions(5)?,
                self.database.progress()?,
                Some(self.standing()?),
            )
        } else {
            (Vec::new(), LearnerProgress::default(), None)
        };
        let (topics, tomorrow_topic) = self.offering(learner.as_ref())?;
        let word = match &learner {
            Some(_) => self.word_today().unwrap_or_else(|error| {
                eprintln!("[word] could not tell today's word: {error}");
                None
            }),
            None => None,
        };
        let news = match &learner {
            Some(_) => self.news_today().unwrap_or_else(|error| {
                eprintln!("[news] could not tell today's story: {error}");
                None
            }),
            None => None,
        };
        let word_builder = match &learner {
            Some(_) => self.word_builder().map(Some).unwrap_or_else(|error| {
                eprintln!("[word] could not count the learner's level words: {error}");
                None
            }),
            None => None,
        };
        let mut lesson = None;
        let mut talks_to_lesson = None;
        let mut words = None;
        let mut placement_recheck_due = false;
        let mut path = None;
        let mut quests = None;
        let mut shells = None;
        let mut pet = None;
        let mut streak_goal = None;
        let mut onboarding_answers = None;
        if let Some(learner) = &learner {
            if self.island_map {
                onboarding_answers = self.database.onboarding_answers().map(Some).unwrap_or_else(|error| {
                    eprintln!("[intro] could not read the learner's answers: {error}");
                    None
                });
                path = self.island_path(learner).unwrap_or_else(|error| {
                    eprintln!("[islands] could not work out the island path: {error}");
                    None
                });
                quests = self.quests_today(learner).unwrap_or_else(|error| {
                    eprintln!("[quests] could not work out the day's quests: {error}");
                    None
                });
                shells = self.shells_had().map(Some).unwrap_or_else(|error| {
                    eprintln!("[quests] could not count the learner's shells: {error}");
                    None
                });
                pet = self.home_pet().unwrap_or_else(|error| {
                    eprintln!("[pets] could not read the learner's pet: {error}");
                    None
                });
                streak_goal = self.goal_shown().map(Some).unwrap_or_else(|error| {
                    eprintln!("[streak goals] could not read the learner's goal: {error}");
                    None
                });
            }
            placement_recheck_due = self.recheck_due().map(|due| due.is_some()).unwrap_or_else(|error| {
                eprintln!("[placement] could not tell whether a level check is owed: {error}");
                false
            });
            words = self.learner_words(learner).map(Some).unwrap_or_else(|error| {
                eprintln!("[words] could not count the learner's words: {error}");
                None
            });
            talks_to_lesson = self.talks_to_lesson().unwrap_or_else(|error| {
                eprintln!("[lesson] could not count the talks to the next lesson: {error}");
                None
            });
            // Today's talk is Ella's lesson, once she has one ready.
            let ready = self.lesson_now(learner, topics.first()).unwrap_or_else(|error| {
                eprintln!("[lesson] could not tell whether a lesson is ready: {error}");
                None
            });
            if let Err(error) = self.prepare_next_talk(
                learner,
                recent_sessions.is_empty(),
                placement_recheck_due,
                topics.first(),
                ready.as_ref().map(|(_, ask)| ask),
            ) {
                eprintln!("[engines] could not tell what to get ready next: {error}");
            }
            lesson = ready.zip(topics.first().cloned()).map(|((plan, _), topic)| MentorLesson {
                title: plan.target.skill.label.clone(),
                detail: lesson::detail(&plan),
                topic,
                overdue: plan.overdue,
                step: self.lesson_step(&plan),
            });
        }
        let profiles = self.profiles().unwrap_or_else(|error| {
            eprintln!("[profiles] could not list the learners: {error}");
            Vec::new()
        });
        let guess = learner.is_some() && self.guess_open();
        let chain = learner.is_some() && self.chain_open();
        Ok(AppSnapshot {
            topics,
            tomorrow_topic,
            learner,
            saved_learner,
            profiles,
            recent_sessions,
            progress,
            standing,
            lesson,
            talks_to_lesson,
            word,
            news,
            word_builder,
            words,
            placement_recheck_due,
            guess,
            chain,
            path,
            quests,
            shells,
            pet,
            streak_goal,
            onboarding_answers,
            engine_status: self.engine.status(),
        })
    }

    /// Where `learner` is on the island map (`islands::path`). Shown it for
    /// the first time, they step onto the first island here; having crossed
    /// one, onto the next, should it not be stepped onto yet.
    fn island_path(&self, learner: &Learner) -> EllaResult<Option<islands::PathView>> {
        let turns = self.database.spoken_turns()?;
        let yours = vocab::yours_count(&turns, first_name(&learner.name));
        let mut rows = self.database.islands()?;
        if let Some((island, words)) = islands::to_step_onto(&rows, yours) {
            self.database.enter_island(island, words)?;
            rows = self.database.islands()?;
        }
        let Some((index, here)) = islands::here(&rows) else {
            return Ok(None);
        };
        let talks = self.database.talks_since(here.entered_seq, islands::finished_only(index))?;
        Ok(islands::path(&rows, yours, &talks, self.lesson_now_on_map()?, self.islands_offered()?))
    }

    /// Where the learner is with Ella's lessons, as Home shows it: a lesson
    /// ready only while she can teach it, as `lesson_now` offers it.
    fn lesson_now_on_map(&self) -> EllaResult<islands::LessonNow> {
        if !self.engine.teaches_lessons() {
            return Ok(islands::LessonNow::default());
        }
        let (position, _) = self.placement()?;
        let (plan, cadence) = self.lesson_state(&position)?;
        Ok(islands::LessonNow {
            ready: plan.is_some(),
            talks_left: lesson::talks_to_lesson(plan.as_ref(), &cadence),
        })
    }

    /// What the islands' goals can ask of the learner: News talk where it
    /// opens for them (from A2, `news::opens_for`, as Home's card and
    /// `start_news` ask), as Mobile's `canStart`; otherwise Word builder
    /// stands in.
    fn islands_offered(&self) -> EllaResult<islands::Offered> {
        let (position, _) = self.placement()?;
        Ok(islands::Offered { news: news::opens_for(&position.level) })
    }

    /// Crosses the island the learner is on, should the talk `session_id`
    /// that has just been assessed leave its path walked and every goal met
    /// (`islands::crossing`). Asked after the assessment, which is what
    /// counts a lesson taken. Any failure costs the crossing for now, never
    /// the talk: the next talk that could cross tries again.
    ///
    /// Only for the talk just assessed, never from a snapshot read: the window
    /// reads one as a talk ends, before it is assessed, and others while one
    /// is under way. A crossing made there would go to the talk before, so the
    /// learner would not hear of it, and their talk would count twice.
    fn cross_island_after(&self, session_id: &str) {
        if !self.island_map {
            return;
        }
        if let Err(error) = self.try_cross_island(session_id) {
            eprintln!("[islands] could not see whether the island is crossed: {error}");
        }
    }

    fn try_cross_island(&self, session_id: &str) -> EllaResult<()> {
        let Some(learner) = self.database.signed_in_learner()? else {
            return Ok(());
        };
        if self.database.island_crossing(session_id)?.is_some() {
            return Ok(());
        }
        let chain_talk = self.chain_talk_of(session_id)?;
        if !may_cross_island(&self.database.session(session_id)?, chain_talk.as_ref()) {
            return Ok(());
        }
        let rows = self.database.islands()?;
        // Before the map has been shown there is no island to cross.
        let Some((index, here)) = islands::here(&rows) else {
            return Ok(());
        };
        let talks = self.database.talks_since(here.entered_seq, islands::finished_only(index))?;
        let offered = self.islands_offered()?;
        let ended = self.database.session_curriculum(session_id)?.kind.unwrap_or_else(|| "talk".into());
        // The words take reading every answer, so only for a talk that could be the one.
        if !islands::walked_and_talked(&rows, &talks, offered, &ended) {
            return Ok(());
        }
        let yours = vocab::yours_count(&self.database.spoken_turns()?, first_name(&learner.name));
        if let Some(cross) = islands::crossing(&rows, yours, &talks, offered, &ended) {
            if self.database.cross_island(session_id, &cross)? && cross.crossing.lap.unwrap_or(1) <= 1 {
                self.keep_island_chest(cross.island);
            }
        }
        Ok(())
    }

    /// The chest on the card of the island with id `island`, crossed for the
    /// first time (`quests::island_chest`): its shells and a bonus at random,
    /// kept by the island, so each is earned once. A lap of Andaman after the
    /// first opens none, as on Mobile. A failure costs the chest, never the
    /// crossing.
    fn keep_island_chest(&self, island: u32) {
        let chest = quests::island_chest(roll());
        let now = chrono::Utc::now().to_rfc3339();
        let of = island.to_string();
        let kept = self
            .database
            .keep_shells(quests::ISLAND_REASON, &of, chest.shells, &now)
            .and_then(|_| self.database.keep_shells(quests::CHEST_REASON, &of, chest.bonus, &now));
        if let Err(error) = kept {
            eprintln!("[quests] could not keep the island's chest: {error}");
        }
    }

    /// What the chest on the card of the island with id `island` held, as
    /// kept when it was crossed, and its souvenir for a learner who had a pet
    /// by then (`pets::chest_souvenir`); `None` for a crossing that opened
    /// none.
    fn island_chest_of(&self, island: u32) -> EllaResult<Option<quests::IslandChest>> {
        let of = island.to_string();
        let shells = self.database.kept_shells(quests::ISLAND_REASON, &of)?;
        let Some(shells) = shells else {
            return Ok(None);
        };
        let bonus = self.database.kept_shells(quests::CHEST_REASON, &of)?;
        let souvenir = match self.database.shells_kept_at(quests::ISLAND_REASON, &of)? {
            Some(crossed_at) => pets::chest_souvenir(island, self.database.pet()?.as_ref(), crossed_at),
            None => None,
        };
        Ok(Some(quests::IslandChest { shells, bonus: bonus.unwrap_or(0), souvenir }))
    }

    /// What the learner can do today, which their quests are chosen from
    /// (`quests::choose_quests`): XP, which every learner sees; Today's word,
    /// always there, and always Word builder, which revises; and News talk
    /// where it opens for them, as Home's card asks.
    fn quests_able(&self) -> EllaResult<quests::Able> {
        let (position, _) = self.placement()?;
        Ok(quests::Able { xp: true, word: true, revises: true, news: news::opens_for(&position.level) })
    }

    /// `learner`'s quests for `day`: those kept, or, the first time the day
    /// is asked about, three chosen now and kept. The dice are the learner's
    /// by when they joined, which never changes: Desktop's learners have no
    /// id of their own. With when all were first seen done.
    fn day_quests(&self, learner: &Learner, day: &str) -> EllaResult<(Vec<quests::Quest>, Option<String>)> {
        let (kept, done) = match self.database.day_quests(day)? {
            Some(kept) => kept,
            None => {
                let chosen =
                    quests::choose_quests(self.quests_able()?, &mut quests::dice_for(&learner.created_at, day));
                let text = serde_json::to_string(&chosen)
                    .map_err(|error| EllaError::Conflict(format!("could not keep the day's quests: {error}")))?;
                self.database.keep_day_quests(day, &text, &chrono::Utc::now().to_rfc3339())?
            }
        };
        Ok((quests::read_quests(&kept), done))
    }

    /// `day`'s quests as its talks leave them, and its chest: open once its shells are kept, else ready once all are done,
    /// which is kept the first time it is seen, so yesterday's can still be
    /// opened. Today's news quest is today's word while Home has no story to
    /// talk about (`quests::as_doable`).
    fn quests_standing(
        &self,
        learner: &Learner,
        day: &str,
    ) -> EllaResult<(quests::QuestsView, Vec<quests::Quest>)> {
        let (kept, done) = self.day_quests(learner, day)?;
        let talks: Vec<quests::DayTalk> = self.database.day_talks(day)?.into_iter().map(|(_, talk)| talk).collect();
        let kept = if day == today() {
            let revises = self.quests_able()?.revises;
            quests::as_doable(kept, &talks, self.news_today()?.is_some(), revises)
        } else {
            kept
        };
        let xp = self.database.xp_on(day, &[])?;
        let opened = self.database.kept_shells(quests::QUEST_REASON, day)?;
        let view = quests::standing(day, &kept, &talks, xp, opened);
        if view.chest.state == quests::ChestState::Ready && done.is_none() {
            self.database.quests_done(day, &chrono::Utc::now().to_rfc3339())?;
        }
        Ok((view, kept))
    }

    /// Home's quests today, with the island map on; `None` signed out, and
    /// while the map is switched off.
    fn quests_today(&self, learner: &Learner) -> EllaResult<Option<quests::QuestsView>> {
        if !self.island_map {
            return Ok(None);
        }
        Ok(Some(self.quests_standing(learner, &today())?.0))
    }

    /// The shells the learner has: those they start with, and every one
    /// earned or spent since (`pets::shells_of`).
    fn shells_had(&self) -> EllaResult<u32> {
        let had = pets::shells_of(self.database.shells_kept()?);
        Ok(u32::try_from(had.max(0)).unwrap_or(u32::MAX))
    }

    /// The learner's pet as Home shows it (`pets::home_pet`); `None` before
    /// they choose one.
    fn home_pet(&self) -> EllaResult<Option<pets::HomePet>> {
        let Some(pet) = self.database.pet()? else {
            return Ok(None);
        };
        let (position, _) = self.placement()?;
        Ok(Some(pets::home_pet(&pet, &position)))
    }

    /// What the talk `session_id` that has just been assessed earned, in
    /// shells, and how it grew the learner's pet, as Ella Mobile's talk end
    /// works them out (`pets::earnings`): kept by the talk, so asked again it
    /// keeps nothing more. Only a talk begun today, the laptop's own day,
    /// and one the learner spoke in; never a placement. A failure costs the
    /// shells and the growing, never the talk.
    fn pet_after(&self, session_id: &str) {
        if !self.island_map {
            return;
        }
        if let Err(error) = self.try_pet_after(session_id) {
            eprintln!("[pets] could not keep what the talk earned: {error}");
        }
    }

    fn try_pet_after(&self, session_id: &str) -> EllaResult<()> {
        if self.database.signed_in_learner()?.is_none() {
            return Ok(());
        }
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() == Some(PLACEMENT_KIND) {
            return Ok(());
        }
        let Some(assessment) = meta.assessment.as_deref().map(read_assessment).transpose()? else {
            return Ok(());
        };
        // By the day the talk ended, wherever it began: one begun yesterday
        // and finished today earns today, as Mobile's talk end pays it. A
        // talk that ended on another day, asked about again, earns nothing.
        let day = today();
        let talks = self.database.ended_talks(&day)?;
        if !talks.iter().any(|(id, _)| id == session_id) {
            return Ok(());
        }
        let support = turned_to_support(&self.database.session(session_id)?);
        // Today counted before this talk when another talk that ended today
        // did, as Mobile's `countedBefore` has it: a placement, a talk that
        // turned to support and one left open aside. The next talk then
        // shows the milestone this one would have used up.
        let mut counted_before = false;
        for (id, talk) in talks.iter().filter(|(id, _)| id != session_id) {
            if talk.kind.as_deref() != Some(PLACEMENT_KIND) && !turned_to_support(&self.database.session(id)?) {
                counted_before = true;
                break;
            }
        }
        let days: Vec<String> = self.database.progress()?.days.into_iter().map(|day| day.day).collect();
        let milestone = if support || !days.contains(&day) {
            None
        } else {
            pets::milestone_reached(
                crate::desktop_settings::streak_days(&days, Local::now().date_naive()),
                counted_before,
            )
        };
        let now_at = position_of(&assessment.standing);
        let crossed = self
            .database
            .island_crossing(session_id)?
            .filter(|(_, lap, _)| lap.unwrap_or(1) <= 1)
            .map(|(island, _, _)| island);
        let talk = pets::TalkDone {
            id: session_id.to_owned(),
            kind: meta.kind.clone(),
            counted: self.database.session_counted(session_id)?,
            support,
            crossed,
            level_up: now_at
                .as_ref()
                .filter(|_| assessment.advanced == Some(Advance::Level))
                .map(|position| position.level.clone()),
            milestone,
        };
        let now = Utc::now().to_rfc3339();
        for earning in pets::earnings(&talk, &day) {
            self.database.keep_talk_shells(session_id, earning.reason, &earning.of, earning.shells, &now)?;
        }
        // A talk that finished a step grows the pet, by the step it finished.
        if assessment.advanced.is_some() {
            if let Some(finished) = now_at.as_ref().and_then(pets::step_before) {
                self.database.pet_grew(session_id, &finished, &now)?;
            }
        }
        Ok(())
    }

    /// Pays the streak goals the talk `session_id`, just completed, has
    /// reached (`streak_goals::goals_reached`): as it is completed, not once
    /// it is scored, so a talk the app is closed on before its scoring pays
    /// all the same. Every goal kept for the run that the run has reached,
    /// not only the one in force, so a goal set over one reached before the
    /// talk ended leaves that one paid. Kept by the run and the goal, so each
    /// comes once. Only with the island map on, for a talk the learner spoke
    /// in that made today count; never a placement, nor a talk that turned to
    /// support. A failure costs the shells, never the talk.
    fn goals_after(&self, session_id: &str) {
        if !self.island_map {
            return;
        }
        if let Err(error) = self.try_goals_after(session_id) {
            eprintln!("[streak goals] could not keep what the talk earned: {error}");
        }
    }

    fn try_goals_after(&self, session_id: &str) -> EllaResult<()> {
        if self.database.signed_in_learner()?.is_none() {
            return Ok(());
        }
        if self.database.session_curriculum(session_id)?.kind.as_deref() == Some(PLACEMENT_KIND) {
            return Ok(());
        }
        let day = today();
        if !self.database.ended_talks(&day)?.iter().any(|(id, _)| id == session_id) {
            return Ok(());
        }
        if turned_to_support(&self.database.session(session_id)?) {
            return Ok(());
        }
        let (run, _, _) = self.goal_standing()?;
        let Some(start) = run.start.map(|start| start.format("%Y-%m-%d").to_string()) else {
            return Ok(());
        };
        let talked: Vec<String> = self.database.progress()?.days.into_iter().map(|day| day.day).collect();
        if !talked.contains(&day) {
            return Ok(());
        }
        let now = Utc::now().to_rfc3339();
        for days in streak_goals::goals_reached(&self.database.streak_goals_of(&start)?, run.days) {
            if let Some(shells) = streak_goals::goal_shells(days) {
                self.database.keep_talk_shells(
                    session_id,
                    streak_goals::GOAL_REASON,
                    &streak_goals::goal_ref(&start, days),
                    shells,
                    &now,
                )?;
            }
        }
        Ok(())
    }

    /// The learner's run of days talked, the goal kept last for it, and where
    /// they stand with it (`streak_goals::standing`), by the laptop's day.
    fn goal_standing(&self) -> EllaResult<(streak_goals::Run, Option<u32>, streak_goals::GoalStanding)> {
        let days: Vec<String> = self.database.progress()?.days.into_iter().map(|day| day.day).collect();
        let run = streak_goals::run_of(&days, Local::now().date_naive());
        let latest = match run.start {
            Some(start) => self.database.streak_goal(&start.format("%Y-%m-%d").to_string())?,
            None => None,
        };
        Ok((run, latest, streak_goals::standing(latest, run.days)))
    }

    /// Where the learner stands with their goal as Home is sent it: asked
    /// for none while the last talk they finished turned to support, as
    /// Mobile's recap of such a talk hands no ask; the next talk's does.
    /// Onboarding's placement chat counts: one that turned to support skips
    /// the streak goal page, as Mobile's first talk does (#818).
    fn goal_shown(&self) -> EllaResult<streak_goals::GoalStanding> {
        let (_, _, mut standing) = self.goal_standing()?;
        if standing.ask {
            let talks = self.database.ended_talks(&today())?;
            if let Some((id, _)) = talks.last() {
                if turned_to_support(&self.database.session(id)?) {
                    standing.ask = false;
                }
            }
        }
        Ok(standing)
    }

    /// Sets the learner's streak goal to `days`, 0 being "Not now", as Ella
    /// Mobile's route does (`streak_goals::may_set`): only with the island
    /// map on, on a streak, and to one of the goals offered. Answers with
    /// where they stand after.
    pub fn set_streak_goal(&self, days: u32) -> EllaResult<streak_goals::GoalStanding> {
        if !self.island_map {
            return Err(EllaError::NotFound("There are no streak goals here yet.".into()));
        }
        self.database
            .signed_in_learner()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))?;
        let (run, latest, _) = self.goal_standing()?;
        if streak_goals::may_set(latest, run.days, days)? {
            if let Some(start) = run.start {
                self.database
                    .keep_streak_goal(&start.format("%Y-%m-%d").to_string(), days, &Utc::now().to_rfc3339())?;
            }
        }
        Ok(self.goal_standing()?.2)
    }

    /// The pet's page (`pets::page`), with the island map on.
    pub fn pet_page(&self) -> EllaResult<pets::PetPage> {
        self.pets_shown()?;
        let pet = self.database.pet()?;
        let (position, _) = self.placement()?;
        Ok(pets::page(
            self.database.shells_kept()?,
            pet.as_ref(),
            &position,
            &self.database.bought()?,
            &self.pets_earned()?,
        ))
    }

    /// Makes `animal` the friend with the learner (`pets::choose`): their
    /// first, any they have met, or a new one from an island they have
    /// reached; `meet_only` adds one without switching. Answers with the
    /// page, and how a friend they came back to grew while it was away.
    pub fn choose_pet(&self, animal: &str, meet_only: bool) -> EllaResult<pets::PetPage> {
        self.pets_shown()?;
        let pet = self.database.pet()?;
        let reached = self.pets_earned()?.island;
        let now = Utc::now().to_rfc3339();
        let mut grew_away = None;
        match pets::choose(pet.as_ref(), animal.trim(), meet_only, reached)? {
            pets::Choice::First => {
                self.database.choose_pet(animal.trim(), &now)?;
            }
            pets::Choice::Nothing => {}
            pets::Choice::Back(away) => {
                self.database.switch_pet(animal.trim(), false, &now)?;
                grew_away = away;
            }
            pets::Choice::Meet { switch } => {
                self.database.switch_pet(animal.trim(), !switch, &now)?;
            }
        }
        Ok(pets::PetPage { grew_away, ..self.pet_page()? })
    }

    /// Buys `item` in the shop, which the pet then wears at once
    /// (`pets::buy`); a thing already the learner's is put on, spending
    /// nothing. Answers with the page.
    pub fn buy_for_pet(&self, item: &str) -> EllaResult<pets::PetPage> {
        self.pets_shown()?;
        let item = item.trim();
        let (spend, wears) = pets::buy(
            self.database.pet()?.as_ref(),
            item,
            self.database.shells_kept()?,
            &self.database.bought()?,
        )?;
        let now = Utc::now().to_rfc3339();
        self.database.dress_pet(&wears, spend.map(|price| (item, price)), &now)?;
        self.pet_page()
    }

    /// Puts `item`, a thing of the learner's, on their pet in its slot; or,
    /// with no item, takes off what is in `slot` (`pets::wear`). Answers
    /// with the page.
    pub fn wear_on_pet(&self, item: Option<&str>, slot: Option<&str>) -> EllaResult<pets::PetPage> {
        self.pets_shown()?;
        let wears = pets::wear(
            self.database.pet()?.as_ref(),
            item.map(str::trim),
            slot.map(str::trim),
            &self.database.bought()?,
            &self.pets_earned()?,
        )?;
        let now = Utc::now().to_rfc3339();
        self.database.dress_pet(&wears, None, &now)?;
        self.pet_page()
    }

    /// Refused while the island map is off, as Mobile has no page for a
    /// learner pets are not shown to; and signed out.
    fn pets_shown(&self) -> EllaResult<()> {
        if !self.island_map {
            return Err(EllaError::NotFound("There are no friends here yet.".into()));
        }
        self.database
            .signed_in_learner()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))?;
        Ok(())
    }

    /// How far the learner has come, for the friends to meet and the
    /// closet's earned things: the furthest island reached, those crossed,
    /// and their longest run of days talked.
    fn pets_earned(&self) -> EllaResult<pets::Earned> {
        let rows = self.database.islands()?;
        let days: Vec<String> = self.database.progress()?.days.into_iter().map(|day| day.day).collect();
        Ok(pets::Earned {
            island: islands::reached(&rows).unwrap_or(0),
            crossed: rows.iter().filter(|row| row.crossed).map(|row| row.island).collect(),
            streak: pets::longest_run(&days),
        })
    }

    /// Today's quests as the talk `session_id` leaves them, and the ones it
    /// finished, for its recap, as Ella Mobile's `questsAtEnd` works them
    /// out: those done with all of today's talks and XP and not without this
    /// talk's. Today's, so a talk taken up again on a later day, or after
    /// another, says what it finished then. The window asks once, as the talk
    /// ends. `None` with the map off, for a level check, for a talk the
    /// learner never spoke in, and for one Ella turned to support, whose
    /// recap is no place for a chest: it still counts, and the next talk's
    /// recap says what it finished, as on Mobile.
    pub fn talk_quests(&self, session_id: &str) -> EllaResult<Option<quests::QuestsAfterTalk>> {
        if !self.island_map {
            return Ok(None);
        }
        let Some(learner) = self.database.signed_in_learner()? else {
            return Ok(None);
        };
        if !self.database.spoke_in(session_id)? {
            return Ok(None);
        }
        if self.database.session_curriculum(session_id)?.kind.as_deref() == Some(PLACEMENT_KIND) {
            return Ok(None);
        }
        if turned_to_support(&self.database.session(session_id)?) {
            return Ok(None);
        }
        let day = today();
        let talks = self.database.day_talks(&day)?;
        // Today's other talks, up to the last whose recap showed the quests:
        // those Ella turned to support after it are shown with this one.
        let others: Vec<&(String, quests::DayTalk)> = talks.iter().filter(|(id, _)| id != session_id).collect();
        let mut support = Vec::with_capacity(others.len());
        for (id, _) in &others {
            support.push(turned_to_support(&self.database.session(id)?));
        }
        let shown = support.iter().rposition(|turned| !turned).map_or(0, |at| at + 1);
        let before: Vec<quests::DayTalk> = others[..shown].iter().map(|(_, talk)| talk.clone()).collect();
        let mut without = vec![session_id];
        without.extend(others[shown..].iter().map(|(id, _)| id.as_str()));
        let after: Vec<quests::DayTalk> = talks.iter().map(|(_, talk)| talk.clone()).collect();
        let (view, kept) = self.quests_standing(&learner, &day)?;
        let finished = quests::finished_by(
            &kept,
            &before,
            self.database.xp_on(&day, &without)?,
            &after,
            self.database.xp_on(&day, &[])?,
        );
        Ok(Some(quests::QuestsAfterTalk { view, finished }))
    }

    /// Opens the chest of `day`'s quests, once they are all done: its
    /// shells, rolled now and kept by the day, so opened again it holds what
    /// it held the first time. Today's, or yesterday's for a learner whose
    /// day ended as they tapped it; one from before that has gone. Refused,
    /// with what to do, while a quest is still to do.
    pub fn open_quest_chest(&self, day: &str) -> EllaResult<quests::ChestOpened> {
        if !self.island_map {
            return Err(EllaError::NotFound("There are no daily quests here yet.".into()));
        }
        let learner = self
            .database
            .signed_in_learner()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))?;
        let today = today();
        if !quests::chest_still_open(day, &today) {
            return Err(EllaError::Conflict("That chest has gone: quests start again each day.".into()));
        }
        let finish_first = || EllaError::Conflict("Finish all three quests first.".into());
        let Some((_, done_at)) = self.database.day_quests(day)? else {
            return Err(finish_first());
        };
        let mut done = done_at.is_some();
        let mut view = None;
        if day == today {
            let (now, _) = self.quests_standing(&learner, day)?;
            done |= now.chest.state != quests::ChestState::Locked;
            view = Some(now);
        }
        if !done {
            return Err(finish_first());
        }
        self.database.keep_shells(
            quests::QUEST_REASON,
            day,
            quests::daily_chest_shells(roll()),
            &chrono::Utc::now().to_rfc3339(),
        )?;
        let shells = self.database.kept_shells(quests::QUEST_REASON, day)?.ok_or_else(finish_first)?;
        let quests = view.map(|view| quests::QuestsView {
            chest: quests::Chest { state: quests::ChestState::Open, shells: Some(shells) },
            ..view
        });
        Ok(quests::ChestOpened { shells, total: self.shells_had()?, quests })
    }

    /// The island the talk `session_id` crossed, for the recap's card; `None`
    /// when it crossed none, and while the map is switched off.
    pub fn island_crossing(&self, session_id: &str) -> EllaResult<Option<islands::Crossing>> {
        if !self.island_map {
            return Ok(None);
        }
        let Some((id, lap, stats)) = self.database.island_crossing(session_id)? else {
            return Ok(None);
        };
        let Some(index) = islands::ISLANDS.iter().position(|island| island.id == id) else {
            return Ok(None);
        };
        Ok(Some(islands::Crossing {
            island: index,
            name: islands::ISLANDS[index].name.to_owned(),
            stats: islands::kept_stats(Some(&stats)),
            lap,
            unlocks: islands::ISLANDS[index].game.map(str::to_owned),
            // A later lap of Andaman shows no chest: its shells were the first's.
            chest: if lap.unwrap_or(1) <= 1 { self.island_chest_of(id)? } else { None },
            friend: pets::friend_waiting(self.database.pet()?.as_ref(), index, lap),
        }))
    }

    /// What the talk `session_id` earned in shells and how it grew the pet,
    /// for its recap, as Mobile's talk end says them (`pets::TalkPet`): read
    /// from what the talk kept, so asked again it says the same. `None` while
    /// the map is switched off.
    pub fn talk_pet(&self, session_id: &str) -> EllaResult<Option<pets::TalkPet>> {
        if !self.island_map {
            return Ok(None);
        }
        let rows = self.database.talk_shells(session_id)?;
        // What a chest on the card of the island this talk crossed holds is
        // left out of what the learner has, until it is opened there.
        let chest = match self.island_crossing(session_id)?.and_then(|crossing| crossing.chest) {
            Some(chest) => i64::from(chest.shells) + i64::from(chest.bonus),
            None => 0,
        };
        let kept = self.database.shells_kept_through(session_id)?.unwrap_or(0);
        let shells = pets::talk_shells(&rows, kept, chest);
        let (pet_grew, pet_next) = match (self.database.talk_growth(session_id)?, self.database.pet()?) {
            (Some((finished, through)), Some(pet)) => pets::grown_by_talk(&pet, through, &finished),
            _ => (None, None),
        };
        Ok(Some(pets::TalkPet { shells, pet_grew, pet_next }))
    }

    /// Today's word, for Home's daily card: the one the learner's word talk
    /// teaches today, until they have played it today. Then the card leaves
    /// Home, as on the phone.
    fn word_today(&self) -> EllaResult<Option<WordShown>> {
        let today = today();
        if self.database.word_played_on(&today)? {
            return Ok(None);
        }
        Ok(Some(self.word_on(&today)?.shown()))
    }

    /// The word talk the learner would start on `today`, at their level: the
    /// same word all day, and a new one on each day they play (`words::plan_word`),
    /// with the earlier words due again after it (`word_cards::revise_words`).
    fn word_on(&self, today: &str) -> EllaResult<WordTalk> {
        let (position, _) = self.placement()?;
        let talk = words::plan_word(&position.level, &self.database.words_before(today)?);
        let history = word_cards::word_days(self.database.word_history()?);
        let revise = word_cards::revise_words(&history, today, &talk.word);
        Ok(WordTalk { revise, ..talk })
    }

    /// How far the learner is through their level's words today, for Home's
    /// Word builder card and My words (`word_cards::word_builder`).
    fn word_builder(&self) -> EllaResult<word_cards::WordBuilder> {
        let (position, _) = self.placement()?;
        let history = word_cards::word_days(self.database.word_history()?);
        Ok(word_cards::word_builder(&history, &today(), &position.level))
    }

    /// The recap's card of today's words for a word talk that revised earlier
    /// ones (`word_cards::words_recap`), counted at the level the talk began
    /// at, on the day it began: a level changed by another talk meanwhile
    /// does not move it.
    fn words_recap(&self, session_id: &str, talk: &WordTalk) -> EllaResult<Option<word_cards::WordsRecap>> {
        if talk.revise.is_empty() {
            return Ok(None);
        }
        let level = match self.database.session_curriculum(session_id)?.level_code {
            Some(level) => level,
            None => self.placement()?.0.level,
        };
        let history = word_cards::word_days(self.database.word_history()?);
        let day = history
            .iter()
            .find(|past| past.id == session_id)
            .map_or_else(today, |past| past.day.clone());
        Ok(word_cards::words_recap(talk, &history, &day, &level, session_id))
    }

    /// Where a Word of the day talk is; `None` for any other talk.
    fn word_talk_of(&self, session_id: &str) -> EllaResult<Option<WordTalk>> {
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(WORD_KIND) {
            return Ok(None);
        }
        Ok(meta.word_talk.as_deref().and_then(words::read_word_talk))
    }

    /// The day's story, for Home's News talk card: the one the proxy last
    /// told, held to the laptop's own filter (`news::checked`), until the
    /// learner has talked about the news today. None below A2, where News
    /// talk does not open, as on the phone, and none before the proxy has
    /// told one: offline, Home has no news card.
    fn news_today(&self) -> EllaResult<Option<crate::domain::NewsShown>> {
        let (position, _) = self.placement()?;
        if !news::opens_for(&position.level) || self.database.news_played_on(&today())? {
            return Ok(None);
        }
        let Some(told) = self.day_news(&position.level) else {
            return Ok(None);
        };
        // A story they have talked about already, on another day, is not news.
        if !told.day.is_empty() && self.database.news_days_talked()?.contains(&told.day) {
            return Ok(None);
        }
        Ok(news::plan_news(&told.news, &position.level, &told.day, told.fresh).map(|talk| talk.shown()))
    }

    /// The story the proxy last told, if it is one Ella may tell, as of today
    /// in India (`news::as_of`): the day's own only on its day, and none
    /// once it is days old.
    fn day_news(&self, level: &str) -> Option<news::TalkNews> {
        let told = serde_json::from_value(self.engine.day_news()?)
            .map_err(|error| eprintln!("[news] the proxy's story is not one: {error}"))
            .ok()?;
        let told = news::as_of(told, &news::india_today())?;
        let checked = news::checked(told, level);
        if checked.is_none() {
            eprintln!("[news] the proxy's story has a line Ella may not say; it is not offered");
        }
        checked
    }

    /// Where a News talk is; `None` for any other talk.
    fn news_talk_of(&self, session_id: &str) -> EllaResult<Option<NewsTalk>> {
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(NEWS_KIND) {
            return Ok(None);
        }
        Ok(meta.news_talk.as_deref().and_then(news::read_news_talk))
    }

    /// Where a Guess it talk is; `None` for any other talk.
    fn guess_talk_of(&self, session_id: &str) -> EllaResult<Option<GuessTalk>> {
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(GUESS_KIND) {
            return Ok(None);
        }
        Ok(meta.guess_talk.as_deref().and_then(guess::read_guess_talk))
    }

    /// Where a Word chain talk is; `None` for any other talk.
    fn chain_talk_of(&self, session_id: &str) -> EllaResult<Option<ChainTalk>> {
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(CHAIN_KIND) {
            return Ok(None);
        }
        Ok(meta.chain_talk.as_deref().and_then(chain::read_chain_talk))
    }

    /// Whether Home offers Guess it: once Sri Lanka, the island whose game it
    /// is, is crossed, with the map on, as Mobile's Practice does.
    fn guess_open(&self) -> bool {
        self.island_map
            && self
                .database
                .islands()
                .map(|rows| rows.iter().any(|row| row.island == islands::ISLANDS[0].id && row.crossed))
                .unwrap_or_else(|error| {
                    eprintln!("[guess] could not tell whether Sri Lanka is crossed: {error}");
                    false
                })
    }

    /// Whether Home offers Word chain: once the Maldives, the island whose
    /// game it is, is crossed, with the map on, as Mobile's Practice does.
    fn chain_open(&self) -> bool {
        self.island_map
            && self
                .database
                .islands()
                .map(|rows| rows.iter().any(|row| row.island == islands::ISLANDS[1].id && row.crossed))
                .unwrap_or_else(|error| {
                    eprintln!("[chain] could not tell whether the Maldives is crossed: {error}");
                    false
                })
    }

    /// Whether a Guess it talk plays the island's scene: the map is on, and
    /// the learner is on its first island, Sri Lanka, whose game Guess it is,
    /// not yet crossed. One not yet shown the map is on the first island.
    fn on_guess_island(&self) -> EllaResult<bool> {
        if !self.island_map {
            return Ok(false);
        }
        let rows = self.database.islands()?;
        Ok(match islands::here(&rows) {
            None => true,
            Some((index, row)) => index == 0 && !row.crossed,
        })
    }

    /// The lesson Ella has ready for the learner where they stand, and what
    /// it is asked with, in `today`: Home's Today's talk, which the lesson
    /// opens in, as on the phone. `None` when she has none, or there is no
    /// talk to open it in.
    ///
    /// Offered only while Ella can teach it (`TutorEngine::teaches_lessons`):
    /// otherwise it waits, and Today's talk is a talk.
    fn lesson_now(&self, learner: &Learner, today: Option<&Topic>) -> EllaResult<Option<(LessonPlan, LessonAsk)>> {
        let Some(topic) = today else {
            return Ok(None);
        };
        if !self.engine.teaches_lessons() {
            return Ok(None);
        }
        let (position, _) = self.placement()?;
        let Some(plan) = self.lesson_plan(&position)? else {
            return Ok(None);
        };
        Ok(lesson_ask(learner, topic, &position.level, &plan).map(|ask| (plan, ask)))
    }

    /// Whether a talk starting now goes past a lesson Ella offers: one she has
    /// ready and can teach now. One she cannot teach was never offered, so a
    /// talk had while it waits does not make it overdue.
    fn lesson_waiting(&self, position: &Position) -> EllaResult<bool> {
        Ok(self.engine.teaches_lessons() && self.lesson_plan(position)?.is_some())
    }

    /// Quick practice: the step still to do before the lesson `plan` is, as
    /// the window is sent it, with the island map on (`crate::lesson_steps`).
    /// `None` when there is none, and when it cannot be worked out: the step
    /// is an extra, so the lesson is offered without it rather than not at
    /// all.
    fn lesson_step(&self, plan: &LessonPlan) -> Option<lesson_steps::StepView> {
        if !self.island_map {
            return None;
        }
        let key = plan.target.key.as_str();
        let step = lesson_steps::step_for(key)?;
        let state = self.database.lesson_step_state(key).unwrap_or_else(|error| {
            eprintln!("[lesson] could not tell whether the step before the lesson is done: {error}");
            lesson_steps::StepState { begun: true, ..Default::default() }
        });
        lesson_steps::still_to_do(key, step, &state).then(|| lesson_steps::step_view(key, step)).flatten()
    }

    /// Keeps the learner's answers to Quick practice, the written step before
    /// Ella's lesson on `skill` (`crate::lesson_steps`), and answers `done`:
    /// the lesson is then theirs to start. `answers` has one character for
    /// each question, the place of the answer picked as shown, or `-` for
    /// none. Only a step answered to its end is done: with a question left
    /// out, nothing is kept and `done` is false. Sent again, or for a step no
    /// longer waiting, it adds nothing and says `done` all the same, as on
    /// Ella Mobile.
    pub fn keep_lesson_step(&self, skill: &str, answers: &str) -> EllaResult<KeptStep> {
        if !self.island_map {
            return Err(EllaError::NotFound("Quick practice comes with the island map.".into()));
        }
        let key = skill.trim();
        if !matches!(lesson_steps::step_for(key), Some(lesson_steps::LessonStep::Written(_))) {
            return Err(EllaError::Validation("Ella does not know that step.".into()));
        }
        let Some(kept) = lesson_steps::read_answers(key, answers.trim()) else {
            return Err(EllaError::Validation("Say which answer was picked for each question.".into()));
        };
        if kept.iter().any(Option::is_none) {
            return Ok(KeptStep { done: false });
        }
        // Only the step that is waiting is kept: one sent late, after its
        // lesson was taken or moved to another skill, must not stand for the
        // next one.
        let (position, _) = self.placement()?;
        if let Some(plan) = self.lesson_plan(&position)? {
            if plan.target.key == key {
                let state = self.database.lesson_step_state(key)?;
                let step = lesson_steps::step_for(key).expect("a written step, checked above");
                if lesson_steps::still_to_do(key, step, &state) {
                    self.database.keep_lesson_step(key, &serde_json::to_string(&kept)?, &now())?;
                }
            }
        }
        Ok(KeptStep { done: true })
    }

    /// Ella's introduction in onboarding (`onboarding_intro`), with the island
    /// map on: what she says on `page`, her hello with the learner's own name.
    pub fn speak_intro(&self, page: usize) -> EllaResult<SpokenLine> {
        if !self.island_map {
            return Err(EllaError::NotFound("Ella's introduction comes with the island map.".into()));
        }
        let learner = self
            .database
            .signed_in_learner()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))?;
        let synthesized = self.engine.speak(&onboarding_intro::line(page, &learner.name)?, None)?;
        Ok(SpokenLine {
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// Keeps the learner's answer to a question of Ella's introduction, or
    /// with `None`, a question skipped, drops one given before; answers with
    /// all they have answered. With the island map on, while signed in.
    pub fn keep_onboarding_answer(&self, field: &str, value: Option<&str>) -> EllaResult<OnboardingAnswers> {
        if !self.island_map {
            return Err(EllaError::NotFound("Ella's introduction comes with the island map.".into()));
        }
        let (column, value) = onboarding_intro::answer(field.trim(), value.map(str::trim))?;
        if !self.database.keep_onboarding_answer(column, value.as_deref())? {
            return Err(EllaError::Conflict("Tell Ella your name first.".into()));
        }
        self.database.onboarding_answers()
    }

    /// Quick practice: question `index` of the written step for `skill`,
    /// read out by Ella once it is answered right, with its right answer in
    /// it (`lesson_steps::spoken`). Said by its place, never by text the
    /// window sends.
    pub fn speak_lesson_step(&self, skill: &str, index: usize) -> EllaResult<SpokenLine> {
        if !self.island_map {
            return Err(EllaError::NotFound("Quick practice comes with the island map.".into()));
        }
        let Some(lesson_steps::LessonStep::Written(step)) = lesson_steps::step_for(skill.trim()) else {
            return Err(EllaError::NotFound("Ella does not know that step.".into()));
        };
        let question = step
            .questions
            .get(index)
            .ok_or_else(|| EllaError::NotFound("That step has no such question.".into()))?;
        let synthesized = self.engine.speak(&lesson_steps::spoken(question), None)?;
        Ok(SpokenLine {
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// `lesson::plan` for a learner at `position`, from what the database
    /// keeps.
    fn lesson_plan(&self, position: &Position) -> EllaResult<Option<LessonPlan>> {
        Ok(self.lesson_state(position)?.0)
    }

    /// `lesson::plan` for a learner at `position`, with the cadence it was
    /// read from, which the countdown to the next lesson also reads.
    fn lesson_state(&self, position: &Position) -> EllaResult<(Option<LessonPlan>, LessonCadence)> {
        let in_play = keys_of(&progress::skills_in_play(position));
        let known = progress::by_key(&self.database.skill_progress(&in_play)?);
        let cadence = self.database.lesson_cadence(self.island_map)?;
        let recent = self.database.recent_targets()?;
        let plan = lesson::plan(position, &known, &cadence, &recent, &today());
        Ok((plan, cadence))
    }

    /// The skill Ella is working on with a learner at `position`, by its key:
    /// her lesson's, once she has one ready, else the one the next talk aims
    /// at, as starting a talk picks them. `None` when there is none.
    fn ellas_skill(&self, position: &Position) -> EllaResult<Option<String>> {
        match self.lesson_plan(position)? {
            Some(plan) => Ok(Some(plan.target.key)),
            None => self.choose_target(position),
        }
    }

    /// How many more successful talks until Ella has a lesson ready, for
    /// Home and the mentor card (`lesson::talks_to_lesson`); `None` while one
    /// is ready.
    fn talks_to_lesson(&self) -> EllaResult<Option<u32>> {
        // A lesson Ella cannot teach now is never offered (`lesson_now`), so
        // counting down to one would promise what Home does not then show.
        if !self.engine.teaches_lessons() {
            return Ok(None);
        }
        let (position, _) = self.placement()?;
        let (plan, cadence) = self.lesson_state(&position)?;
        Ok(lesson::talks_to_lesson(plan.as_ref(), &cadence))
    }

    /// The topics Home offers: every one written for the learner's level, in
    /// the order it lays them out today, and the one it will lead with
    /// tomorrow. Signed out, nobody's talks move anything, so they are what a
    /// new learner at the curriculum's start is offered.
    fn offering(&self, learner: Option<&Learner>) -> EllaResult<(Vec<Topic>, Option<Topic>)> {
        let today = crate::topics::today();
        let Some(learner) = learner else {
            let start = curriculum::start();
            let topics = crate::topics::offered(&start.level, &[], today, None)
                .into_iter()
                .map(|topic| topic.topic())
                .collect();
            return Ok((topics, None));
        };
        let (position, _) = self.placement()?;
        let recent = self.database.recent_topics(crate::topics::RECENT_TOPICS)?;
        let offered = |day| crate::topics::offered(&position.level, &recent, day, learner.age);
        let topics = offered(today).into_iter().map(|topic| topic.topic()).collect();
        let tomorrow = offered(today + 1).first().map(|topic| topic.topic());
        Ok((topics, tomorrow))
    }

    /// Has the engine get the talk the learner will most likely open next
    /// ready, while they look at the window: the placement chat for someone
    /// who has not talked to Ella yet, since onboarding ends in it, and
    /// otherwise Home's "Today's talk", `today`, the first topic offered them.
    /// The window reads Home again after onboarding saves the learner, after a
    /// log in, and after every talk, and each time asks for this; once it is
    /// ready, asking again costs a look at a file.
    ///
    /// The recap after that talk is got ready next: the judges it asks, at the
    /// learner's step. Their instructions are the same until the step changes,
    /// so this is model work once a step, done while the learner reads the
    /// recap that moved them on.
    ///
    /// Once Ella has a lesson ready, Today's talk is that lesson (`lesson`),
    /// and it is the lesson that is got ready: its instructions, and the line
    /// it opens with. While the level check is owed (`recheck`), it is the
    /// check, since nothing else opens until it is done.
    fn prepare_next_talk(
        &self,
        learner: &Learner,
        never_talked: bool,
        recheck: bool,
        today: Option<&Topic>,
        lesson: Option<&LessonAsk>,
    ) -> EllaResult<()> {
        let placed = self.database.placed()?;
        let (next, recap) = if (never_talked && !placed) || (recheck && placed) {
            let next = NextTalk::Placement {
                learner_name: learner.name.clone(),
                age: learner.age,
                returning: recheck && placed,
            };
            (Some(next), NextRecap::Placement)
        } else {
            let Some(topic) = today else {
                return Ok(());
            };
            let (position, _) = self.placement()?;
            let recap = NextRecap::Talk {
                skills: scorable(&progress::skills_in_play(&position)),
            };
            let next = match lesson {
                Some(ask) => {
                    self.engine.prepare_lesson(ask);
                    None
                }
                None => Some(NextTalk::Topic {
                    learner_name: learner.name.clone(),
                    topic_id: topic.id.clone(),
                    topic_label: topic.label.clone(),
                    level: position.level,
                }),
            };
            (next, recap)
        };
        if let Some(next) = &next {
            self.engine.prepare(next);
        }
        self.engine.prepare_recap(&recap);
        Ok(())
    }

    /// Where the learner is, and whether a placement chat has read a level for
    /// them. Someone nothing has put anywhere yet — or whose stored level the
    /// curriculum no longer has — stands at the curriculum's start, as every
    /// new learner does on the phone. A learner can move on through talks
    /// without a placement, so the two are kept apart.
    fn placement(&self) -> EllaResult<(Position, bool)> {
        let position = self
            .database
            .position()?
            .and_then(known_position)
            .unwrap_or_else(curriculum::start);
        Ok((position, self.database.placed()?))
    }

    /// The learner's place in the curriculum, as the window shows it.
    fn standing(&self) -> EllaResult<Standing> {
        let (position, placed) = self.placement()?;
        let keys = keys_of(&progress::step_skills(&position));
        let known = progress::by_key(&self.database.skill_progress(&keys)?);
        Ok(standing_at(&position, placed, &known))
    }

    /// The onboarding name step, which also signs the learner in. It saves
    /// the learner in the file open now: signed in, it corrects them; signed
    /// out, it is the same person onboarding again, and their talks and
    /// progress stay theirs. A signed-out learner with a PIN is refused: only
    /// their PIN signs them in (`log_in`).
    pub fn save_learner(&self, name: &str, age: Option<u8>) -> EllaResult<Learner> {
        let clean = clean_name(name)?;
        if let Some(age) = age {
            if !(3..=120).contains(&age) {
                return Err(EllaError::Validation(
                    "Please enter an age between 3 and 120.".into(),
                ));
            }
        }
        // Onboarding can be re-run without the age step; the database keeps
        // the age it already knows when none is given. `level_name` is
        // v0.1.6's column, kept to the level the learner is actually at.
        let (position, _) = self.placement()?;
        self.database
            .save_learner(clean, age, &curriculum::level_name(&position.level), &now())
    }

    /// "Log in": the learner in the file open now comes back to everything
    /// they had, once they have typed their PIN. A learner saved before PINs
    /// has none to type, and the window asks them to choose one as soon as
    /// they are in.
    pub fn log_in(&self, pin: Option<&str>) -> EllaResult<Learner> {
        self.check_pin(&self.active_id(), self.database.pin_hash()?, pin)?;
        self.database
            .sign_in()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))
    }

    /// Choose a PIN, or change it. Only for the learner signed in now, and
    /// changing one needs the PIN it replaces, so whoever finds a learner
    /// still signed in cannot lock them out of their own talks.
    pub fn set_pin(&self, pin: &str, current: Option<&str>) -> EllaResult<Learner> {
        let signed_out = || EllaError::Conflict("Log in first.".into());
        if self.database.signed_in_learner()?.is_none() {
            return Err(signed_out());
        }
        pin::check(pin)?;
        self.check_pin(&self.active_id(), self.database.pin_hash()?, current)?;
        // `None` here means a log out landed in between, and nothing was kept.
        self.database
            .save_pin_hash(&pin::hash(pin))?
            .ok_or_else(signed_out)
    }

    /// Lets learner `id` in if `pin` is theirs, or if `stored`, the hash their
    /// file keeps, says they have none yet. Wrong PINs count against them,
    /// and after too many in a row they wait before trying again.
    fn check_pin(&self, id: &str, stored: Option<String>, pin: Option<&str>) -> EllaResult<()> {
        let Some(stored) = stored else {
            return Ok(());
        };
        self.pin_tries.allow(id)?;
        let Some(pin) = pin else {
            return Err(EllaError::Validation("Type your PIN.".into()));
        };
        if pin::matches(&stored, pin) {
            self.pin_tries.clear(id);
            Ok(())
        } else {
            self.pin_tries.miss(id);
            Err(EllaError::Validation("That PIN is not right. Try again.".into()))
        }
    }

    /// The id of the learner whose file is open now.
    fn active_id(&self) -> String {
        self.profiles
            .as_ref()
            .map_or_else(|| profiles::MAIN.to_string(), Profiles::active)
    }

    /// On a laptop shared by several learners, whoever was in last is signed
    /// out when Ella opens. The next person to open her picks themselves and
    /// types their PIN, rather than finding somebody else's talks open. A
    /// laptop with one learner opens straight in, as before.
    pub fn sign_out_on_shared_laptop(&self) -> EllaResult<()> {
        if self.profiles.is_some() && self.profiles()?.len() > 1 {
            self.database.sign_out()?;
        }
        Ok(())
    }

    /// What the day's practice reminder says, or None when there is no one to
    /// remind: nobody saved on this laptop yet, or the learner Ella last had
    /// in has already practised today. On a laptop several learners share,
    /// one learner's name and streak would be wrong for the rest, so the
    /// reminder names nobody.
    pub fn practice_nudge(&self) -> EllaResult<Option<PracticeNudge>> {
        let Some((learner, _)) = self.database.learner()? else {
            return Ok(None);
        };
        let days: Vec<String> = self.database.progress()?.days.into_iter().map(|day| day.day).collect();
        let today = Local::now().date_naive();
        if days.contains(&today.format("%Y-%m-%d").to_string()) {
            return Ok(None);
        }
        let shared = self.profiles.is_some() && self.profiles()?.len() > 1;
        Ok(Some(if shared {
            PracticeNudge::default()
        } else {
            PracticeNudge {
                name: Some(learner.name),
                streak_days: crate::desktop_settings::streak_days(&days, today),
            }
        }))
    }

    /// Sign out and nothing more: the learner, their talks and their progress
    /// stay on this laptop for the next time they log in.
    pub fn log_out(&self) -> EllaResult<AppSnapshot> {
        self.database.sign_out()?;
        self.bootstrap()
    }

    /// Every learner saved on this laptop, for the learner picker, oldest
    /// first. A learner file nobody was saved in is left out.
    pub fn profiles(&self) -> EllaResult<Vec<ProfileEntry>> {
        let entry = |id: &str, saved: profiles::Saved, active| {
            let profiles::Saved { name, avatar_color, created_at, has_pin } = saved;
            (created_at, ProfileEntry { id: id.to_string(), name, avatar_color, has_pin, active })
        };
        let current = |id: &str| -> EllaResult<_> {
            Ok(self.database.learner()?.map(|(learner, _)| {
                let Learner { name, avatar_color, created_at, has_pin, .. } = learner;
                entry(id, profiles::Saved { name, avatar_color, created_at, has_pin }, true)
            }))
        };
        let Some(profiles) = &self.profiles else {
            return Ok(current(profiles::MAIN)?.map(|(_, entry)| entry).into_iter().collect());
        };
        let active = profiles.active();
        let mut found = Vec::new();
        for id in profiles.ids() {
            let learner = if id == active {
                current(&id)?
            } else {
                profiles.peek(&id).map(|saved| entry(&id, saved, false))
            };
            found.extend(learner);
        }
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(found.into_iter().map(|(_, entry)| entry).collect())
    }

    /// The learner picker: open learner `id`'s file and sign them in, to
    /// everything they had, once they have typed their PIN. Their PIN is
    /// checked in their file before it is opened, so a wrong one leaves the
    /// file open now as it was. The learner switched from is signed out, so
    /// only their own PIN brings them back.
    pub fn switch_profile(&self, id: &str, pin: Option<&str>) -> EllaResult<Learner> {
        let Some(profiles) = &self.profiles else {
            return match id {
                profiles::MAIN => self.log_in(pin),
                _ => Err(profiles::unknown()),
            };
        };
        if id == profiles.active() {
            return self.log_in(pin);
        }
        if !profiles.exists(id) || profiles.peek(id).is_none() {
            return Err(profiles::unknown());
        }
        self.check_pin(id, profiles.pin_hash(id), pin)?;
        self.database.sign_out()?;
        self.open_profile(profiles, id)?;
        self.database
            .sign_in()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))
    }

    /// "Add a learner": sign out whoever is in, and open an empty file for
    /// onboarding to save somebody new in. An empty file left by an add never
    /// finished is used again rather than another one made.
    pub fn new_profile(&self) -> EllaResult<AppSnapshot> {
        self.database.sign_out()?;
        if self.database.learner()?.is_none() {
            // The file open now has nobody in it: it is the empty one.
            return self.bootstrap();
        }
        let Some(profiles) = &self.profiles else {
            return Err(EllaError::Conflict("This copy of Ella keeps one learner.".into()));
        };
        let id = match profiles.unused() {
            Some(id) => id,
            None => profiles.fresh_id()?,
        };
        self.open_profile(profiles, &id)?;
        self.bootstrap()
    }

    /// Point the database at learner `id`'s file. Talk state held in memory
    /// belongs to the learner just left, so it goes with them.
    fn open_profile(&self, profiles: &Profiles, id: &str) -> EllaResult<()> {
        self.database.reopen(&profiles.path(id))?;
        profiles.set_active(id);
        self.streams.lock().unwrap_or_else(|p| p.into_inner()).clear();
        self.placement_checks.lock().unwrap_or_else(|p| p.into_inner()).clear();
        Ok(())
    }

    pub fn save_avatar_color(&self, color: &str) -> EllaResult<Learner> {
        let signed_out = || EllaError::Conflict("Tell Ella your name first.".into());
        if self.database.signed_in_learner()?.is_none() {
            return Err(signed_out());
        }
        if !is_hex_color(color) {
            return Err(EllaError::Validation(
                "Please choose one of the colours on the profile screen.".into(),
            ));
        }
        // `None` here means a log out landed in between; the colour was not
        // stored, and saying so is the same as if it had come first.
        self.database.save_avatar_color(color)?.ok_or_else(signed_out)
    }

    /// Say Ella's opening line aloud.
    ///
    /// Kept out of `start_session` so the conversation is on screen before
    /// Piper is asked for anything: the screen appears immediately and Ella
    /// starts talking a sentence later, rather than the whole thing waiting on
    /// synthesis. Sentences stream, so the opening is highlighted word by word
    /// like every reply after it.
    pub fn speak_opening(&self, session_id: &str) -> EllaResult<SpokenLine> {
        let session = self.database.session(session_id)?;
        let opening = session
            .messages
            .iter()
            .find(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.clone())
            .ok_or_else(|| {
                EllaError::Conflict("This conversation has no opening line to say.".into())
            })?;
        // Turn 0 is the opening: it answers nothing.
        let speech = self
            .turn_speech(session_id, 0, None)
            .map(|speech| speech as Arc<dyn SpeechSink>);
        let synthesized = self.engine.speak(&opening, speech)?;
        Ok(SpokenLine {
            // Zero means the window heard nothing yet and has to play the
            // recording — which is what demo mode and a Piper-less install do.
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// Said aloud when a voice turn comes back with no words at all — the
    /// learner should hear that Ella missed them, not just read it. Mirrors
    /// `speak_opening`: nothing here is persisted, because there is no
    /// learner content to pair it with. `turn: 0` is a lie in the same
    /// harmless way it is there — this line answers nothing, so it does not
    /// need a real turn number.
    pub fn speak_retry_prompt(&self, session_id: &str) -> EllaResult<SpokenLine> {
        let session = self.database.session(session_id)?;
        let text = "I couldn't quite hear that, could you try again?";
        let speech = self
            .turn_speech(&session.id, 0, None)
            .map(|speech| speech as Arc<dyn SpeechSink>);
        let synthesized = self.engine.speak(text, speech)?;
        Ok(SpokenLine {
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// One of the recap's fixes, said the right way, so the learner can hear
    /// it: the `index`-th, the best first. Only ever a fix kept on the talk:
    /// the window names the talk and which fix, not the words. Synthesized
    /// whole, since nothing is waiting to highlight it.
    pub fn speak_fix(&self, session_id: &str, index: usize) -> EllaResult<SpokenLine> {
        let meta = self.database.session_curriculum(session_id)?;
        let fix = meta
            .assessment
            .as_deref()
            .map(read_assessment)
            .transpose()?
            .and_then(|assessment| assessment.notes)
            .and_then(|notes| notes.fix.into_iter().chain(notes.more_fixes).nth(index))
            .ok_or_else(|| EllaError::NotFound("There is nothing to hear for this talk.".into()))?;
        let synthesized = self.engine.speak(&fix.better, None)?;
        Ok(SpokenLine {
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// Today's word, said by Ella, for the speaker on its card. Synthesized
    /// whole: it is one word.
    pub fn speak_word(&self, session_id: &str) -> EllaResult<SpokenLine> {
        let talk = self
            .word_talk_of(session_id)?
            .ok_or_else(|| EllaError::NotFound("There is no word to hear in this talk.".into()))?;
        // The word on the card: today's, or the one Ella is revising.
        let synthesized = self.engine.speak(&format!("{}.", talk.shown().text), None)?;
        Ok(SpokenLine {
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// A talk on a topic. Every one quietly aims at a skill of the learner's
    /// step, picked here and kept on the session, so each turn's instructions
    /// say the same and the talk is scored against it when it ends.
    pub fn start_session(&self, topic_id: &str) -> EllaResult<Session> {
        let topic = find_topic(topic_id)?;
        let learner = self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;
        let (position, _) = self.placement()?;
        let target = self.choose_target(&position)?;
        let pitch = Pitch {
            level: position.level.clone(),
            focus: target.as_deref().and_then(focus_for),
        };
        // Whether Ella had a lesson waiting: one gone past makes it overdue.
        let waiting = LessonMark {
            ready: self.lesson_waiting(&position)?,
            strengths: None,
        };
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: self.engine.opening(&topic, &learner.name, &pitch)?,
            turn: 0,
            created_at: started_at.clone(),
        };
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic.id,
            topic_label: topic.label,
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        self.database.create_session(
            &session,
            &opening,
            None,
            target.as_deref(),
            Some(&position.level),
            &waiting,
        )?;
        Ok(session)
    }

    /// Ella's lesson: the one she has ready, in today's talk, as Home's
    /// Today's talk and the mentor card offer it. It aims at the skill she
    /// has ready, the one the learner is stuck on or the next one, and
    /// teaches it rather than quietly aiming at it.
    ///
    /// Once she has nothing ready, as when the talk just scored showed the
    /// stuck skill after all, it is today's talk, as an ordinary talk.
    pub fn start_lesson(&self) -> EllaResult<Session> {
        let learner = self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;
        let (topics, _) = self.offering(Some(&learner))?;
        let topic = topics
            .into_iter()
            .next()
            .ok_or_else(|| EllaError::Conflict("Ella has no talk to give her lesson in just now.".into()))?;
        let (position, _) = self.placement()?;
        let Some((plan, ask)) = self
            .lesson_plan(&position)?
            .and_then(|plan| lesson_ask(&learner, &topic, &position.level, &plan).map(|ask| (plan, ask)))
        else {
            return self.start_session(&topic.id);
        };
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: self.engine.lesson_opening(&ask)?,
            turn: 0,
            created_at: started_at.clone(),
        };
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic.id,
            topic_label: topic.label,
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        self.database.create_session(
            &session,
            &opening,
            Some(LESSON_KIND),
            Some(&plan.target.key),
            Some(&position.level),
            &LessonMark {
                ready: true,
                strengths: plan.strengths,
            },
        )?;
        Ok(session)
    }

    /// Word of the day: a short talk on today's word (`crate::words`), as
    /// Home's daily card offers it. Its opening is the app's own line, so it
    /// opens at once. It aims at no skill, and goes past no lesson: as on the
    /// phone, it is practice of another kind, and Ella's lessons are not
    /// counted by it.
    pub fn start_word(&self) -> EllaResult<Session> {
        let learner = self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;
        let (position, _) = self.placement()?;
        let talk = self.word_on(&today())?;
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: words::opening_line(&talk, first_name(&learner.name)),
            turn: 0,
            created_at: started_at.clone(),
        };
        let topic = words::topic();
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic.id,
            topic_label: topic.label,
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: Some(talk.shown()),
            news: None,
            guess: None,
            chain: None,
        };
        self.database
            .create_word_session(&session, &opening, &position.level, &words::keep(&talk))?;
        Ok(session)
    }

    /// Guess it: a guessing game with Ella (`crate::guess`), Ella's game
    /// first. On Sri Lanka, not yet crossed, it plays the island's scene;
    /// anywhere else the general scene whose turn it is. Its opening is the
    /// scene's own line, so it opens at once. Like Word builder, it aims at
    /// no skill and goes past no lesson.
    pub fn start_guess(&self) -> EllaResult<Session> {
        self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;
        let (position, _) = self.placement()?;
        let island = self.on_guess_island()?;
        let scene = if island { guess::ISLAND_SCENE } else { guess::general_scene(self.database.guess_talks()?) };
        // A number for the talk, which picks Ella's first question and her things.
        let pick = (Uuid::new_v4().as_u128() % 1000) as u32;
        let talk = guess::plan_guess(scene, island, pick);
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: guess::opening_line(&talk),
            turn: 0,
            created_at: started_at.clone(),
        };
        let topic = guess::topic();
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic.id,
            topic_label: topic.label,
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: None,
            guess: Some(guess::guess_view(&talk, &position.level)),
            chain: None,
        };
        self.database
            .create_guess_session(&session, &opening, &position.level, &guess::keep(&talk))?;
        Ok(session)
    }

    /// A Guess it talk moved on by a button: "I've got one" starts Ella's
    /// questions; at a game's end, the next game. `after` is the step the
    /// window last had: a repeat of a request that already moved the talk
    /// gets the same answer, and one from a step long gone is refused.
    pub fn guess_next(&self, session_id: &str, after: u32) -> EllaResult<GuessMoved> {
        let session = self.database.session(session_id)?;
        if session.status != "active" {
            return Err(EllaError::Conflict("This game has already ended.".into()));
        }
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(GUESS_KIND) {
            return Err(EllaError::NotFound("This talk is not a game of Guess it.".into()));
        }
        let talk = meta.guess_talk.as_deref().and_then(guess::read_guess_talk).ok_or_else(|| {
            EllaError::Conflict("This game can't go on. Start Guess it again.".into())
        })?;
        let level = match meta.level_code {
            Some(level) => level,
            None => self.placement()?.0.level,
        };
        let (moved, message) = if talk.step == after + 1 {
            let said = session
                .messages
                .iter()
                .rev()
                .find(|message| message.speaker == Speaker::Ella)
                .cloned()
                .ok_or_else(|| EllaError::Conflict("This game has no line to say.".into()))?;
            (talk, said)
        } else if talk.step != after {
            return Err(EllaError::Conflict("This game has moved on. Open it again.".into()));
        } else {
            let (moved, line) = guess::move_on(&talk, &level)
                .ok_or_else(|| EllaError::Conflict("The game can't move on from here.".into()))?;
            let message = Message {
                id: Uuid::new_v4().to_string(),
                speaker: Speaker::Ella,
                content: line,
                turn: session.messages.iter().filter(|message| message.speaker == Speaker::Learner).count() as u32,
                created_at: now(),
            };
            self.database
                .persist_guess_turn(session_id, None, &message, None, &guess::keep(&moved))?;
            (moved, message)
        };
        // Her line is said whole; without a voice, the game goes on unsaid.
        let spoken = match self.engine.speak(&message.content, None) {
            Ok(synthesized) => SpokenLine {
                streamed_segments: synthesized.segments,
                audio: synthesized.audio,
                speech_words: synthesized.words,
                speech_phonemes: synthesized.phonemes,
            },
            Err(error) => {
                eprintln!("[guess] her line could not be said: {error}");
                SpokenLine { audio: None, speech_words: Vec::new(), speech_phonemes: Vec::new(), streamed_segments: 0 }
            }
        };
        Ok(GuessMoved { ella_message: message, guess: guess::guess_view(&moved, &level), spoken })
    }

    /// Word chain: a word game with Ella (`crate::chain`). Ella's first line
    /// says the rules and her first word, picked at the learner's level with
    /// no model, so it opens at once. Like Word builder, it aims at no skill
    /// and goes past no lesson.
    pub fn start_chain(&self) -> EllaResult<Session> {
        self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;
        let (position, _) = self.placement()?;
        // A number for the talk, which picks among the words that fit.
        let pick = (Uuid::new_v4().as_u128() % 100_000) as u32;
        let talk = chain::plan_chain(&position.level, pick);
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: chain::opening_line(&talk),
            turn: 0,
            created_at: started_at.clone(),
        };
        let topic = chain::topic();
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic.id,
            topic_label: topic.label,
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: None,
            guess: None,
            chain: Some(chain::chain_view(&talk)),
        };
        self.database
            .create_chain_session(&session, &opening, &position.level, &chain::keep(&talk))?;
        Ok(session)
    }

    /// A Word chain talk moved on with no word of the learner's: the time ran
    /// out on their turn, which ends the game, or Try again or Play again
    /// starts the next. `after` is the step the window last had. A repeat of
    /// a request that already moved the talk, or one sent after a word moved
    /// it, gets the talk as it is, so a late "time's up" never ends the turn
    /// after the one it was for (Ella Mobile's `chainNext`).
    pub fn chain_next(&self, session_id: &str, after: u32) -> EllaResult<ChainMoved> {
        let session = self.database.session(session_id)?;
        if session.status != "active" {
            return Err(EllaError::Conflict("This game has already ended.".into()));
        }
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(CHAIN_KIND) {
            return Err(EllaError::NotFound("This talk is not a game of Word chain.".into()));
        }
        let talk = meta.chain_talk.as_deref().and_then(chain::read_chain_talk).ok_or_else(|| {
            EllaError::Conflict("This game can't go on. Start Word chain again.".into())
        })?;
        let (moved, message) = if talk.step > after {
            // Already moved on: her last line, as the talk has it.
            let said = session
                .messages
                .iter()
                .rev()
                .find(|message| message.speaker == Speaker::Ella)
                .cloned()
                .ok_or_else(|| EllaError::Conflict("This game has no line to say.".into()))?;
            (talk, said)
        } else {
            let (moved, line) = chain::move_on(&talk);
            let message = Message {
                id: Uuid::new_v4().to_string(),
                speaker: Speaker::Ella,
                content: line,
                turn: session.messages.iter().filter(|message| message.speaker == Speaker::Learner).count() as u32,
                created_at: now(),
            };
            self.database
                .persist_chain_turn(session_id, None, &message, None, &chain::keep(&moved))?;
            (moved, message)
        };
        // Her line is said whole; without a voice, the game goes on unsaid.
        let spoken = match self.engine.speak(&message.content, None) {
            Ok(synthesized) => SpokenLine {
                streamed_segments: synthesized.segments,
                audio: synthesized.audio,
                speech_words: synthesized.words,
                speech_phonemes: synthesized.phonemes,
            },
            Err(error) => {
                eprintln!("[chain] her line could not be said: {error}");
                SpokenLine { audio: None, speech_words: Vec::new(), speech_phonemes: Vec::new(), streamed_segments: 0 }
            }
        };
        Ok(ChainMoved { ella_message: message, chain: chain::chain_view(&moved), spoken })
    }

    /// One of the starters a beginner is offered in a Guess it game
    /// (`guess::starters`), by its place among them, said by Ella. Only those
    /// the game offers now are said: the window names none of its own.
    pub fn speak_guess_starter(&self, session_id: &str, index: usize) -> EllaResult<SpokenLine> {
        let meta = self.database.session_curriculum(session_id)?;
        if meta.kind.as_deref() != Some(GUESS_KIND) {
            return Err(EllaError::NotFound("This talk is not a game of Guess it.".into()));
        }
        let talk = meta.guess_talk.as_deref().and_then(guess::read_guess_talk);
        let level = match meta.level_code {
            Some(level) => level,
            None => self.placement()?.0.level,
        };
        let line = talk
            .as_ref()
            .and_then(|talk| guess::starters(talk, &level).get(index).copied())
            .ok_or_else(|| EllaError::NotFound("There is no starter to hear here.".into()))?;
        let synthesized = self.engine.speak(line, None)?;
        Ok(SpokenLine {
            streamed_segments: synthesized.segments,
            audio: synthesized.audio,
            speech_words: synthesized.words,
            speech_phonemes: synthesized.phonemes,
        })
    }

    /// News talk: Ella reads the day's story, told for the learner's level,
    /// and asks three questions about it (`crate::news`), as Home's news card
    /// offers it. Its opening is the story itself, so it opens at once. Like
    /// Word of the day, it aims at no skill and goes past no lesson.
    pub fn start_news(&self) -> EllaResult<Session> {
        self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;
        let (position, _) = self.placement()?;
        if !news::opens_for(&position.level) {
            return Err(EllaError::Conflict("News talk opens at A2.".into()));
        }
        let told = self.day_news(&position.level).ok_or_else(|| {
            EllaError::Conflict("Today's news isn't here yet. Check your internet and try again soon.".into())
        })?;
        let talk = news::plan_news(&told.news, &position.level, &told.day, told.fresh)
            .ok_or_else(|| EllaError::Conflict("Today's news has no telling for your level.".into()))?;
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: news::opening_line(&talk),
            turn: 0,
            created_at: started_at.clone(),
        };
        let topic = news::topic();
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic.id,
            topic_label: topic.label,
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: Some(talk.shown()),
            guess: None,
            chain: None,
        };
        self.database
            .create_news_session(&session, &opening, &position.level, &news::keep(&talk))?;
        Ok(session)
    }

    /// The placement chat: a friendly first talk that climbs from easy
    /// questions to harder ones until it has heard enough to read a level,
    /// between five answers and twelve. Onboarding opens it, and so does the
    /// level map for a learner who never had one. For a placed learner who
    /// owes the level check (`placement_recheck`), it is that check, and Ella
    /// talks to them as someone she knows.
    pub fn start_placement(&self) -> EllaResult<Session> {
        let learner = self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        let returning = self.placement_is_recheck()?;
        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: self.engine.placement_opening(&learner.name, learner.age, returning)?,
            turn: 0,
            created_at: started_at.clone(),
        };
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: PLACEMENT_TOPIC_ID.into(),
            topic_label: if returning { RECHECK_LABEL } else { PLACEMENT_LABEL }.into(),
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        self.database.create_session(
            &session,
            &opening,
            Some(PLACEMENT_KIND),
            None,
            None,
            &LessonMark::default(),
        )?;
        Ok(session)
    }

    /// The skill a new talk at `position` aims at: the one that most wants
    /// practice, with the latest talks' aims held back.
    fn choose_target(&self, position: &Position) -> EllaResult<Option<String>> {
        let in_play = keys_of(&progress::skills_in_play(position));
        if in_play.is_empty() {
            return Ok(None);
        }
        let known = progress::by_key(&self.database.skill_progress(&in_play)?);
        let recent = self.database.recent_targets()?;
        Ok(progress::choose_target(position, &known, &recent, &today()).map(|placed| placed.key))
    }

    /// Start a chore. The session row is the same shape as a free conversation;
    /// what differs is that it names a chore and a character, and — for ledger
    /// chores — opens a ledger at the authored opening figure.
    pub fn start_chore(&self, chore_id: &str) -> EllaResult<Session> {
        let chore = find_chore(chore_id)
            .ok_or_else(|| EllaError::NotFound(format!("No chore called {chore_id}.")))?;
        let character = find_character(&chore.character_id).ok_or_else(|| {
            EllaError::Engine(format!(
                "Chore {chore_id} names character {} which is not in the cast.",
                chore.character_id
            ))
        })?;
        let learner = self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        self.check_first()?;

        let ledger_opening = match &chore.win {
            WinCondition::Ledger(spec) => Some(spec.opening),
            WinCondition::Rubric { .. } => None,
        };
        let (position, _) = self.placement()?;
        let context = ChoreContext {
            chore_id: chore.id.clone(),
            level: position.level.clone(),
            character: character.clone(),
            setting: chore.setting.clone(),
            learner_goal: chore.learner_goal.clone(),
            character_brief: chore.character_brief.clone(),
            max_turns: chore.max_turns,
            ledger: match &chore.win {
                WinCondition::Ledger(spec) => Some(LedgerTurn {
                    spec: spec.clone(),
                    current: spec.opening,
                    agreed: false,
                }),
                WinCondition::Rubric { .. } => None,
            },
        };

        let started_at = now();
        let opening = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: self.engine.opening_in_chore(&context, &learner.name)?,
            turn: 0,
            created_at: started_at.clone(),
        };
        let session = Session {
            id: Uuid::new_v4().to_string(),
            topic_id: chore.id.clone(),
            topic_label: chore.title.clone(),
            status: "active".into(),
            started_at,
            completed_at: None,
            messages: vec![opening.clone()],
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        let waiting = self.lesson_waiting(&position)?;
        self.database.create_chore_session(
            &session,
            &opening,
            &chore.id,
            &character.id,
            ledger_opening,
            &position.level,
            &now(),
            waiting,
        )?;
        Ok(session)
    }

    /// Rebuild the chore context for a turn, with the ledger figure as it
    /// currently stands and the character pitched at `level`. `None` for a
    /// free-topic session.
    fn chore_context_for(&self, session_id: &str, level: &str) -> EllaResult<Option<ChoreContext>> {
        let Some((chore_id, character_id)) = self.database.session_chore(session_id)? else {
            return Ok(None);
        };
        let Some(chore) = find_chore(&chore_id) else {
            // The catalog moved under a live session. Degrade to a free
            // conversation rather than failing the turn.
            return Ok(None);
        };
        let character = find_character(&character_id).unwrap_or_else(|| {
            find_character("ella").expect("the cast always contains Ella")
        });
        let ledger = match (&chore.win, self.database.ledger_state(session_id)?) {
            (WinCondition::Ledger(spec), Some((current, agreed))) => Some(LedgerTurn {
                spec: spec.clone(),
                current,
                agreed,
            }),
            _ => None,
        };
        Ok(Some(ChoreContext {
            chore_id: chore.id,
            level: level.into(),
            character,
            setting: chore.setting,
            learner_goal: chore.learner_goal,
            character_brief: chore.character_brief,
            max_turns: chore.max_turns,
            ledger,
        }))
    }

    /// A talk, messages and all; a word talk with its word, for its card.
    pub fn get_session(&self, id: &str) -> EllaResult<Session> {
        let mut session = self.database.session(id)?;
        session.word = self.word_talk_of(id)?.map(|talk| talk.shown());
        session.news = self.news_talk_of(id)?.map(|talk| talk.shown());
        session.guess = match self.guess_talk_of(id)? {
            Some(talk) => {
                let level = match self.database.session_curriculum(id)?.level_code {
                    Some(level) => level,
                    None => self.placement()?.0.level,
                };
                Some(guess::guess_view(&talk, &level))
            }
            None => None,
        };
        session.chain = self.chain_talk_of(id)?.map(|talk| chain::chain_view(&talk));
        Ok(session)
    }

    pub fn send_text_turn(&self, session_id: &str, text: &str) -> EllaResult<TurnResult> {
        let mut trace = LatencyTrace::new("text");
        trace.stage(
            "turn:received",
            &format!("text turn ({} chars)", text.trim().chars().count()),
        );
        let outcome = self.run_turn(session_id, text, Said::Typed, &mut trace);
        finish_turn(outcome, trace)
    }

    /// A turn the window sent for a button, not the learner's own words: in
    /// Guess it, Yes or No on Ella's guess, or the thing written once she
    /// gave up. It is marked so, and its notes leave it out.
    pub fn send_button_turn(&self, session_id: &str, text: &str) -> EllaResult<TurnResult> {
        let mut trace = LatencyTrace::new("text");
        trace.stage("turn:received", &format!("button turn ({} chars)", text.trim().chars().count()));
        let outcome = self.run_turn(session_id, text, Said::Button, &mut trace);
        finish_turn(outcome, trace)
    }

    pub fn send_voice_turn(
        &self,
        session_id: &str,
        samples: Vec<i16>,
        sample_rate: u32,
        browser_transcript: Option<String>,
    ) -> EllaResult<TurnResult> {
        let mut trace = LatencyTrace::new("voice");
        trace.stage(
            "turn:received",
            &format!(
                "voice turn: {} samples @ {} Hz (~{:.0} ms of audio)",
                samples.len(),
                sample_rate,
                if sample_rate > 0 {
                    samples.len() as f64 / sample_rate as f64 * 1_000.0
                } else {
                    0.0
                }
            ),
        );
        let outcome = (|| {
            if sample_rate == 0 {
                return Err(EllaError::Validation(
                    "The microphone reported an invalid sample rate. Reconnect it and try again."
                        .into(),
                ));
            }
            if samples.len() > sample_rate as usize * 90 {
                return Err(EllaError::Validation(
                    "Please keep one answer under 90 seconds.".into(),
                ));
            }

            trace.stage("vad:start", "trimming captured audio to speech");
            let vad_started = Instant::now();
            let vad = trim_to_speech(&samples, sample_rate)?;
            trace.record_vad(
                vad_started.elapsed().as_secs_f64() * 1_000.0,
                vad.input_ms,
                vad.speech_ms,
            );
            trace.stage(
                "vad:done",
                &format!(
                    "took {:.1} ms | input {:.0} ms -> speech {:.0} ms (speech_detected={})",
                    vad_started.elapsed().as_secs_f64() * 1_000.0,
                    vad.input_ms,
                    vad.speech_ms,
                    vad.speech_detected
                ),
            );
            let transcript = if self.engine.uses_native_stt() {
                if !vad.speech_detected {
                    return Err(EllaError::Validation(
                        "I could not detect speech in that recording. Check the selected microphone, move closer, and try again."
                            .into(),
                    ));
                }
                trace.stage("stt:start", "sending trimmed audio to speech-to-text engine");
                let transcription = self.engine.transcribe(&vad.samples, sample_rate)?;
                let piece = SttPiece {
                    part: "whole",
                    audio_ms: vad.input_ms.round() as u64,
                    speech_ms: Some(vad.speech_ms.round() as u64),
                    engine: transcription.engine.clone(),
                    words: transcription.text.split_whitespace().count(),
                    ms: transcription.elapsed_ms.round() as u64,
                    queued_ms: transcription.queued_ms.map(|ms| ms.round() as u64),
                    attempts: Some(transcription.attempts),
                    done_ms: trace.offset_ms(Instant::now()),
                    cut: None,
                };
                trace.record_pieces(vec![piece]);
                trace.stage(
                    "stt:done",
                    &format!(
                        "took {:.1} ms | engine={} backend={}{} | mel={:?} encode={:?} decode={:?} | transcript=\"{}\"",
                        transcription.elapsed_ms,
                        transcription.engine,
                        transcription.backend,
                        transcription
                            .fallback_from
                            .as_deref()
                            .map(|from| format!(" (fell back from {from})"))
                            .unwrap_or_default(),
                        transcription.mel_ms,
                        transcription.encode_ms,
                        transcription.decode_ms,
                        transcription.text
                    ),
                );
                trace.record_stt(
                    transcription.elapsed_ms,
                    transcription.engine,
                    transcription.backend,
                    transcription.fallback_from,
                    transcription.mel_ms,
                    transcription.encode_ms,
                    transcription.decode_ms,
                );
                transcription.text
            } else {
                match browser_transcript {
                    Some(text) if !text.trim().is_empty() => {
                        trace.record_browser_stt();
                        trace.stage(
                            "stt:browser",
                            &format!("using browser Web Speech transcript: \"{}\"", text.trim()),
                        );
                        text
                    }
                    _ => self.engine.transcribe(&vad.samples, sample_rate)?.text,
                }
            };
            let transcript = self.spoken_answer(transcript, &mut trace);
            self.run_turn(session_id, &transcript, Said::Spoken, &mut trace)
        })();
        finish_turn(outcome, trace)
    }

    /// Open a streaming voice turn: audio arrives in pushes while the learner
    /// is still speaking, and chunks are transcribed in the background so only
    /// the short tail sits on the critical path after stop.
    pub fn begin_voice_stream(&self, session_id: &str) -> EllaResult<String> {
        let session = self.database.session(session_id)?;
        if session.status != "active" {
            return Err(EllaError::Conflict(
                "This conversation has already ended.".into(),
            ));
        }
        // Live chunked transcription only exists for the native STT route.
        // Without it the buffered turn is the working path -- it carries the
        // whole recording instead of the streaming tail -- so refuse here and
        // let the caller fall back to `send_voice_turn`.
        if !self.engine.uses_native_stt() {
            return Err(EllaError::Conflict(
                "Live chunked transcription needs the native speech engine.".into(),
            ));
        }
        let stream_id = Uuid::new_v4().to_string();
        let mut streams = self.streams.lock().unwrap_or_else(|p| p.into_inner());
        // A learner has one live recording at a time: drop stale streams for
        // the same session (e.g. after an interrupted turn).
        streams.retain(|_, stream| stream.session_id != session_id);
        streams.insert(
            stream_id.clone(),
            VoiceStream {
                session_id: session_id.into(),
                sample_rate: 0,
                pending: Vec::new(),
                total_samples: 0,
                chunks: Vec::new(),
            },
        );
        eprintln!("[LATENCY]     stt-stream> stream {stream_id} opened for live chunked transcription");
        Ok(stream_id)
    }

    pub fn push_voice_stream(
        &self,
        stream_id: &str,
        samples: Vec<i16>,
        sample_rate: u32,
    ) -> EllaResult<()> {
        if sample_rate == 0 {
            return Err(EllaError::Validation(
                "The microphone reported an invalid sample rate.".into(),
            ));
        }
        let mut streams = self.streams.lock().unwrap_or_else(|p| p.into_inner());
        let stream = streams.get_mut(stream_id).ok_or_else(|| {
            EllaError::Conflict("This voice stream is no longer active.".into())
        })?;
        stream.sample_rate = sample_rate;
        stream.total_samples += samples.len();
        if stream.total_samples > sample_rate as usize * 90 {
            return Err(EllaError::Validation(
                "Please keep one answer under 90 seconds.".into(),
            ));
        }
        stream.pending.extend_from_slice(&samples);

        let target = sample_rate as usize * STREAM_CHUNK_TARGET_SECS;
        while stream.pending.len() >= target {
            let search_from = stream.pending.len() - sample_rate as usize * STREAM_CUT_SEARCH_SECS;
            let cut = quietest_cut_index(
                &stream.pending,
                sample_rate,
                search_from,
                stream.pending.len(),
            )
            .max(sample_rate as usize); // never dispatch a sub-second chunk
            self.dispatch_chunk(stream, cut, false);
        }
        let enough = sample_rate as usize * (PAUSE_AFTER_SPEECH_MS + PAUSE_CUT_MS) / 1_000;
        if stream.pending.len() >= enough {
            if let Some(cut) =
                pause_cut_index(&stream.pending, sample_rate, PAUSE_CUT_MS, PAUSE_AFTER_SPEECH_MS)
            {
                self.dispatch_chunk(stream, cut, true);
            }
        }
        Ok(())
    }

    /// Sends the first `cut` samples of what is pending to speech-to-text on a
    /// thread of their own, while the learner goes on.
    fn dispatch_chunk(&self, stream: &mut VoiceStream, cut: usize, at_pause: bool) {
        let sample_rate = stream.sample_rate;
        let head = stream.pending.drain(..cut).collect::<Vec<i16>>();
        let index = stream.chunks.len();
        let engine = Arc::clone(&self.engine);
        eprintln!(
            "[LATENCY]     stt-stream> dispatching chunk {index} (~{:.0} ms audio{}) while learner is still speaking",
            head.len() as f64 * 1_000.0 / sample_rate as f64,
            if at_pause { ", cut at a pause" } else { "" }
        );
        stream.chunks.push(thread::spawn(move || StreamChunkOutcome {
            at_pause,
            ..transcribe_stream_chunk(&engine, index, head, sample_rate)
        }));
    }

    pub fn cancel_voice_stream(&self, stream_id: &str) {
        let mut streams = self.streams.lock().unwrap_or_else(|p| p.into_inner());
        if streams.remove(stream_id).is_some() {
            eprintln!("[LATENCY]     stt-stream> stream {stream_id} cancelled");
        }
    }

    pub fn finish_voice_stream_turn(
        &self,
        stream_id: &str,
        tail_samples: Vec<i16>,
        sample_rate: u32,
        browser_transcript: Option<String>,
    ) -> EllaResult<TurnResult> {
        let mut trace = LatencyTrace::new("voice");
        let outcome = (|| {
            let mut stream = {
                let mut streams = self.streams.lock().unwrap_or_else(|p| p.into_inner());
                streams.remove(stream_id).ok_or_else(|| {
                    EllaError::Conflict("This voice stream is no longer active.".into())
                })?
            };
            let sample_rate = if sample_rate > 0 {
                sample_rate
            } else {
                stream.sample_rate
            };
            if sample_rate == 0 {
                return Err(EllaError::Validation(
                    "The microphone reported an invalid sample rate.".into(),
                ));
            }
            stream.pending.extend_from_slice(&tail_samples);
            stream.total_samples += tail_samples.len();
            let total_ms = stream.total_samples as f64 * 1_000.0 / sample_rate as f64;
            trace.stage(
                "turn:received",
                &format!(
                    "streamed voice turn: {} background chunks + {} tail samples (~{total_ms:.0} ms total audio)",
                    stream.chunks.len(),
                    stream.pending.len(),
                ),
            );
            trace.record_vad(0.0, total_ms, total_ms);

            let transcript = if self.engine.uses_native_stt() {
                trace.stage(
                    "stt:start",
                    "transcribing tail chunk and joining background chunks",
                );
                let stt_started = Instant::now();
                let tail_outcome = if stream.pending.len() >= sample_rate as usize / 4 {
                    let index = stream.chunks.len();
                    Some(StreamChunkOutcome {
                        tail: true,
                        ..transcribe_stream_chunk(
                            &self.engine,
                            index,
                            std::mem::take(&mut stream.pending),
                            sample_rate,
                        )
                    })
                } else {
                    None
                };
                let mut outcomes = Vec::new();
                for handle in stream.chunks {
                    match handle.join() {
                        Ok(outcome) => outcomes.push(outcome),
                        Err(_) => eprintln!(
                            "[LATENCY]     stt-stream> a background chunk thread panicked; its words are lost"
                        ),
                    }
                }
                outcomes.extend(tail_outcome);
                let stt_elapsed = stt_started.elapsed().as_secs_f64() * 1_000.0;
                let joined = outcomes
                    .iter()
                    .map(|outcome| outcome.text.trim())
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                let engines_used = outcomes
                    .iter()
                    .map(|outcome| outcome.engine.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let any_fallback = outcomes.iter().any(|outcome| outcome.fell_back);
                trace.stage(
                    "stt:done",
                    &format!(
                        "took {stt_elapsed:.1} ms on the critical path | {} chunks [{engines_used}] | transcript=\"{joined}\"",
                        outcomes.len()
                    ),
                );
                trace.record_stt(
                    stt_elapsed,
                    "streamed-chunks".into(),
                    engines_used,
                    any_fallback.then(|| "canary-chunk".into()),
                    None,
                    None,
                    None,
                );
                let pieces = outcomes.iter().map(|outcome| outcome.piece(&trace)).collect();
                trace.record_pieces(pieces);
                if joined.is_empty() {
                    // Every chunk came back empty. The real cause (an engine
                    // failure vs. a quiet learner) is worth knowing when we're
                    // chasing a bug, but it is not worth reading out loud to a
                    // learner — so it goes to the log and the trace, not the
                    // message a caller sees. `NO_SPEECH_DETECTED:` is a stable
                    // marker the frontend matches on to decide whether to have
                    // Ella speak a retry prompt; the sentence after it is what
                    // shows up if that fails and the generic error path is
                    // used instead.
                    let reasons = outcomes
                        .iter()
                        .filter_map(|outcome| outcome.error.as_deref())
                        .collect::<Vec<_>>();
                    eprintln!(
                        "[LATENCY]     stt-stream> all {} parts came back empty; first cause: {}",
                        outcomes.len(),
                        reasons.first().copied().unwrap_or("no chunk reported an error")
                    );
                    return Err(EllaError::Validation(
                        "NO_SPEECH_DETECTED: I couldn't hear any words in that recording. \
                         Move closer to the microphone and try again."
                            .into(),
                    ));
                }
                joined
            } else {
                match browser_transcript {
                    Some(text) if !text.trim().is_empty() => {
                        trace.record_browser_stt();
                        text
                    }
                    _ => {
                        return Err(EllaError::Engine(
                            "I captured your voice, but native speech recognition is not enabled in demo mode. Try typing or start local engine mode."
                                .into(),
                        ))
                    }
                }
            };
            let transcript = self.spoken_answer(transcript, &mut trace);
            self.run_turn(&stream.session_id, &transcript, Said::Spoken, &mut trace)
        })();
        finish_turn(outcome, trace)
    }

    /// A spoken answer as the turn takes it: cut back to `ANSWER_CHARS`
    /// rather than refused (`within_answer_limit`), noted as `answer_trimmed`.
    fn spoken_answer(&self, transcript: String, trace: &mut LatencyTrace) -> String {
        match within_answer_limit(&transcript) {
            Some(kept) => {
                trace.stage(
                    "stt:trimmed",
                    &format!(
                        "answer of {} characters cut to its first {}",
                        transcript.trim().chars().count(),
                        kept.chars().count()
                    ),
                );
                trace.note("answer_trimmed");
                kept
            }
            None => transcript,
        }
    }

    fn run_turn(
        &self,
        session_id: &str,
        text: &str,
        said: Said,
        trace: &mut LatencyTrace,
    ) -> EllaResult<TurnResult> {
        let clean = text.trim();
        if clean.is_empty() {
            return Err(EllaError::Validation("Say or type something first.".into()));
        }
        if clean.chars().count() > ANSWER_CHARS {
            return Err(EllaError::Validation(
                "Please keep one answer under 800 characters.".into(),
            ));
        }
        let db_load_started = Instant::now();
        let session = self.database.session(session_id)?;
        trace.stage(
            "db:session-loaded",
            &format!(
                "took {:.1} ms | {} prior messages",
                db_load_started.elapsed().as_secs_f64() * 1_000.0,
                session.messages.len()
            ),
        );
        if session.status != "active" {
            return Err(EllaError::Conflict(
                "This conversation has already ended.".into(),
            ));
        }
        let learner = self.database.signed_in_learner()?.ok_or_else(|| {
            EllaError::Conflict("Tell Ella your name before starting a conversation.".into())
        })?;
        let turn = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Learner)
            .count() as u32
            + 1;
        let curriculum_meta = self.database.session_curriculum(session_id)?;
        // The level the talk began at, so its instructions read the same from
        // the first turn to the last — and stay in llama.cpp's cached prefix —
        // even when another talk's assessment moves the learner on meanwhile.
        let level = match curriculum_meta.level_code.clone() {
            Some(level) => level,
            None => self.placement()?.0.level,
        };
        // Word of the day is the app's own talk, with its own way through.
        if curriculum_meta.kind.as_deref() == Some(WORD_KIND) {
            let kept = curriculum_meta.word_talk.as_deref();
            return self.run_word_turn(&session, &learner, turn, &level, kept, clean, trace);
        }
        // So is News talk.
        if curriculum_meta.kind.as_deref() == Some(NEWS_KIND) {
            let kept = curriculum_meta.news_talk.as_deref();
            return self.run_news_turn(&session, &learner, turn, &level, kept, clean, trace);
        }
        // And Guess it.
        if curriculum_meta.kind.as_deref() == Some(GUESS_KIND) {
            let kept = curriculum_meta.guess_talk.as_deref();
            let result = self.run_guess_turn(&session, &learner, turn, &level, kept, clean, trace)?;
            // A button's turn is marked so: its text says nothing of which it was.
            if said == Said::Button {
                self.database.mark_button_turn(&result.learner_message.id)?;
            }
            return Ok(result);
        }
        // And Word chain, judged with no model.
        if curriculum_meta.kind.as_deref() == Some(CHAIN_KIND) {
            let kept = curriculum_meta.chain_talk.as_deref();
            return self.run_chain_turn(&session, &learner, turn, &level, kept, clean, said, trace);
        }
        // A chore session carries a character, a setting and a hidden brief; a
        // free-topic session carries none of that and behaves exactly as before.
        let chore_context = self.chore_context_for(session_id, &level)?;
        // Ella's lesson teaches its skill, paced by her judgement of each
        // answer so far. One whose skill the curriculum no longer has carries
        // on as a talk.
        let lesson = match curriculum_meta.kind.as_deref() {
            Some(LESSON_KIND) => match curriculum_meta.target_skill.as_deref().and_then(strand_of) {
                Some(strand) => Some(LessonTurn {
                    strand,
                    strengths: curriculum_meta.lesson_strengths.clone(),
                    age: learner.age,
                    judged: self.database.lesson_judgements(session_id)?,
                }),
                None => None,
            },
            _ => None,
        };
        // Ella's help, in any kind of talk, comes before anything else.
        let help = help_for(clean, &ella_said(&session), learner.age, trace);
        let flagged = safety::flagged(clean);
        // A placement answer the filter flagged never ends the chat: the reply
        // to it asks the dodged question again, which only makes sense if the
        // chat carries on. Nor does one that gets Ella's help. The pending
        // check is left for the next answer.
        let brief = match curriculum_meta.kind.as_deref() == Some(PLACEMENT_KIND) {
            true => Some(PlacementBrief {
                age: learner.age,
                closing: help.is_none() && !flagged && self.placement_closes(session_id, turn),
                returning: self.placement_is_recheck()?,
            }),
            false => None,
        };
        let (talk, topic) = match (&brief, &chore_context) {
            (Some(_), _) => ("placement", session.topic_id.as_str()),
            (None, Some(context)) => ("chore", context.chore_id.as_str()),
            (None, None) if lesson.is_some() => (LESSON_KIND, session.topic_id.as_str()),
            (None, None) => ("free", session.topic_id.as_str()),
        };
        trace.record_talk(session_id, talk, topic, &level, turn);
        let pitch = Pitch {
            level,
            focus: curriculum_meta.target_skill.as_deref().and_then(focus_for),
        };
        let (learner_name, learner_age) = (learner.name.clone(), learner.age);
        let request = TutorRequest {
            learner_name: learner.name,
            topic_id: session.topic_id.clone(),
            topic_label: session.topic_label.clone(),
            messages: session.messages.clone(),
            learner_text: clean.into(),
            turn,
            chore: chore_context.clone(),
            pitch,
            placement: brief.clone(),
            lesson: lesson.clone(),
        };
        // Made before the reply is written, so the laptop can say a free
        // talk's statements as it writes them (early speech). Any other
        // reply sends nothing to the window until the turn is saved below.
        let speech = self.turn_speech_ahead(session_id, turn);
        let mut generated = if let Some(line) = &help {
            GeneratedReply::plain(line.clone(), 0.0, 0.0)
        } else if flagged {
            // Skip the model entirely: a live session showed it does not
            // reliably self-correct once one turn slips into a soft,
            // validating register, so a flagged turn must never reach it.
            // Re-ask the most recent Ella question on every flagged turn.
            // The learner's current response is not in session history yet.
            let question = request
                .messages
                .iter()
                .rev()
                .find(|message| message.speaker == Speaker::Ella)
                .and_then(|message| trailing_question(&message.content));
            trace.stage("llm:skipped", "learner turn flagged by the content filter");
            trace.note("flagged");
            GeneratedReply::plain(safety::redirect_reply(question), 0.0, 0.0)
        } else {
            trace.stage(
                "llm:start",
                &format!("requesting tutor reply for turn {turn} ({} history messages)", request.messages.len()),
            );
            trace.record_llm_start();
            self.engine
                .reply_speaking(&request, speech.clone().map(|speech| speech as Arc<dyn SpeechSink>))?
        };
        trace.record_llm(generated.ttft_ms, generated.completion_ms);
        trace.stage(
            "llm:done",
            &format!(
                "ttft={:.1} ms completion={:.1} ms | {} chars reply=\"{}\"",
                generated.ttft_ms,
                generated.completion_ms,
                generated.text.trim().chars().count(),
                generated.text.trim()
            ),
        );
        // What she has already said cannot be taken back, so the reply saved
        // starts with it. The engine's reply already does unless a rewrite
        // replaced it, and then what she said is kept ahead of the rewrite,
        // less the rewrite's opening that only says it again.
        let heard = speech.as_ref().map(|speech| speech.heard_early()).unwrap_or_default();
        let reply = after_what_was_heard(&heard, generated.text.trim(), generated.regenerated, clean);
        if reply.is_empty() {
            return Err(EllaError::Engine("Ella returned an empty reply.".into()));
        }
        trace.record_words(clean, &reply);
        let created_at = now();
        // A no-op on ordinary text; redacts anything rustrict recognizes as
        // profane, offensive, or sexual before it is written to the
        // transcript. `request.learner_text` (already sent to the model, or
        // not, above) is left as `clean` — this only affects what gets
        // persisted and read back later.
        let learner_message = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Learner,
            content: safety::censor(clean, flagged),
            turn,
            created_at: created_at.clone(),
        };
        let ella_message = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: reply.clone(),
            turn,
            created_at: created_at.clone(),
        };

        let db_persist_started = Instant::now();
        // Her judgement of the answer, which the lesson's next reply is paced by.
        let skill_used = lesson.as_ref().and(generated.marks.used);
        self.database.persist_turn(
            session_id,
            &learner_message,
            &ella_message,
            trace.spoken_ms(),
            skill_used,
        )?;
        trace.stage(
            "db:turn-persisted",
            &format!(
                "took {:.1} ms",
                db_persist_started.elapsed().as_secs_f64() * 1_000.0
            ),
        );
        // Voice is an enhancement, not a transaction dependency: if Piper is
        // missing or fails, the persisted text turn remains fully usable.
        //
        // The turn is saved, so now it can be heard. A reply whose sentences
        // were synthesized while it was being written is released: those ready
        // go to the window at once, with the whole text, and the rest follow as
        // Piper finishes them, so Ella starts talking without waiting for the
        // last one. Any other reply is said now, on the clock.
        //
        // A reply some of which was heard before it was settled goes on from
        // there: what was released or played already is not said again.
        if let Some(speech) = &speech {
            speech.settle(&reply);
        }
        let spoke_early = speech.as_ref().is_some_and(|speech| speech.spoke_early());
        let sink = speech.clone().map(|speech| speech as Arc<dyn SpeechSink>);
        let (audio, speech_words, speech_phonemes, streamed_segments) =
            match generated.pending.take() {
                Some(pending) => {
                    if let Some(sink) = sink.clone() {
                        pending.release(sink);
                    }
                    match pending.finish() {
                        Some(synthesized) => {
                            trace.record_tts(synthesized.first_audio_ms, synthesized.completion_ms);
                            trace.record_tts_path("overlapped");
                            trace.stage(
                                "tts:overlapped",
                                &format!(
                                    "reply synthesized during generation | first_audio={} completion={} | {} sentence(s) streamed",
                                    synthesized
                                        .first_audio_ms
                                        .map(|ms| format!("{ms:.1} ms"))
                                        .unwrap_or_else(|| "-".into()),
                                    synthesized
                                        .completion_ms
                                        .map(|ms| format!("{ms:.1} ms"))
                                        .unwrap_or_else(|| "-".into()),
                                    synthesized.segments,
                                ),
                            );
                            (
                                synthesized.audio,
                                synthesized.words,
                                synthesized.phonemes,
                                synthesized.segments,
                            )
                        }
                        // Piper broke off partway. The window is told nothing
                        // was played, and gets the whole recording instead of
                        // a reply that stops mid-thought.
                        None if !spoke_early => {
                            trace.note("piper_broke");
                            self.speak_on_clock(&reply, None, trace)
                        }
                        None => {
                            trace.note("piper_broke");
                            self.speak_on(&reply, speech.as_deref(), sink, trace)
                        }
                    }
                }
                None if spoke_early => self.speak_on(&reply, speech.as_deref(), sink, trace),
                None => self.speak_on_clock(&reply, sink, trace),
            };
        trace.record_tts_sentences(streamed_segments);
        if streamed_segments > 0 {
            if let Some(sent) = speech.as_ref().and_then(|speech| speech.first_sent()) {
                trace.record_speech(sent);
            }
        }
        // The app owns the number. `named_figure` is only ever accepted when it
        // is legal for this spec, so a character that concedes too far in prose
        // still does not move the ledger.
        let ledger_view = match chore_context.as_ref().and_then(|c| c.ledger.clone()) {
            Some(ledger) => {
                let next = generated
                    .named_figure
                    .filter(|value| ledger.spec.accepts(ledger.current, *value))
                    .unwrap_or(ledger.current);
                let agreed = ledger.agreed || generated.signal == Some(TurnSignal::Deal);
                self.database
                    .save_ledger_state(session_id, next, agreed, &created_at)?;
                Some(LedgerView {
                    unit: ledger.spec.unit.clone(),
                    current: next,
                    target: ledger.spec.target,
                    opening: ledger.spec.opening,
                    progress: ledger.spec.progress(next),
                    agreed,
                    reached_target: ledger.spec.reached_target(next),
                    regenerated: generated.regenerated,
                })
            }
            None => None,
        };

        // A chore is over when the character signs off, when the ledger has
        // gone as far as it goes, or when the turn budget runs out — not on a
        // fixed count. A free conversation has no decision to reach, so three
        // turns of practice remains the point at which stopping is fine.
        //
        // The placement chat is its own: it ends when it has heard enough.
        //
        // An answer that got Ella's help is no place to stop, in any of them.
        let suggested_complete = match (&brief, chore_context.as_ref()) {
            _ if help.is_some() => false,
            (Some(brief), _) => brief.closing,
            (None, Some(context)) => {
                generated.signal.is_some()
                    || ledger_view.as_ref().is_some_and(|ledger| ledger.agreed)
                    || turn >= context.max_turns
            }
            (None, None) => turn >= 3,
        };

        // Over for good, not merely a fine place to stop. Ella has just spoken
        // the closing line `free_closing_note` asked her for, so the session is
        // closed here instead of waiting for a button nothing was pressing:
        // that note fires on every turn from `FREE_TOPIC_TURNS` onward, and
        // with nothing acting on it the cab conversation wished the learner
        // well on turn 6 and then again on turn 7.
        //
        // Only the hard endings close the session, and a chore's deal is one.
        // It used to be left for the learner to close, but nothing on the talk
        // screen offers that: the deposit talk on the Windows test laptop
        // agreed Rs 1000 at turn 6 and ran on to the turn limit at 12, the
        // tenant saying "Thank you" and "Okay, give it back" to finish it and
        // the landlord answering "I return Rs 1000 now". The character's
        // agreement is its last line, and the recap follows it. A `[WALK]`
        // still leaves the talk open.
        //
        // The placement chat closes on its goodbye, and its level is read
        // afterwards, by `assess_session`, while Ella is still saying it.
        //
        // Ella's lesson closes on her goodbye: by the thirtieth answer, or
        // whenever she says goodbye of her own accord, as Ella Mobile's puts
        // Finish in the mic's place.
        //
        // None of them closes on Ella's help, though the learner's answer was
        // the talk's last: her line stays in front of them, and the one for a
        // loss asks whether they want to keep talking. The next reply closes it.
        let conversation_over = match (&brief, chore_context.as_ref()) {
            _ if help.is_some() => false,
            (Some(brief), _) => brief.closing,
            (None, Some(context)) => {
                turn >= context.max_turns || ledger_view.as_ref().is_some_and(|ledger| ledger.agreed)
            }
            (None, None) if lesson.is_some() => lesson_prompt::lesson_over(turn, generated.marks.goodbye),
            (None, None) => turn >= FREE_TOPIC_TURNS,
        };
        trace.record_talk_over(conversation_over);
        // `persist_turn` above already wrote this turn, so the summary counts it.
        let session_summary = if conversation_over {
            Some(self.complete_session(session_id)?)
        } else {
            if let Some(brief) = &brief {
                self.schedule_placement_check(session_id, &learner_name, learner_age, brief.returning, turn);
            }
            None
        };

        Ok(TurnResult {
            learner_message,
            ella_message,
            correction: gentle_correction(clean),
            suggested_complete,
            session_summary,
            audio,
            timings: None,
            ledger: ledger_view,
            signal: generated.signal,
            speech_words,
            speech_phonemes,
            streamed_segments,
            word: None,
            guess: None,
            chain: None,
        })
    }

    /// One answer in a Word of the day talk (Ella Mobile's `wordTurn`). The
    /// talk moves on here, never in the model: an example to follow for a
    /// learner who does not know, the question again when Ella could not make
    /// out the answer, else her words on the answer and her own question
    /// about it, or the word's next question. Once the last is answered, the
    /// talk closes, as a free talk does on its last turn.
    ///
    /// Her words, and her judgement of whether they knew the word, are the
    /// cloud's model's (`TutorEngine::cloud_json`), and without it her own
    /// fixed lines (`crate::words`). Nothing is asked of the laptop's model.
    /// A flagged answer, one that needs Ella's help (`help_for`), or a concern
    /// the model heard, leaves the talk where it was.
    #[allow(clippy::too_many_arguments)]
    fn run_word_turn(
        &self,
        session: &Session,
        learner: &Learner,
        turn: u32,
        level: &str,
        kept: Option<&str>,
        clean: &str,
        trace: &mut LatencyTrace,
    ) -> EllaResult<TurnResult> {
        trace.record_talk(&session.id, WORD_KIND, words::WORD_TOPIC_ID, level, turn);
        let talk = kept
            .and_then(words::read_word_talk)
            .unwrap_or_else(|| words::plan_word(level, &[]));
        let entry = talk.entry();
        let name = first_name(&learner.name);
        let said_before: Vec<&str> = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.as_str())
            .collect();
        let concern = || {
            trace_note_concern();
            safety::concern_line(&said_before, learner.age)
        };
        let mut timed = None;
        let mut ask_cloud = |messages: Vec<serde_json::Value>, why: &'static str| {
            let answer = self.engine.cloud_json(&messages, why)?;
            timed = Some((answer.ttft_ms, answer.ms));
            Some(answer.value)
        };
        trace.record_llm_start();
        let flagged = safety::flagged(clean);
        let (after, reply) = if let Some(line) = help_for(clean, &said_before, learner.age, trace) {
            (talk.clone(), line)
        } else if flagged {
            // As in any talk: the model never hears it, and the question it
            // dodged comes again.
            trace.stage("llm:skipped", "learner turn flagged by the content filter");
            trace.note("flagged");
            (talk.clone(), safety::redirect_reply(Some(&talk.current_ask())))
        } else if let Some(revised) = talk.revising_now() {
            // Revising an earlier word: whether they still know what it means
            // is judged as today's word's is, with no clues, and Ella's line
            // on it is her own fixed one (Ella Mobile's `afterRevising`). One
            // this build's lists do not have is not asked about: she moves on.
            let Some(revised) = words::day_word(&revised.word) else {
                let (next, line, _) = words::after_revising(&talk, Knew::Said, name);
                return self.finish_word_turn(session, turn, clean, flagged, next, line, trace, None);
            };
            // Only a bare "I don't know" goes unheard by the model: one that
            // says more may hold a concern.
            let scripted = words::scripted_knowing(clean);
            let judged = (!words::only_stuck(clean))
                .then(|| {
                    let messages = word_prompt::knowing_messages(
                        revised,
                        word_prompt::Asking::Revising,
                        talk.revise_explain,
                        &[],
                        clean,
                    );
                    ask_cloud(messages, "word_revising")
                })
                .flatten()
                .and_then(|value| word_prompt::read_knowing(&value));
            match judged {
                Some(Knowing::Concern) => (talk.clone(), concern()),
                Some(Knowing::Knew(knew)) => {
                    let (next, line, _) = words::after_revising(&talk, knew, name);
                    (next, line)
                }
                None => {
                    let (next, line, _) = words::after_revising(&talk, scripted, name);
                    (next, line)
                }
            }
        } else if talk.meaning != Meaning::Told {
            // Whether they know the word comes first: her next line tells them
            // what it means and asks her first question, or after a bare yes
            // asks them to say what it means. Only a bare "I don't know" needs
            // no model to judge it: one that says more may hold a concern.
            let scripted = words::scripted_knowing(clean);
            let judged = (!words::only_stuck(clean))
                .then(|| {
                    let explaining = talk.meaning == Meaning::Explain;
                    let messages = word_prompt::knowing_messages(
                        entry,
                        word_prompt::Asking::Today,
                        explaining,
                        &talk.clues_given(),
                        clean,
                    );
                    ask_cloud(messages, "word_knowing")
                })
                .flatten()
                .and_then(|value| word_prompt::read_knowing(&value));
            match judged {
                Some(Knowing::Concern) => (talk.clone(), concern()),
                Some(Knowing::Knew(knew)) => words::after_knowing(&talk, knew),
                None => words::after_knowing(&talk, scripted),
            }
        } else {
            // Ella's words come first, but for a learner who said they do not
            // know: whether she could make out the answer decides where the
            // talk goes.
            let step = talk.step();
            // "I don't know" on the day of I holds the word: the model says
            // whether it used it. Only a bare "I don't know" goes unheard by
            // it: one that says more may hold a concern.
            let stuck = words::stuck_on(clean);
            let reaction = (!(stuck && words::only_stuck(clean)) || words::holds_word(clean, entry))
                .then(|| {
                    let messages = word_prompt::word_messages(
                        entry,
                        step,
                        level,
                        talk.next_question(),
                        &session.messages,
                        clean,
                    );
                    ask_cloud(messages, "word")
                })
                .flatten()
                .and_then(|value| word_prompt::read_word_reaction(&value, step))
                // A line she must not say is her own fixed one instead.
                .filter(|reaction| match reaction {
                    Reaction::Said { text, ask, .. } => {
                        !safety::flagged(text) && !ask.as_deref().is_some_and(safety::flagged)
                    }
                    Reaction::Unclear | Reaction::Concern => true,
                });
            let scripted = || words::scripted_reaction(entry, clean, step);
            let (answer, reaction) = match reaction {
                Some(Reaction::Concern) => return self.finish_word_turn(session, turn, clean, flagged, talk, concern(), trace, timed),
                // Unclear needs no words of hers: the question comes again.
                // Should the answer hold the word after all, her fixed ones do.
                Some(Reaction::Unclear) => (
                    WordAnswer { said: clean.into(), unclear: true, ..WordAnswer::default() },
                    scripted(),
                ),
                Some(Reaction::Said { text, used, ask }) => (
                    WordAnswer { said: clean.into(), unclear: false, used, ask },
                    text,
                ),
                None => (
                    WordAnswer { said: clean.into(), ..WordAnswer::default() },
                    if stuck { String::new() } else { scripted() },
                ),
            };
            let (next, step) = words::after_answer(&talk, &answer);
            let line = words::move_line(&step, &reaction, entry, name);
            (next, line)
        };
        self.finish_word_turn(session, turn, clean, flagged, after, reply, trace, timed)
    }

    /// The rest of a word talk's turn, once Ella's line is settled: the turn
    /// and where the talk is after it are kept together, she says it, and on
    /// the last question's answer the talk closes. `flagged` is the content
    /// filter's decision on `clean`, which the saved copy follows.
    #[allow(clippy::too_many_arguments)]
    fn finish_word_turn(
        &self,
        session: &Session,
        turn: u32,
        clean: &str,
        flagged: bool,
        after: WordTalk,
        reply: String,
        trace: &mut LatencyTrace,
        timed: Option<(f64, f64)>,
    ) -> EllaResult<TurnResult> {
        let kept = words::keep(&after);
        // The talk closes once today's word is done and the earlier words
        // after it have all been asked.
        let over = after.finished();
        let card = Some(after.shown());
        self.finish_mode_turn(session, turn, clean, flagged, over, card, reply, trace, timed, "word_scripted", &|learner, ella, spoken_ms| {
            self.database.persist_word_turn(&session.id, learner, ella, spoken_ms, &kept)
        })
    }

    /// One answer in a News talk (Ella Mobile's `newsTurn`). The talk moves on
    /// here, never in the model: an example to follow for a learner who does
    /// not know, the question again when Ella could not make out the answer,
    /// else the next question after her few words on the answer; after the
    /// third, the talk closes. A flagged answer, one that needs Ella's help
    /// (`help_for`) or a concern leaves the talk where it was, and so does a
    /// question about a word, which Ella explains before asking her question
    /// again.
    ///
    /// Her words are the cloud's model's (`infrastructure::news_prompt`), and
    /// without it her own fixed lines (`crate::news`). Nothing is asked of
    /// the laptop's model.
    #[allow(clippy::too_many_arguments)]
    fn run_news_turn(
        &self,
        session: &Session,
        learner: &Learner,
        turn: u32,
        level: &str,
        kept: Option<&str>,
        clean: &str,
        trace: &mut LatencyTrace,
    ) -> EllaResult<TurnResult> {
        trace.record_talk(&session.id, NEWS_KIND, news::NEWS_TOPIC_ID, level, turn);
        let talk = kept.and_then(news::read_news_talk).ok_or_else(|| {
            EllaError::Conflict("This news talk can't go on. Start it again from Home.".into())
        })?;
        let asked = talk.asked().clone();
        let said_before: Vec<&str> = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.as_str())
            .collect();
        let concern = || {
            trace_note_concern();
            safety::concern_line(&said_before, learner.age)
        };
        let mut timed = None;
        let mut ask_cloud = |messages: Vec<serde_json::Value>, why: &'static str| {
            let answer = self.engine.cloud_json(&messages, why)?;
            timed = Some((answer.ttft_ms, answer.ms));
            Some(answer.value)
        };
        trace.record_llm_start();
        let answered = NewsAnswer::said(clean);
        let (_, first) = news::after_answer(&talk, &answered);
        let flagged = safety::flagged(clean);
        let (after, reply) = if let Some(line) = help_for(clean, &said_before, learner.age, trace) {
            (talk.clone(), line)
        } else if flagged {
            // As in any talk: the model never hears it, and the question it
            // dodged comes again.
            trace.stage("llm:skipped", "learner turn flagged by the content filter");
            trace.note("flagged");
            (talk.clone(), safety::redirect_reply(Some(&asked.ask)))
        } else if let NewsMove::Word { word, .. } = &first {
            // They asked what a word means, and said nothing else: Ella
            // explains it and asks her question again, as often as they ask.
            let meaning = ask_cloud(news_prompt::word_messages(&talk.story, &asked, word, level), "news_word")
                .and_then(|value| news_prompt::read_word(&value));
            match meaning {
                // "What is the meaning of suicide?": Ella's line on help, not a meaning.
                Some(WordMeaning::Concern) => (talk.clone(), concern()),
                Some(WordMeaning::Means(meaning)) => (talk.clone(), news::move_line(&first, &meaning)),
                None => (talk.clone(), news::move_line(&first, &news::word_put(&talk, word))),
            }
        } else if matches!(first, NewsMove::Explain { .. }) {
            // They did not follow the story: Ella tells it more simply, once
            // a talk, and asks her question again. When they said more than
            // that, the model still listens for a concern.
            let worried = news::said_more_than_help(clean)
                && ask_cloud(news_prompt::reaction_messages(&talk.story, &asked, level, clean), "news")
                    .and_then(|value| news_prompt::read_reaction(&value))
                    == Some(NewsReaction::Concern);
            if worried {
                (talk.clone(), concern())
            } else {
                let (next, step) = news::after_answer(&talk, &answered);
                let simpler = ask_cloud(news_prompt::explain_messages(&talk.story), "news_explain")
                    .and_then(|value| news_prompt::read_explain(&value))
                    .unwrap_or_else(|| news::simply_put(&talk));
                (next, news::move_line(&step, &simpler))
            }
        } else {
            // Ella's words come first, but for a learner who said they do not
            // know: whether she could make out the answer decides where the
            // talk goes.
            // Asked to explain once more: as for one who does not know, as
            // `news::after_answer` has it, with nothing for the model to say.
            let stuck = words::stuck_on(clean) || (news::asked_to_explain(clean) && talk.explained);
            // One who says more than that they are stuck may say something
            // Ella must not pass over: the model still listens for a concern,
            // as in the Explain branch, and only that is taken from it.
            let says_more = if news::asked_to_explain(clean) {
                news::said_more_than_help(clean)
            } else {
                !words::only_stuck(clean)
            };
            let worried = stuck
                && says_more
                && ask_cloud(news_prompt::reaction_messages(&talk.story, &asked, level, clean), "news")
                    .and_then(|value| news_prompt::read_reaction(&value))
                    == Some(NewsReaction::Concern);
            if worried {
                return self.finish_news_turn(session, turn, clean, flagged, talk, concern(), trace, timed);
            }
            let reaction = (!stuck)
                .then(|| ask_cloud(news_prompt::reaction_messages(&talk.story, &asked, level, clean), "news"))
                .flatten()
                .map(|value| news_prompt::read_reaction(&value));
            let (text, heard, word) = match reaction {
                Some(Some(NewsReaction::Concern)) => {
                    return self.finish_news_turn(session, turn, clean, flagged, talk, concern(), trace, timed);
                }
                Some(Some(NewsReaction::Said { text, heard, word })) => (text, heard, word),
                Some(Some(NewsReaction::Unclear)) => (String::new(), Some(news::Heard::Unclear), None),
                // No model, or nothing of hers to say: her thanks alone.
                Some(None) => (news::SCRIPTED_REACTION.to_owned(), None, None),
                None if stuck => (String::new(), None, None),
                None => (news::SCRIPTED_REACTION.to_owned(), None, None),
            };
            let (next, step) = news::after_answer(&talk, &NewsAnswer { said: clean.into(), heard, word });
            (next, news::move_line(&step, &text))
        };
        self.finish_news_turn(session, turn, clean, flagged, after, reply, trace, timed)
    }

    /// The rest of a news talk's turn, as for a word talk's. `flagged` is the
    /// content filter's decision on `clean`, which the saved copy follows.
    #[allow(clippy::too_many_arguments)]
    fn finish_news_turn(
        &self,
        session: &Session,
        turn: u32,
        clean: &str,
        flagged: bool,
        after: NewsTalk,
        reply: String,
        trace: &mut LatencyTrace,
        timed: Option<(f64, f64)>,
    ) -> EllaResult<TurnResult> {
        let kept = news::keep(&after);
        self.finish_mode_turn(session, turn, clean, flagged, after.done, None, reply, trace, timed, "news_scripted", &|learner, ella, spoken_ms| {
            self.database.persist_news_turn(&session.id, learner, ella, spoken_ms, &kept)
        })
    }

    /// One turn of a Guess it talk (Ella Mobile's `guessTurn`), as the game
    /// stands: an answer to Ella's question, a button on her guess, the
    /// written thing once she has run out, or a question in the learner's
    /// own game. A flagged answer or question leaves the game where it was,
    /// and the model never hears it; a flagged written thing ends the game
    /// with no point. A concern the model heard in an answer or a question
    /// gets Ella's line on help, as in Word builder and News talk, and leaves
    /// the game where it was; so does one that needs her help (`help_for`), in
    /// any phase. Describing words said aloud are kept for the recap.
    #[allow(clippy::too_many_arguments)]
    fn run_guess_turn(
        &self,
        session: &Session,
        learner: &Learner,
        turn: u32,
        level: &str,
        kept: Option<&str>,
        clean: &str,
        trace: &mut LatencyTrace,
    ) -> EllaResult<TurnResult> {
        trace.record_talk(&session.id, GUESS_KIND, guess::GUESS_TOPIC_ID, level, turn);
        let kept = kept.and_then(guess::read_guess_talk).ok_or_else(|| {
            EllaError::Conflict("This game can't go on. Start Guess it again.".into())
        })?;
        let flagged = safety::flagged(clean);
        let said_before: Vec<&str> = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.as_str())
            .collect();
        if let Some(line) = help_for(clean, &said_before, learner.age, trace) {
            let after = match kept.phase {
                // The window has no way to write another thing once Ella has
                // given up, so that game ends: no point, and nothing said of it.
                Phase::Reveal => GuessTalk { line: line.clone(), ..guess::revealed(&kept, None, None, false) },
                _ => kept,
            };
            return self.finish_guess_turn(session, turn, level, clean, flagged, after, line, trace, None);
        }
        // Her line on help, and the game left where it was, its words with it.
        let before = kept.clone();
        let concern = || {
            trace_note_concern();
            (before.clone(), safety::concern_line(&said_before, learner.age))
        };
        // Only words said aloud: a button, or the thing written, is no word of theirs.
        let spoken = trace.spoken_ms().is_some();
        let talk = if spoken && !flagged {
            GuessTalk { words: guess::with_words(&kept.words, clean), ..kept }
        } else {
            kept
        };
        let mut timed = None;
        let mut ask_cloud = |messages: Vec<serde_json::Value>, why: &'static str| {
            let answer = self.engine.cloud_json(&messages, why)?;
            timed = Some((answer.ttft_ms, answer.ms));
            Some(answer.value)
        };
        trace.record_llm_start();
        if flagged {
            trace.stage("llm:skipped", "learner turn flagged by the content filter");
            trace.note("flagged");
        }
        // As in any talk: the model never hears it, and her line comes again.
        let screened = |talk: &GuessTalk| (talk.clone(), safety::redirect_reply(Some(&talk.line)));
        let ellas_game = talk.game == Game::Ella;
        let after = match talk.phase {
            Phase::Reveal => {
                let word = (!flagged && !guess::forgotten(clean)).then_some(clean);
                // With no judgement from the model, the end makes no claim.
                let fit = word.and_then(|word| {
                    ask_cloud(guess_prompt::fit_messages(&talk, word), "guess_fit")
                        .and_then(|value| guess_prompt::read_fit(&value))
                });
                // The model reads Hindi and Hinglish as meant: an English it
                // gives back that the filter will not take is screened, as the
                // word itself would be, with no point and no note naming it.
                if fit.as_ref().is_some_and(|fit| safety::flagged(&fit.english)) {
                    trace.note("flagged");
                    guess::revealed(&talk, None, None, true)
                } else {
                    guess::revealed(&talk, word, fit.as_ref(), flagged)
                }
            }
            Phase::Guess | Phase::Ask if flagged => {
                let (talk, line) = screened(&talk);
                return self.finish_guess_turn(session, turn, level, clean, flagged, talk, line, trace, timed);
            }
            Phase::Guess if guess::says_yes(clean) => guess::got_it(&talk),
            Phase::Guess if talk.asked >= guess::MOST_QUESTIONS => guess::give_up(&talk),
            Phase::Guess | Phase::Ask if ellas_game => {
                let last = guess::is_last(&talk);
                let value = ask_cloud(guess_prompt::ask_messages(&talk, level, clean, last), "guess_ask");
                if value.as_ref().is_some_and(guess_prompt::heard_concern) {
                    let (talk, line) = concern();
                    return self.finish_guess_turn(session, turn, level, clean, flagged, talk, line, trace, timed);
                }
                let asked = value
                    .and_then(|value| guess_prompt::read_asked(&value, last, guess::scene_of(&talk.scene)))
                    // A line she must not say is her own fixed one instead.
                    .filter(|asked| !safety::flagged(&asked.say))
                    .unwrap_or_else(|| guess::scripted_ask(&talk, last));
                guess::after_answer(&talk, &asked, clean)
            }
            Phase::Ask => {
                let thing = guess_prompt::thing_of(&talk);
                // Only a direct guess finds it here; a question that only mentions it
                // ("Is it bigger than a dog?") is the model's to judge.
                let answered = if talk.thing.is_some() && guess::guessed(clean, &thing) {
                    guess::Answered { found: true, question: true, say: String::new() }
                } else {
                    let value = ask_cloud(guess_prompt::answer_messages(&talk, level, clean), "guess_answer");
                    if value.as_ref().is_some_and(guess_prompt::heard_concern) {
                        let (talk, line) = concern();
                        return self.finish_guess_turn(session, turn, level, clean, flagged, talk, line, trace, timed);
                    }
                    value
                        .and_then(|value| guess_prompt::read_answered(&value, &thing))
                        .filter(|answered| !safety::flagged(&answered.say))
                        .unwrap_or_else(guess::scripted_answer)
                };
                guess::after_question(&talk, &answered, clean)
            }
            // Nothing was asked for: the learner spoke while writing, or at a game's end.
            Phase::Write | Phase::End | Phase::Guess => {
                let line = guess::waiting_line(&talk);
                return self.finish_guess_turn(session, turn, level, clean, flagged, talk, line, trace, timed);
            }
        };
        let line = after.line.clone();
        self.finish_guess_turn(session, turn, level, clean, flagged, after, line, trace, timed)
    }

    /// One word of the learner's in a Word chain talk (Ella Mobile's
    /// `chainTurn`), judged as the game stands, with no model. What the safety
    /// checks would not take is never judged: a learner in distress gets Ella's
    /// help, for their age, which stops the game (`safety::screen`); a rude
    /// word, most often the mic mishearing one, is asked for again, the game
    /// where it was.
    #[allow(clippy::too_many_arguments)]
    fn run_chain_turn(
        &self,
        session: &Session,
        learner: &Learner,
        turn: u32,
        level: &str,
        kept: Option<&str>,
        clean: &str,
        said: Said,
        trace: &mut LatencyTrace,
    ) -> EllaResult<TurnResult> {
        trace.record_talk(&session.id, CHAIN_KIND, chain::CHAIN_TOPIC_ID, level, turn);
        let kept = kept.and_then(chain::read_chain_talk).ok_or_else(|| {
            EllaError::Conflict("This game can't go on. Start Word chain again.".into())
        })?;
        let said_before: Vec<&str> = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.as_str())
            .collect();
        // Flagged as a word of the game: "My word is hat" is no swear.
        let flagged = chain::flagged(clean);
        let (after, reply) = if let Some(distress) = safety::screen(clean, &said_before) {
            trace_note_concern();
            let line = safety::screened_line(distress, &said_before, learner.age);
            (chain::stopped(&kept, &line), line)
        } else if flagged {
            trace.stage("llm:skipped", "learner turn flagged by the content filter");
            trace.note("flagged");
            // A rude word heard in a spoken word may be the mic mishearing an
            // ordinary one: asked to say it again first, with the game where
            // it was, as Ella Mobile does (`safety.spokenScreen`). Heard
            // again, or typed, it is declined.
            if said == Said::Spoken && said_before.last() != Some(&safety::REPEAT_LINE) {
                trace.note("misheard");
                (kept, safety::REPEAT_LINE.to_owned())
            } else {
                // Once a game is over there is no word to ask for: the button is next.
                let ask = if kept.phase == chain::Phase::End { chain::OVER } else { chain::ANOTHER };
                (kept, safety::redirect_reply(Some(ask)))
            }
        } else {
            chain::answered(&kept, clean)
        };
        let kept = chain::keep(&after);
        let mut result = self.finish_mode_turn(session, turn, clean, flagged, false, None, reply, trace, None, "chain_rules", &|learner, ella, spoken_ms| {
            self.database.persist_chain_turn(&session.id, Some(learner), ella, spoken_ms, &kept)
        })?;
        result.chain = Some(chain::chain_view(&after));
        Ok(result)
    }

    /// The rest of a Guess it turn, as for a word talk's: the talk never
    /// closes on a turn, only on Done. The turn carries where the game stands.
    #[allow(clippy::too_many_arguments)]
    fn finish_guess_turn(
        &self,
        session: &Session,
        turn: u32,
        level: &str,
        clean: &str,
        flagged: bool,
        after: GuessTalk,
        reply: String,
        trace: &mut LatencyTrace,
        timed: Option<(f64, f64)>,
    ) -> EllaResult<TurnResult> {
        let kept = guess::keep(&after);
        let mut result = self.finish_mode_turn(session, turn, clean, flagged, false, None, reply, trace, timed, "guess_scripted", &|learner, ella, spoken_ms| {
            self.database.persist_guess_turn(&session.id, Some(learner), ella, spoken_ms, &kept)
        })?;
        result.guess = Some(guess::guess_view(&after, level));
        Ok(result)
    }

    /// The rest of a turn in one of Ella's own talks, once her line is
    /// settled: `keep` saves the turn and where the talk is after it
    /// together, she says it, and when it is `done` the talk closes. A word
    /// talk's turn carries its `word` card after the turn. `flagged` is the
    /// content filter's decision on `clean`, which the saved copy follows.
    #[allow(clippy::too_many_arguments)]
    fn finish_mode_turn(
        &self,
        session: &Session,
        turn: u32,
        clean: &str,
        flagged: bool,
        done: bool,
        word: Option<WordShown>,
        reply: String,
        trace: &mut LatencyTrace,
        timed: Option<(f64, f64)>,
        scripted_note: &'static str,
        keep: &KeepTurn<'_>,
    ) -> EllaResult<TurnResult> {
        let (ttft_ms, completion_ms) = timed.unwrap_or((0.0, 0.0));
        if timed.is_none() {
            trace.note(scripted_note);
        }
        trace.record_llm(ttft_ms, completion_ms);
        trace.stage(
            "llm:done",
            &format!("ttft={ttft_ms:.1} ms completion={completion_ms:.1} ms | own talk reply=\"{reply}\""),
        );
        trace.record_words(clean, &reply);
        let created_at = now();
        let learner_message = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Learner,
            content: safety::censor(clean, flagged),
            turn,
            created_at: created_at.clone(),
        };
        let ella_message = Message {
            id: Uuid::new_v4().to_string(),
            speaker: Speaker::Ella,
            content: reply.clone(),
            turn,
            created_at,
        };
        keep(&learner_message, &ella_message, trace.spoken_ms())?;
        let speech = self.turn_speech(&session.id, turn, Some(&reply));
        let sink = speech.clone().map(|speech| speech as Arc<dyn SpeechSink>);
        let (audio, speech_words, speech_phonemes, streamed_segments) = self.speak_on_clock(&reply, sink, trace);
        trace.record_tts_sentences(streamed_segments);
        if streamed_segments > 0 {
            if let Some(sent) = speech.as_ref().and_then(|speech| speech.first_sent()) {
                trace.record_speech(sent);
            }
        }
        trace.record_talk_over(done);
        let session_summary = if done {
            Some(self.complete_session(&session.id)?)
        } else {
            None
        };
        Ok(TurnResult {
            learner_message,
            ella_message,
            correction: gentle_correction(clean),
            suggested_complete: done,
            session_summary,
            audio,
            timings: None,
            ledger: None,
            signal: None,
            speech_words,
            speech_phonemes,
            streamed_segments,
            word,
            guess: None,
            chain: None,
        })
    }

    /// Say the rest of a reply the learner has heard the start of, on from
    /// the first sentence the window has not had, and put together the
    /// recording of all of it for the replay button. The window is told how
    /// many sentences it has had in all.
    ///
    /// What is left goes through `speech` like any other sentence, numbered
    /// on from the last one sent. Where Piper can no longer stream it (the
    /// resident one was set aside, or broke off partway), the recording made
    /// instead is sent as one more sentence rather than thrown away, so the
    /// start is never said twice. If no Piper can say it at all, the window
    /// has what was heard and shows the rest as text.
    fn speak_on(
        &self,
        reply: &str,
        speech: Option<&TurnSpeech>,
        sink: Option<Arc<dyn SpeechSink>>,
        trace: &mut LatencyTrace,
    ) -> (Option<AudioPayload>, Vec<WordSpan>, Vec<PhonemeSpan>, u32) {
        let (Some(speech), Some(sink)) = (speech, sink) else {
            return self.speak_on_clock(reply, None, trace);
        };
        let heard = |speech: &TurnSpeech| {
            speech.said().iter().map(|segment| segment.text.clone()).collect::<Vec<_>>().join(" ")
        };
        let Some(mut rest) = words_after(reply, &heard(speech)) else {
            // Cannot happen: the reply was saved starting with what was heard.
            eprintln!("[LATENCY]     tts> the saved reply does not start with what was heard; saying it whole");
            return self.speak_on_clock(reply, None, trace);
        };
        if rest.is_empty() {
            trace.record_tts_path("overlapped");
        }
        // Twice at most: a stream that breaks off partway leaves a shorter
        // rest, which the second pass says as one recording.
        for _ in 0..2 {
            if rest.is_empty() {
                break;
            }
            let sent_before = speech.count();
            let (audio, words, phonemes, _) = self.speak_on_clock(&rest, Some(Arc::clone(&sink)), trace);
            if speech.count() > sent_before {
                // Some or all of it streamed; anything still unsaid is
                // what follows the last sentence sent.
                rest = words_after(reply, &heard(speech)).unwrap_or_default();
                continue;
            }
            // Nothing streamed: a recording of all of `rest`, if Piper made
            // one, is the next sentence.
            if let Some(audio) = audio {
                eprintln!("[LATENCY]     tts> the rest could not stream; sending its recording as the next sentence");
                sink.segment(SpeechSegment {
                    index: sent_before,
                    text: rest,
                    audio,
                    ready_ms: 0.0,
                    words,
                    phonemes,
                });
            } else {
                eprintln!("[LATENCY]     tts> no Piper could say the rest; it is shown, not heard");
            }
            break;
        }
        let said = speech.said();
        let parts: Vec<(&AudioPayload, &[WordSpan], &[PhonemeSpan])> = said
            .iter()
            .map(|segment| (&segment.audio, segment.words.as_slice(), segment.phonemes.as_slice()))
            .collect();
        let count = speech.count();
        match joined_recording(&parts) {
            Some((audio, words, phonemes)) => (Some(audio), words, phonemes, count),
            None => (None, Vec::new(), Vec::new(), count),
        }
    }

    /// Say the reply with the learner waiting: through `speech` sentence by
    /// sentence where Piper stays resident, as one recording where it does not
    /// or there is no `speech` to send it to.
    ///
    /// The path for replies with no audio synthesized ahead: demo mode, a
    /// missing Piper, a reply regenerated or rewritten after it was read, or
    /// one whose Piper broke off partway.
    fn speak_on_clock(
        &self,
        reply: &str,
        speech: Option<Arc<dyn SpeechSink>>,
        trace: &mut LatencyTrace,
    ) -> (Option<AudioPayload>, Vec<WordSpan>, Vec<PhonemeSpan>, u32) {
        trace.stage("tts:start", "sending reply text to speech synthesis");
        match self.engine.speak(reply, speech) {
            Ok(synthesized) => {
                trace.record_tts(synthesized.first_audio_ms, synthesized.completion_ms);
                trace.record_tts_path("on_clock");
                trace.stage(
                    "tts:done",
                    &format!(
                        "first_audio={} completion={} | audio={}",
                        synthesized
                            .first_audio_ms
                            .map(|ms| format!("{ms:.1} ms"))
                            .unwrap_or_else(|| "-".into()),
                        synthesized
                            .completion_ms
                            .map(|ms| format!("{ms:.1} ms"))
                            .unwrap_or_else(|| "-".into()),
                        synthesized
                            .audio
                            .as_ref()
                            .map(|audio| format!("{} base64 chars ({})", audio.base64.len(), audio.mime_type))
                            .unwrap_or_else(|| "none".into())
                    ),
                );
                (
                    synthesized.audio,
                    synthesized.words,
                    synthesized.phonemes,
                    synthesized.segments,
                )
            }
            Err(error) => {
                trace.stage("tts:failed", &error.to_string());
                eprintln!(
                    "{}",
                    serde_json::json!({
                        "event": "tts_degraded",
                        "error": error.to_string(),
                    })
                );
                trace.record_tts(None, None);
                trace.record_tts_path("failed");
                (None, Vec::new(), Vec::new(), 0)
            }
        }
    }

    /// Sends a batch of the window's Google Analytics events through the
    /// proxy (`src/lib/analytics.ts`). `Ok(true)` when they went, `Ok(false)`
    /// when the proxy refused them as written; an error when they cannot go
    /// now, for the window to keep them and try again.
    pub fn send_analytics(&self, batch: &serde_json::Value) -> Result<bool, String> {
        self.engine.send_analytics(batch)
    }

    /// Sends finished talks for reviewers to read, oldest first, a few at a
    /// time: those never sent, and those whose recap changed since. Stops at
    /// the first that cannot go now, to try again on the next round. Says how
    /// many went.
    pub fn send_talks_for_review(&self) -> EllaResult<usize> {
        let mut sent = 0;
        for session_id in self.database.talks_to_review(TALKS_SENT_AT_ONCE)? {
            let (talk, assessment) = self.talk_for_review(&session_id)?;
            match self.engine.send_talk_for_review(&talk) {
                Ok(TalkSent::Kept) => {
                    self.database.talk_reviewed(&session_id, assessment.as_deref(), &now())?;
                    sent += 1;
                }
                // One it will never keep as it is is set aside, so it does not
                // hold up every talk after it; it goes again if its recap changes.
                Ok(TalkSent::Refused) => {
                    eprintln!("[review] the proxy refused talk {session_id}; it is set aside");
                    self.database.talk_reviewed(&session_id, assessment.as_deref(), &now())?;
                }
                // Enough of this laptop's talks for today, or none can go now.
                Ok(TalkSent::Enough) | Err(_) => break,
            }
        }
        Ok(sent)
    }

    /// A finished talk as reviewers read it (`POST /v1/talks`), and the
    /// assessment it was sent with.
    fn talk_for_review(&self, session_id: &str) -> EllaResult<(serde_json::Value, Option<String>)> {
        /// The most lines the proxy takes in one talk (`MAX_LINES` in talks.ts).
        const REVIEW_MAX_LINES: usize = 120;
        let session = self.database.session(session_id)?;
        let curriculum = self.database.session_curriculum(session_id)?;
        let kind = match curriculum.kind.as_deref() {
            Some(PLACEMENT_KIND) => "placement",
            Some(LESSON_KIND) => "lesson",
            Some(NEWS_KIND) => "news",
            Some(GUESS_KIND) => "guess",
            Some(CHAIN_KIND) => "chain",
            _ if self.database.session_chore(session_id)?.is_some() => "chore",
            _ if curriculum.word_talk.is_some() => "word",
            _ => "talk",
        };
        let skill = curriculum.target_skill.as_deref();
        let step = skill.and_then(curriculum::skill_at).map(|(_, step, _)| step.number);
        let learner = self.database.learner()?.map(|(learner, _)| learner);
        let skills_grown = curriculum
            .assessment
            .as_deref()
            .and_then(|kept| read_assessment(kept).ok())
            .filter(|assessment| assessment.scored)
            .map(|assessment| assessment.skills);
        // A Guess it talk closes only on Done and can hold game after game:
        // past the proxy's limit it would be refused, so it sends its latest
        // lines, the last games whole. A Word chain talk is sent for the help
        // Ella gave in it (`talks_to_review`): past the limit it sends the
        // lines that end at her last help line, the learner's words just
        // before it among them.
        let count = session.messages.len();
        let (skip, take) = match kind {
            "guess" => (count.saturating_sub(REVIEW_MAX_LINES), count),
            "chain" if count > REVIEW_MAX_LINES => {
                let help = session
                    .messages
                    .iter()
                    .rposition(|message| {
                        message.speaker == Speaker::Ella && safety::in_support(&[message.content.as_str()])
                    })
                    .map_or(count, |at| at + 1);
                let from = help.saturating_sub(REVIEW_MAX_LINES);
                (from, REVIEW_MAX_LINES)
            }
            _ => (0, count),
        };
        let lines: Vec<serde_json::Value> = session
            .messages
            .iter()
            .skip(skip)
            .take(take)
            .map(|message| {
                serde_json::json!({
                    "speaker": if message.speaker == Speaker::Learner { "learner" } else { "ella" },
                    "content": message.content,
                    "turn": message.turn,
                })
            })
            .collect();
        let talk = serde_json::json!({
            "session_id": session.id,
            "kind": kind,
            "topic_id": session.topic_id,
            "topic_label": session.topic_label,
            "level": curriculum.level_code,
            "step": step,
            "skill": skill,
            "learner_name": learner.as_ref().map(|learner| learner.name.clone()),
            "learner_age": learner.as_ref().and_then(|learner| learner.age),
            "app_version": env!("CARGO_PKG_VERSION"),
            "started_at": session.started_at,
            "ended_at": session.completed_at,
            "lines": lines,
            "skills_grown": skills_grown,
        });
        Ok((talk, curriculum.assessment))
    }

    pub fn complete_session(&self, session_id: &str) -> EllaResult<SessionSummary> {
        let session = self.database.session(session_id)?;
        self.database.complete_session(session_id, &now())?;
        // A streak goal the talk reached is paid now, before it is scored.
        self.goals_after(session_id);
        // The recap's assessment, asked for next, can have the model now.
        self.engine.talk_over();
        // A placement chat ended early — Skip — has a check nobody will read.
        self.placement_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(session_id);
        let word = self.word_talk_of(session_id)?;
        let news_talk = self.news_talk_of(session_id)?;
        let guess_talk = self.guess_talk_of(session_id)?;
        let chain_talk = self.chain_talk_of(session_id)?;
        // Guess it's buttons and the thing written are no answers of theirs:
        // the recap counts what its notes count (`guess_spoken`).
        let spoken = match guess_talk {
            Some(_) => Some(guess_spoken(&session, &self.database.button_turns(session_id)?)),
            None => None,
        };
        let answers = answers_in(spoken.as_ref().unwrap_or(&session));
        let turns = answers.len() as u32;
        let headline = if turns >= 3 {
            "You kept that conversation going".into()
        } else {
            "Every answer counts".into()
        };
        // A talk the learner never answered in is not one they finished, so
        // it does not add to the count, and quoting the unchanged number back
        // at them would read as though it had.
        let encouragement = if turns == 0 {
            "Say a few words next time and it counts. Come back and talk to Ella again.".into()
        } else if word.is_some() {
            // Not one of their conversations: it counts for the streak alone.
            "Word builder counts for your streak. Come back tomorrow for a new word.".into()
        } else if news_talk.is_some() {
            // Nor is a News talk.
            "News talk counts for your streak. Come back tomorrow for more news.".into()
        } else if guess_talk.is_some() {
            // Nor is a game of Guess it.
            "Guess it counts for your streak. Come back and play again.".into()
        } else if chain_talk.is_some() {
            // Nor is Word chain.
            "Word chain counts for your streak. Come back and play again.".into()
        } else {
            // The same figure the profile shows: the learner's finished talks
            // over their whole history, this one included.
            let conversations = self.database.progress()?.talks_finished;
            format!(
                "That is {conversations} conversation{} finished. Come back and talk to Ella again.",
                if conversations == 1 { "" } else { "s" }
            )
        };
        // Word chain's single words are judged as they come: it has no notes.
        let short = chain_talk.is_none() && notes::too_short(&answers);
        let chore = self.chore_recap(&session)?;
        // Ready now, so the recap shows it from the first moment; a placement
        // chat has no notes to show.
        let placement = self.database.session_curriculum(session_id)?.kind.as_deref() == Some(PLACEMENT_KIND);
        // Nor has a talk that turned to support, whose recap does not count
        // the words it was told in either (`assess_talk`).
        let support = turned_to_support(&session);
        let went_well = if short || placement || support || chain_talk.is_some() {
            Vec::new()
        } else if let Some(talk) = &word {
            words::went_well(talk, &answers)
        } else {
            notes::went_well(&answers, chore.as_ref())
        };
        let unscored = word.is_some() || news_talk.is_some() || guess_talk.is_some() || chain_talk.is_some();
        Ok(SessionSummary {
            unscored,
            session_id: session.id,
            topic_label: session.topic_label,
            turns,
            headline,
            encouragement,
            short,
            chore,
            went_well,
            words_recap: match &word {
                Some(talk) => self.words_recap(session_id, talk).unwrap_or_else(|error| {
                    eprintln!("[word] could not count today's words: {error}");
                    None
                }),
                None => None,
            },
            // Today's word, not the last one revised after it.
            word: word.map(|talk| talk.shown_today()),
            guess: guess_talk.as_ref().and_then(guess::recap_of),
            chain: chain_talk.as_ref().and_then(chain::recap_of),
            // As on Ella Mobile, a placement chat has no words card.
            new_words: if placement || support {
                None
            } else {
                self.talk_words(session_id).unwrap_or_else(|error| {
                    eprintln!("[words] could not count this talk's words: {error}");
                    None
                })
            },
        })
    }

    /// The learner's words for Profile's card (`vocab::words_view`). Their
    /// own first name never counts as one of them, as on Ella Mobile.
    fn learner_words(&self, learner: &Learner) -> EllaResult<vocab::LearnerWords> {
        let talks = self.database.talks_done()?;
        Ok(vocab::words_view(&self.database.spoken_turns()?, talks, first_name(&learner.name)))
    }

    /// What talk `session_id` did to the learner's words (`vocab::talk_words`).
    fn talk_words(&self, session_id: &str) -> EllaResult<Option<vocab::TalkWords>> {
        let Some(learner) = self.database.signed_in_learner()? else {
            return Ok(None);
        };
        let talks = self.database.talks_done()?;
        let turns = self.database.spoken_turns()?;
        Ok(vocab::talk_words(&turns, session_id, talks, first_name(&learner.name)))
    }

    /// How a ledger chore's talk ended, read off its ledger. Asked for once the
    /// talk is closed, so `times_met` counts it too.
    fn chore_recap(&self, session: &Session) -> EllaResult<Option<ChoreRecap>> {
        let Some((chore_id, character_id)) = self.database.session_chore(&session.id)? else {
            return Ok(None);
        };
        let Some(WinCondition::Ledger(spec)) = find_chore(&chore_id).map(|chore| chore.win) else {
            return Ok(None);
        };
        let Some((figure, agreed)) = self.database.ledger_state(&session.id)? else {
            return Ok(None);
        };
        let times_met = self
            .database
            .finished_ledgers(&chore_id)?
            .into_iter()
            .filter(|(current, agreed)| *agreed && spec.reached_target(*current))
            .count() as u32;
        let last_line = session
            .messages
            .iter()
            .rev()
            .find(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.clone());
        Ok(Some(ChoreRecap {
            chore_id,
            character_id,
            unit: spec.unit.clone(),
            direction: spec.direction,
            target: spec.target,
            figure,
            agreed,
            met: agreed && spec.reached_target(figure),
            times_met,
            last_line,
        }))
    }

    /// What went well in a finished talk, read off the learner's words: the
    /// first half of Ella's notes, ready as the talk closes. `None` for a talk
    /// too short to say anything about.
    fn went_well_in(&self, session: &Session) -> EllaResult<Option<Vec<String>>> {
        let answers = answers_in(session);
        if notes::too_short(&answers) {
            return Ok(None);
        }
        let chore = self.chore_recap(session)?;
        Ok(Some(notes::went_well(&answers, chore.as_ref())))
    }

    /// The other half: the fixes, if the model finds mistakes in the
    /// learner's answers, best first, and whether a model looked at all. A
    /// correction that could not be read leaves the notes without any rather
    /// than failing the assessment, so the talk still counts; nothing then
    /// claims there was nothing to fix.
    ///
    /// Up to `notes::MAX_FIXES` when the cloud's model corrected the talk,
    /// and one when the laptop's did. The laptop's 3B model misses mistakes
    /// and now and then "fixes" what was right, and a wrong fix is worse than
    /// none; its correction is also read only as far as it decides that one
    /// fix (`notes::fix_settled`), since each line of it is seconds of the
    /// recap's wait there.
    fn fixes_for(&self, session: &Session, trace: &mut AssessmentTrace) -> (Vec<Fix>, bool) {
        let answers = answers_in(session);
        let checked = notes::answers_to_check(&answers);
        trace.checked(checked.len());
        let settled = |corrected: &[String]| notes::fix_settled(&checked, corrected);
        match self.engine.correct(&checked, &settled) {
            Ok(Some(corrected)) => {
                let most = if corrected.cloud { notes::MAX_FIXES } else { 1 };
                (notes::fixes_from(&checked, &corrected.lines, most), true)
            }
            Ok(None) => (Vec::new(), false),
            Err(error) => {
                eprintln!("[recap] correcting {}: {error}", session.id);
                (Vec::new(), false)
            }
        }
    }

    /// Whether the learner's `answers`-th answer is the placement chat's last.
    ///
    /// Twelve answers end it regardless. Without a model it ends at the
    /// shortest length allowed, as on the phone. Otherwise the check started
    /// after the previous exchange decides, by `progress::placement_ends`.
    ///
    /// That check judged the answers before this one. The phone's model judges
    /// the latest answer too, in the same reply; here that would put another
    /// model call in front of every turn from the fifth, seconds on a laptop's
    /// CPU. Asked a turn early it has had all of Ella's reply and the learner's
    /// answer to finish in, so the turn rarely waits on it. The chat still ends
    /// no sooner than the fifth answer and no later than the twelfth, and the
    /// level is read off every answer. A check that failed, or never started,
    /// keeps the chat going.
    fn placement_closes(&self, session_id: &str, answers: u32) -> bool {
        let pending = self
            .placement_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(session_id);
        if answers >= progress::PLACEMENT_MAX_TURNS {
            return true;
        }
        if !self.engine.judges() {
            return answers >= progress::PLACEMENT_MIN_TURNS;
        }
        let Some(pending) = pending else {
            return false;
        };
        let readiness = match pending.verdict {
            Verdict::Running(handle) => handle.join().ok().flatten(),
            Verdict::Read(readiness) => readiness,
        };
        // Put back until this turn is saved: the next exchange's check
        // replaces it, and closing the chat clears it.
        self.placement_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                session_id.to_owned(),
                PendingCheck {
                    answers: pending.answers,
                    verdict: Verdict::Read(readiness),
                },
            );
        match readiness {
            Some(readiness) => {
                eprintln!(
                    "[placement] the check after {} answers: ready={} confidence={:?}",
                    pending.answers, readiness.ready, readiness.confidence
                );
                progress::placement_ends(answers, readiness.ready, readiness.confidence)
            }
            None => false,
        }
    }

    /// Starts the check the next answer reads: has the chat heard enough? From
    /// the fourth answer, so that the fifth can be the last, and only with a
    /// model to ask. It runs on its own thread while the reply is played.
    fn schedule_placement_check(
        &self,
        session_id: &str,
        learner_name: &str,
        age: Option<u8>,
        returning: bool,
        answers: u32,
    ) {
        if !self.engine.judges() || answers + 1 < progress::PLACEMENT_MIN_TURNS {
            return;
        }
        let Ok(session) = self.database.session(session_id) else {
            return;
        };
        let engine = Arc::clone(&self.engine);
        let name = learner_name.to_owned();
        let handle = thread::spawn(move || {
            match engine.placement_readiness(&name, age, returning, &session.messages) {
                Ok(readiness) => readiness,
                Err(error) => {
                    eprintln!("[placement] the check after {answers} answers failed: {error}");
                    None
                }
            }
        });
        self.placement_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                session_id.to_owned(),
                PendingCheck {
                    answers,
                    verdict: Verdict::Running(handle),
                },
            );
    }

    /// What a finished talk did for the learner. Worked out the first time it
    /// is asked for and kept on the talk, so every later ask answers the same
    /// and nothing is counted twice.
    ///
    /// A placement chat reads a level off the talk and puts the learner at
    /// Step 1 of it. Once a placement has put them somewhere, another one only
    /// moves them up: a short chat on a nervous day must not take back what
    /// their talks have earned.
    ///
    /// Any other talk the learner spoke in is scored on the skills of their
    /// step and the next. Each demonstration the judge is sure of raises that
    /// skill, and a finished step moves them on: to the next step, or after
    /// the last to Step 1 of the next level. Without a model nothing is
    /// scored. A model whose answer cannot be read is an error, so the window
    /// can ask again rather than have the talk count for nothing.
    pub fn assess_session(&self, session_id: &str) -> EllaResult<Assessment> {
        self.assess_session_with(session_id, &|_| {})
    }

    /// `assess_session`, handing `scored` the assessment as soon as the talk
    /// is scored and what it counted is kept, while the model still looks for
    /// its fixes: the recap shows the skills, and any step or level finished,
    /// that much sooner. What went well is in already; the fixes are not, and
    /// are not claimed to be missing. Never for a placement, nor for
    /// an assessment kept before: those come back whole.
    ///
    /// Each assessment worked out is timed into the telemetry, as each turn
    /// is: see `AssessmentTrace`.
    pub fn assess_session_with(&self, session_id: &str, scored: &dyn Fn(&Assessment)) -> EllaResult<Assessment> {
        // The island is crossed as soon as the talk's scores are kept, which
        // is what counts a lesson taken: before the model looks for its
        // fixes, so a talk begun or the app quit meanwhile costs nothing.
        let crossed = std::cell::Cell::new(false);
        let kept = |assessment: &Assessment| {
            self.cross_island_after(session_id);
            self.pet_after(session_id);
            crossed.set(true);
            scored(assessment);
        };
        let assessment = self.assess_now(session_id, &kept)?;
        // A talk scored with no fixes to look for, a placement, or one
        // assessed before, never hands its scores on early.
        if !crossed.get() {
            self.cross_island_after(session_id);
            self.pet_after(session_id);
        }
        Ok(assessment)
    }

    fn assess_now(&self, session_id: &str, scored: &dyn Fn(&Assessment)) -> EllaResult<Assessment> {
        let learner = self
            .database
            .signed_in_learner()?
            .ok_or_else(|| EllaError::Conflict("Tell Ella your name first.".into()))?;
        let session = self.database.session(session_id)?;
        let meta = self.database.session_curriculum(session_id)?;
        if let Some(kept) = &meta.assessment {
            return read_assessment(kept);
        }
        if session.status != "complete" {
            return Err(EllaError::Conflict("This talk is still going.".into()));
        }
        let answers = answers_in(&session).len() as u32;
        let placement = meta.kind.as_deref() == Some(PLACEMENT_KIND);
        let word = meta.kind.as_deref() == Some(WORD_KIND);
        let news_talk = meta.kind.as_deref() == Some(NEWS_KIND);
        let guess_talk = meta.kind.as_deref() == Some(GUESS_KIND);
        let chain_talk = meta.kind.as_deref() == Some(CHAIN_KIND);
        let mut trace = AssessmentTrace::begin(
            session_id,
            match (placement, word, news_talk, guess_talk) {
                (true, _, _, _) => PLACEMENT_KIND,
                (_, true, _, _) => WORD_KIND,
                (_, _, true, _) => NEWS_KIND,
                (_, _, _, true) => GUESS_KIND,
                _ if chain_talk => CHAIN_KIND,
                _ => "talk",
            },
            answers,
            since(session.completed_at.as_deref()),
        );
        let kept = if placement {
            self.assess_placement(&learner, &session)
        } else if word {
            let talk = meta.word_talk.as_deref().and_then(words::read_word_talk);
            self.assess_word(&session, talk, WORD_KIND, scored, &mut trace)
        } else if news_talk {
            // Not scored, as on the phone: what went well, read off their words.
            self.assess_word(&session, None, NEWS_KIND, scored, &mut trace)
        } else if guess_talk {
            // Nor is Guess it; its buttons and the thing written are no
            // English of theirs, so the notes go by their spoken turns alone.
            let buttons = self.database.button_turns(session_id)?;
            self.assess_word(&guess_spoken(&session, &buttons), None, GUESS_KIND, scored, &mut trace)
        } else if chain_talk {
            // Nor is Word chain, and its single words, judged as they came,
            // have no notes: the recap's card is its best game.
            let unheard = Session { messages: Vec::new(), ..session.clone() };
            self.assess_word(&unheard, None, CHAIN_KIND, scored, &mut trace)
        } else {
            let lesson = meta.kind.as_deref() == Some(LESSON_KIND);
            self.assess_talk(&session, meta.target_skill, lesson, answers > 0, scored, &mut trace)
        };
        let assessment = kept.and_then(|kept| read_assessment(&kept));
        match &assessment {
            Ok(_) => trace.finish("ok", None),
            Err(error) => trace.finish("error", Some(&error.to_string())),
        };
        assessment
    }

    fn assess_placement(&self, learner: &Learner, session: &Session) -> EllaResult<String> {
        // A placed learner's placement chat, while the check is owed, is the
        // check: see `assess_recheck`.
        if self.database.placed()? {
            if let Some(before) = self.recheck_due()? {
                return self.assess_recheck(learner, session, before);
            }
        }
        let answers: Vec<&str> = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Learner)
            .map(|message| message.content.as_str())
            .collect();
        // A chat ended before it could close itself — Skip, or End talk on one
        // left open and picked up again from Home — places nobody unless it
        // heard as many answers as the shortest placement does. The level is
        // read before the transaction opens: the model takes a while, and the
        // database is not held while it does.
        let reading = if answers.len() as u32 >= progress::PLACEMENT_MIN_TURNS {
            let read = self.read_level(learner, session, &session.messages)?;
            // Without a model the chat still ends somewhere: where everyone
            // starts, as on the phone.
            let read = read.unwrap_or_else(|| PlacementReading {
                level: curriculum::start().level,
                closing: None,
            });
            // Very short answers are held down whatever was read off them.
            Some(PlacementReading {
                level: progress::at_most(&read.level, progress::level_ceiling(&answers)),
                ..read
            })
        } else {
            None
        };
        let closing = placement_closing(learner, reading.as_ref());
        let session_id = session.id.clone();
        self.database.commit_assessment(&session.id, move |store| {
            let stored = store.position()?.and_then(known_position);
            let moved = match (&reading, &stored) {
                (None, _) => None,
                (Some(reading), None) => Some(Position::new(&reading.level, 1)),
                (Some(reading), Some(current)) => (curriculum::level_index(&reading.level)
                    > curriculum::level_index(&current.level))
                .then(|| Position::new(&reading.level, 1)),
            };
            let placed = store.placed()? || reading.is_some();
            let position = moved.clone().or(stored).unwrap_or_else(curriculum::start);
            let assessment = placement_assessment(store, session_id, &position, placed, closing, reading.is_some(), None)?;
            Ok(AssessmentWrite {
                skills: Vec::new(),
                position: moved,
                placed: reading.is_some(),
                assessment: to_json(&assessment)?,
                counted: false,
            })
        })
    }

    /// The level check (`placement_recheck`), as Ella Mobile ends one: read
    /// only off what the learner said aloud, and only once they have said as
    /// much as the shortest placement hears, in a chat that did not turn to
    /// support. Then it can move them up or down: the same level keeps their
    /// step, and another resumes the work already earned there
    /// (`placement_recheck::rechecked_position`). Talks, streaks, badges and
    /// skills are all kept.
    ///
    /// A check that could not be read places nobody and leaves it owed, so
    /// the window asks for a full talk again.
    fn assess_recheck(&self, learner: &Learner, session: &Session, before: String) -> EllaResult<String> {
        let spoken_ids = self.database.spoken_answer_ids(&session.id)?;
        // Typed or pasted answers, some written by AI, are not their English.
        let heard: Vec<Message> = session
            .messages
            .iter()
            .filter(|message| message.speaker != Speaker::Learner || spoken_ids.contains(&message.id))
            .cloned()
            .collect();
        let answers: Vec<&str> = heard
            .iter()
            .filter(|message| message.speaker == Speaker::Learner)
            .map(|message| message.content.as_str())
            .collect();
        let said: Vec<&str> = session
            .messages
            .iter()
            .filter(|message| message.speaker == Speaker::Ella)
            .map(|message| message.content.as_str())
            .collect();
        let reading = if answers.len() as u32 >= progress::PLACEMENT_MIN_TURNS && !safety::in_support(&said) {
            self.read_level(learner, session, &heard)?.map(|read| PlacementReading {
                level: progress::at_most(&read.level, progress::level_ceiling(&answers)),
                ..read
            })
        } else {
            None
        };
        let closing = placement_closing(learner, reading.as_ref());
        let session_id = session.id.clone();
        self.database.commit_assessment(&session.id, move |store| {
            let current = store.position()?.and_then(known_position).unwrap_or_else(curriculum::start);
            // Another check may have answered the cut-off while this one was read.
            let reading = if store.placement_recheck_due(&before)? { reading } else { None };
            let Some(reading) = reading else {
                let assessment = placement_assessment(store, session_id, &current, true, closing, false, None)?;
                return Ok(AssessmentWrite {
                    skills: Vec::new(),
                    position: None,
                    placed: false,
                    assessment: to_json(&assessment)?,
                    counted: false,
                });
            };
            let level_keys: Vec<String> = curriculum::level(&reading.level)
                .map(|level| {
                    level
                        .steps
                        .iter()
                        .flat_map(|step| keys_of(&progress::step_skills(&Position::new(&reading.level, step.number))))
                        .collect()
                })
                .unwrap_or_default();
            let known = progress::by_key(&store.skill_progress(&level_keys)?);
            let highest = store.highest_step_at(&reading.level)?;
            let position = placement_recheck::rechecked_position(&current, &reading.level, highest, &known);
            let recheck = PlacementRecheck {
                before,
                previous: current,
                position: position.clone(),
            };
            let assessment =
                placement_assessment(store, session_id, &position, true, closing, true, Some(recheck))?;
            Ok(AssessmentWrite {
                skills: Vec::new(),
                position: Some(position),
                placed: true,
                assessment: to_json(&assessment)?,
                counted: false,
            })
        })
    }

    /// The level a finished placement chat shows, read off `messages`; `None`
    /// without a model. An answer that cannot be read is said as it is, so
    /// it says what to do.
    fn read_level(
        &self,
        learner: &Learner,
        session: &Session,
        messages: &[Message],
    ) -> EllaResult<Option<PlacementReading>> {
        self.engine.place(&learner.name, messages).map_err(|error| {
            eprintln!("[curriculum] placement {}: {error}", session.id);
            EllaError::Conflict("Ella could not work out your level just now. Try again in a moment.".into())
        })
    }

    /// A Word of the day talk's assessment. It is never scored, so it moves
    /// nobody on and is not counted towards Ella's lessons: as on the phone,
    /// it counts for the streak alone. Its notes are a talk's, in two parts:
    /// what went well, kept at once and handed to `scored`, then a fix, which
    /// only the cloud's model looks for (`TutorEngine::correct_online`), so
    /// the laptop's is left as ready for the next talk as it was. Never a fix
    /// that only puts the word where the app heard another
    /// (`words::misheard_in`). None of it for a talk that turned to support,
    /// as in `assess_talk`.
    fn assess_word(
        &self,
        session: &Session,
        talk: Option<WordTalk>,
        kind: &'static str,
        scored: &dyn Fn(&Assessment),
        trace: &mut AssessmentTrace,
    ) -> EllaResult<String> {
        let answers = answers_in(session);
        let notes = (!turned_to_support(session) && !notes::too_short(&answers)).then(|| TalkNotes {
            went_well: match &talk {
                Some(talk) => words::went_well(talk, &answers),
                None => notes::went_well(&answers, None),
            },
            fix: None,
            more_fixes: Vec::new(),
            checked: false,
        });
        let has_notes = notes.is_some();
        let session_id = session.id.clone();
        let committed = Cell::new(false);
        let committed_here = &committed;
        let kept = self.database.commit_assessment(&session.id, move |store| {
            committed_here.set(true);
            let placed = store.placed()?;
            let position = store.position()?.and_then(known_position).unwrap_or_else(curriculum::start);
            let known = progress::by_key(&store.skill_progress(&keys_of(&progress::step_skills(&position)))?);
            let assessment = Assessment {
                session_id,
                kind: kind.into(),
                standing: standing_at(&position, placed, &known),
                closing: None,
                advanced: None,
                skills: Vec::new(),
                aim: None,
                scored: false,
                notes,
                recheck: None,
            };
            Ok(AssessmentWrite {
                skills: Vec::new(),
                position: None,
                placed: false,
                assessment: to_json(&assessment)?,
                counted: false,
            })
        })?;
        trace.scored();
        if !committed.get() || !has_notes {
            return Ok(kept);
        }
        let assessment = read_assessment(&kept)?;
        scored(&assessment);

        let checked = notes::answers_to_check(&answers);
        trace.checked(checked.len());
        let Some(corrected) = self.engine.correct_online(&checked) else {
            return Ok(kept);
        };
        let mut fixes = notes::fixes_from(&checked, &corrected.lines, notes::MAX_FIXES)
            .into_iter()
            .filter(|fix| !talk.as_ref().is_some_and(|talk| words::misheard_in(fix, talk)));
        let (fix, more_fixes) = (fixes.next(), fixes.collect());
        let notes = assessment
            .notes
            .clone()
            .map(|notes| TalkNotes { fix, more_fixes, checked: true, ..notes });
        let finished = to_json(&Assessment { notes, ..assessment })?;
        match self.database.finish_assessment(&session.id, &kept, &finished) {
            Ok(true) => Ok(finished),
            Ok(false) => Ok(self.database.session_curriculum(&session.id)?.assessment.unwrap_or(kept)),
            Err(error) => {
                eprintln!("[recap] keeping the fix for {}: {error}", session.id);
                Ok(kept)
            }
        }
    }

    /// A talk's assessment, kept in two parts. The scores, what went well and
    /// everything they change are committed together, and handed to `scored`;
    /// then the fixes are looked for and filled in. The model reads the talk
    /// for both under one hold, so nothing less urgent gets it in between.
    ///
    /// A talk that counted is one Ella's lessons are counted by, and any talk
    /// but a lesson keeps the skill of the lesson it leaves ready, so the
    /// lesson teaches what Home names (`crate::lesson`). A lesson whose skill
    /// did not show does not count that as a miss: it was taught, not gone
    /// past.
    ///
    /// A talk that turned to support is no time to judge their English, as on
    /// Ella Mobile: no scores, no notes and no fixes, and no model is asked
    /// for them. The day still counts for the streak.
    fn assess_talk(
        &self,
        session: &Session,
        target: Option<String>,
        lesson: bool,
        spoke: bool,
        scored: &dyn Fn(&Assessment),
        trace: &mut AssessmentTrace,
    ) -> EllaResult<String> {
        let _held = self.engine.hold_for_assessment();
        let (position, _) = self.placement()?;
        let in_play = progress::skills_in_play(&position);
        let support = turned_to_support(session);
        let scores = if spoke && !support && !in_play.is_empty() {
            self.engine.score(&scorable(&in_play), &session.messages).map_err(|error| {
                eprintln!("[curriculum] scoring {}: {error}", session.id);
                EllaError::Conflict(
                    "Ella could not look back over this talk just now. Try again in a moment.".into(),
                )
            })?
        } else {
            None
        };
        // After the scores: when the model cannot be reached at all, their
        // error is the one the window offers to retry, before any time is
        // spent on notes. What went well needs no model, so it is kept with
        // them; the fix is filled in below, once the model has looked.
        let went_well = if support { None } else { self.went_well_in(session)? };
        let notes = went_well.map(|went_well| TalkNotes {
            went_well,
            fix: None,
            more_fixes: Vec::new(),
            checked: false,
        });
        let has_notes = notes.is_some();
        // A successful talk: scored, and long enough for notes.
        let counted = scores.is_some() && has_notes;
        let aim = target.as_deref().and_then(aim_of);
        let today = today();
        let keep_day = today.clone();
        let island_map = self.island_map;
        let topic_id = session.topic_id.clone();
        let session_id = session.id.clone();
        let committed = Cell::new(false);
        let committed_here = &committed;
        let keep = move |store: &CurriculumReader<'_>| -> EllaResult<Option<String>> {
            if lesson {
                return Ok(None);
            }
            // Where this talk left the learner, which may be a step on.
            let position = store.position()?.and_then(known_position).unwrap_or_else(curriculum::start);
            let known = progress::by_key(&store.skill_progress(&keys_of(&progress::skills_in_play(&position)))?);
            let cadence = store.lesson_cadence(island_map)?;
            let plan = lesson::plan(&position, &known, &cadence, &store.recent_targets()?, &keep_day);
            Ok(lesson::skill_to_keep(plan.as_ref(), &cadence))
        };
        let kept = self.database.commit_assessment_then(&session.id, move |store| {
            committed_here.set(true);
            // Where the learner stands as the transaction sees it: another
            // talk may have moved them since this one's skills were picked.
            let stored = store.position()?.and_then(known_position);
            let placed = store.placed()?;
            let position = stored.unwrap_or_else(curriculum::start);
            let mut write = AssessmentWrite {
                skills: Vec::new(),
                position: None,
                placed: false,
                assessment: String::new(),
                counted,
            };
            let mut advanced = None;
            let mut grown = Vec::new();
            let mut now_at = position.clone();
            if let Some(scores) = &scores {
                let mut keys = keys_of(&progress::skills_in_play(&position));
                keys.extend(scores.keys().cloned());
                keys.extend(target.clone());
                let before = store.skill_progress(&distinct(keys))?;
                let after = progress::apply_scores(&before, scores, target.as_deref(), &topic_id, &today, lesson);
                grown = progress::grown_skills(&before, &after, scores, target.as_deref());
                write.skills = after
                    .iter()
                    .zip(&before)
                    .filter(|(now, then)| now != then)
                    .map(|(now, _)| now.clone())
                    .collect();
                if progress::step_complete(&position, &progress::by_key(&after)) {
                    if let Some(next) = curriculum::next(&position) {
                        advanced = Some(if next.level == position.level {
                            Advance::Step
                        } else {
                            Advance::Level
                        });
                        now_at = next.clone();
                        write.position = Some(next);
                    }
                }
            }
            // Where they stand after it, with this talk's scores counted.
            let mut known = progress::by_key(&store.skill_progress(&keys_of(&progress::step_skills(&now_at)))?);
            for skill in &write.skills {
                known.insert(skill.skill.clone(), skill.clone());
            }
            let assessment = Assessment {
                session_id,
                kind: "talk".into(),
                standing: standing_at(&now_at, placed, &known),
                closing: None,
                advanced,
                skills: grown,
                aim,
                scored: scores.is_some(),
                notes,
                recheck: None,
            };
            write.assessment = to_json(&assessment)?;
            Ok(write)
        }, keep)?;
        trace.scored();
        // A talk too short for notes has no fixes to look for. One whose
        // assessment another ask kept while this one read it has that ask to
        // fill its fixes in.
        if !committed.get() || !has_notes {
            return Ok(kept);
        }
        let assessment = read_assessment(&kept)?;
        scored(&assessment);

        let (fixes, checked) = self.fixes_for(session, trace);
        if !checked {
            return Ok(kept);
        }
        let mut fixes = fixes.into_iter();
        let (fix, more_fixes) = (fixes.next(), fixes.collect());
        let notes = assessment
            .notes
            .clone()
            .map(|notes| TalkNotes { fix, more_fixes, checked, ..notes });
        let finished = to_json(&Assessment { notes, ..assessment })?;
        match self.database.finish_assessment(&session.id, &kept, &finished) {
            Ok(true) => Ok(finished),
            Ok(false) => Ok(self.database.session_curriculum(&session.id)?.assessment.unwrap_or(kept)),
            // The talk still counts, as it does when the fix cannot be read.
            Err(error) => {
                eprintln!("[recap] keeping the fix for {}: {error}", session.id);
                Ok(kept)
            }
        }
    }

    /// The level map: every level, lowest first, as it stands for the learner.
    /// Those below theirs are done, theirs is current, the one above is next,
    /// and the rest are locked. A step behind them is one they finished, so its
    /// skills have passed; any other skill shows what it has been scored, since
    /// a strong learner can pass one before they reach its step.
    ///
    /// Each skill also says what a level's page tells the learner about it:
    /// where it stands (`progress::standing`), and the titles of the talks it
    /// showed in.
    pub fn levels(&self) -> EllaResult<Vec<LevelView>> {
        if self.database.signed_in_learner()?.is_none() {
            return Err(EllaError::Conflict("Tell Ella your name first.".into()));
        }
        let (position, _) = self.placement()?;
        let current = curriculum::level_index(&position.level).unwrap_or(0);
        let behind =
            |index: usize, step: u8| index < current || (index == current && step < position.step);

        // One read for every skill still ahead: this step's, the steps after
        // it, and every level above.
        let mut ahead = Vec::new();
        for (index, level) in curriculum::levels().iter().enumerate() {
            for step in &level.steps {
                if !behind(index, step.number) {
                    ahead.extend(keys_of(&progress::step_skills(&Position::new(&level.code, step.number))));
                }
            }
        }
        let known = progress::by_key(&self.database.skill_progress(&ahead)?);
        let percent = progress::level_percent(&position, &known);
        let aimed: HashSet<String> = self.database.aimed_skills()?.into_iter().collect();
        let titles = talk_titles();
        let focus = self.ellas_skill(&position)?;

        let mut levels = Vec::new();
        for (index, level) in curriculum::levels().iter().enumerate() {
            let state = if index < current {
                LevelState::Done
            } else if index == current {
                LevelState::Current
            } else if index == current + 1 {
                LevelState::Next
            } else {
                LevelState::Locked
            };
            let mut steps = Vec::new();
            for step in &level.steps {
                let mut skills = Vec::new();
                for skill in &step.skills {
                    let key = curriculum::skill_key(&level.code, &skill.id);
                    let record = known
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| SkillProgress::fresh(&key));
                    let passed = behind(index, step.number) || progress::passed(skill, &record);
                    skills.push(LevelSkillView {
                        label: skill.label.clone(),
                        text: curriculum::can_do(&skill.text),
                        passed,
                        standing: progress::standing(passed, &record, aimed.contains(&key)),
                        towards_passing: if passed {
                            100
                        } else {
                            (progress::towards_passing(skill, &record) * 100.0).round() as u8
                        },
                        ellas_focus: !passed && focus.as_deref() == Some(key.as_str()),
                        // By the titles the learner knows the talks by.
                        topics: record
                            .topics
                            .iter()
                            .filter_map(|id| titles.get(id).cloned())
                            .collect(),
                    });
                }
                steps.push(StepView {
                    number: step.number,
                    title: step.title.clone(),
                    focus: step.focus.clone(),
                    skills,
                });
            }
            levels.push(LevelView {
                number: (index + 1) as u8,
                name: level.name.clone(),
                goal: level.goal.clone(),
                state,
                percent: match state {
                    LevelState::Done => 100,
                    LevelState::Current => percent,
                    LevelState::Next | LevelState::Locked => 0,
                },
                steps,
            });
        }
        Ok(levels)
    }
}

/// What the learner knows each talk as, by the id its skills keep: a topic's
/// label, or a talk partner's goal, since a chore is scored as a talk is.
fn talk_titles() -> HashMap<String, String> {
    topics()
        .into_iter()
        .map(|topic| (topic.id, topic.label))
        .chain(chores().into_iter().map(|chore| (chore.id, chore.title)))
        .collect()
}

/// A stored place the curriculum still has, its step kept inside its level;
/// `None` for a level it does not have.
fn known_position(position: Position) -> Option<Position> {
    let level = curriculum::level(&position.level)?;
    let last = u8::try_from(level.steps.len()).unwrap_or(u8::MAX).max(1);
    Some(Position::new(&level.code, position.step.clamp(1, last)))
}

/// Where a learner at `position` stands, as the window shows it.
fn standing_at(position: &Position, placed: bool, known: &ProgressMap) -> Standing {
    let levels = curriculum::levels();
    let index = curriculum::level_index(&position.level).unwrap_or(0);
    let level = &levels[index];
    Standing {
        level_number: (index + 1) as u8,
        level_count: levels.len() as u8,
        level_name: level.name.clone(),
        step: position.step,
        step_count: level.steps.len() as u8,
        step_title: curriculum::step(position)
            .map(|step| step.title.clone())
            .unwrap_or_default(),
        percent: progress::level_percent(position, known),
        placed,
    }
}

/// What the recap says a talk aimed at (`Assessment::aim`).
fn aim_of(target: &str) -> Option<SkillAim> {
    curriculum::skill_at(target).map(|(_, _, skill)| SkillAim {
        label: skill.label.clone(),
        text: skill.text.clone(),
    })
}

/// What Ella's lesson in `topic` is asked with, the same for its opening and
/// every reply after it (`engines::lesson_ask` reads a turn's back the same
/// way). `None` for a skill the curriculum no longer has.
fn lesson_ask(learner: &Learner, topic: &Topic, level: &str, plan: &LessonPlan) -> Option<LessonAsk> {
    Some(LessonAsk {
        learner_name: learner.name.clone(),
        age: learner.age,
        topic_id: topic.id.clone(),
        topic_label: topic.label.clone(),
        level: level.to_owned(),
        focus: focus_for(&plan.target.key)?,
        strand: plan.target.skill.strand,
        strengths: plan.strengths.clone(),
    })
}

fn keys_of(placed: &[progress::Placed]) -> Vec<String> {
    placed.iter().map(|placed| placed.key.clone()).collect()
}

/// `keys` with each one once, in the order they first came.
fn distinct(keys: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    keys.into_iter().filter(|key| seen.insert(key.clone())).collect()
}

/// Today on the laptop's own calendar, the one the learner lives by.
/// Where a standing puts the learner, by level and step; `None` for a level
/// the curriculum does not have.
fn position_of(standing: &Standing) -> Option<Position> {
    let level = curriculum::levels().get(usize::from(standing.level_number).checked_sub(1)?)?;
    Some(Position::new(&level.code, standing.step))
}

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// A roll of the dice for a chest's bonus, from 0 up to but not 1.
fn roll() -> f64 {
    // 53 of a random UUID's low 62 bits, which are all random (its version
    // and variant are fixed, above them): as many as an f64 holds exactly.
    (Uuid::new_v4().as_u128() & ((1u128 << 53) - 1)) as f64 / (1u64 << 53) as f64
}

/// What Ella ends a placement chat on: the model's own closing when it read
/// a level and gave one, else a warm line of her own.
fn placement_closing(learner: &Learner, reading: Option<&PlacementReading>) -> String {
    reading
        .and_then(|reading| reading.closing.clone())
        .unwrap_or_else(|| format!("That was lovely, {}!", first_name(&learner.name)))
}

/// A placement chat's assessment, with the learner at `position`.
fn placement_assessment(
    store: &CurriculumReader<'_>,
    session_id: String,
    position: &Position,
    placed: bool,
    closing: String,
    scored: bool,
    recheck: Option<PlacementRecheck>,
) -> EllaResult<Assessment> {
    let known = progress::by_key(&store.skill_progress(&keys_of(&progress::step_skills(position)))?);
    Ok(Assessment {
        session_id,
        kind: PLACEMENT_KIND.into(),
        standing: standing_at(position, placed, &known),
        closing: Some(closing),
        advanced: None,
        skills: Vec::new(),
        aim: None,
        scored,
        notes: None,
        recheck,
    })
}

/// Whether `session` may be the talk that crosses an island, as Ella Mobile
/// asks (`spoke && !support && recheck === null`): the learner said
/// something, Ella never turned it to support, and it is not the level check.
/// A first placement chat may; the check, which only moves a learner already
/// placed, may not. A game of Word chain, `chain` its game as kept, crosses
/// only once a game got going (`chain::recap_of`), as its goal says: "Play one
/// game of Word chain with Ella." Every turn of it keeps a line, an "umm" or
/// a word declined among them, which on its own crosses nothing.
fn may_cross_island(session: &Session, chain: Option<&ChainTalk>) -> bool {
    let spoke = session.messages.iter().any(|message| message.speaker == Speaker::Learner);
    let recheck = session.topic_id == PLACEMENT_TOPIC_ID && session.topic_label == RECHECK_LABEL;
    let played = chain.is_none_or(|talk| chain::recap_of(talk).is_some());
    spoke && !turned_to_support(session) && !recheck && played
}

/// Whether Ella turned `session` to support (`safety::in_support`), as
/// Ella Mobile's `support` on a talk says: such a talk crosses no island,
/// and its recap shows no quests.
fn turned_to_support(session: &Session) -> bool {
    safety::in_support(&ella_said(session))
}

/// Ella's lines in `session` so far, by which `safety` knows what help she
/// has given in it.
fn ella_said(session: &Session) -> Vec<&str> {
    session
        .messages
        .iter()
        .filter(|message| message.speaker == Speaker::Ella)
        .map(|message| message.content.as_str())
        .collect()
}

fn first_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

fn to_json(assessment: &Assessment) -> EllaResult<String> {
    Ok(serde_json::to_string(assessment)?)
}

/// What the learner said in a talk, answer by answer.
/// A Guess it talk as its notes read it: without the learner's Yes and No
/// buttons, and the thing they wrote once Ella gave up, which are buttons and
/// writing, not their English (Ella Mobile's `guessReviewAsk`).
fn guess_spoken(session: &Session, buttons: &std::collections::HashSet<String>) -> Session {
    let messages = session
        .messages
        .iter()
        .filter(|message| !(message.speaker == Speaker::Learner && buttons.contains(&message.id)))
        .cloned()
        .collect();
    Session { messages, ..session.clone() }
}

fn answers_in(session: &Session) -> Vec<&str> {
    ella_prompts::judges::learner_lines(&session.messages)
}

fn read_assessment(kept: &str) -> EllaResult<Assessment> {
    Ok(serde_json::from_str(kept)?)
}

/// What the name step accepts: two to forty characters once the spaces
/// around them are trimmed, as it always has.
fn clean_name(name: &str) -> EllaResult<&str> {
    let clean = name.trim();
    if clean.chars().count() < 2 {
        return Err(EllaError::Validation(
            "Please enter at least two letters.".into(),
        ));
    }
    if clean.chars().count() > 40 {
        return Err(EllaError::Validation(
            "Please use a name shorter than 40 letters.".into(),
        ));
    }
    Ok(clean)
}

/// `#RRGGBB` and nothing else: the window draws the avatar with the stored
/// value as a CSS colour, so anything looser would be handed straight to it.
fn is_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|character| character.is_ascii_hexdigit())
}

/// Transcribe one streamed chunk. Runs on a background thread during
/// recording (or inline for the tail). A chunk that yields no words is an
/// empty outcome, not an error: mid-utterance silence is normal, and the
/// engine's own Canary->Whisper fallback has already been applied.
fn transcribe_stream_chunk(
    engine: &Arc<dyn TutorEngine>,
    index: usize,
    samples: Vec<i16>,
    sample_rate: u32,
) -> StreamChunkOutcome {
    let audio_ms = samples.len() as f64 * 1_000.0 / sample_rate as f64;
    // The streaming path otherwise never gets the batch turn's silence trim: a
    // learner who waits before speaking has that whole wait sent to STT in the
    // same untrimmed buffer as the words that came after it, which is exactly
    // the shape of input CanaryStt::transcribe's own doc comment already
    // warns is unreliable. Trimming here gives every chunk - background or
    // tail - what the batch path already gave a whole recording, and a chunk
    // the VAD finds nothing in never has to wait on an engine to say so.
    let vad = trim_to_speech(&samples, sample_rate).unwrap_or(VadOutput {
        samples,
        input_ms: audio_ms,
        speech_ms: audio_ms,
        speech_detected: true,
    });
    if !vad.speech_detected {
        eprintln!(
            "[LATENCY]     stt-stream> chunk {index} is silence (~{audio_ms:.0} ms) - skipping STT"
        );
        return StreamChunkOutcome {
            text: String::new(),
            engine: "silence".into(),
            fell_back: false,
            error: Some("no speech detected by the energy VAD".into()),
            audio_ms,
            speech_ms: vad.speech_ms,
            ms: 0.0,
            queued_ms: None,
            attempts: None,
            done: Instant::now(),
            tail: false,
            at_pause: false,
        };
    }
    let started = Instant::now();
    let (text, engine_name, fell_back, error, queued_ms, attempts) = match engine.transcribe(&vad.samples, sample_rate) {
        Ok(transcription) => {
            let fell_back = transcription.fallback_from.is_some();
            (
                transcription.text,
                transcription.engine,
                fell_back,
                None,
                transcription.queued_ms,
                Some(transcription.attempts),
            )
        }
        // Canary found no words even after trying the audio another way, so
        // nothing stood in for it and this piece adds nothing to the answer.
        Err(error @ EllaError::Validation(_)) => {
            eprintln!("[LATENCY]     stt-stream> chunk {index} has no words ({error})");
            (String::new(), "no-words".into(), false, Some(error.to_string()), None, None)
        }
        Err(error) => {
            eprintln!("[LATENCY]     stt-stream> chunk {index} produced no words ({error})");
            (String::new(), "none".into(), true, Some(error.to_string()), None, None)
        }
    };
    let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
    eprintln!(
        "[LATENCY]     stt-stream> chunk {index} done in {elapsed_ms:.1}ms (~{audio_ms:.0} ms audio, {:.0} ms after trim, engine={engine_name}): \"{text}\"",
        vad.speech_ms
    );
    StreamChunkOutcome {
        text,
        engine: engine_name,
        fell_back,
        error,
        audio_ms,
        speech_ms: vad.speech_ms,
        ms: elapsed_ms,
        queued_ms,
        attempts,
        done: Instant::now(),
        tail: false,
        at_pause: false,
    }
}

/// `reply` after `heard`, word for word: what is left of it to say. `None`
/// when `reply` does not start with what was heard.
fn words_after(reply: &str, heard: &str) -> Option<String> {
    let mut words = reply.split_whitespace();
    for said in heard.split_whitespace() {
        if words.next()? != said {
            return None;
        }
    }
    Some(words.collect::<Vec<_>>().join(" "))
}

/// The reply to save when `heard` has already been said of it: `reply` as
/// it is when it starts with that, which it does unless it was written
/// again, and otherwise what was heard and then `reply`. Nothing said is
/// taken back, and nothing saved goes unsaid.
///
/// A `rewritten` reply was asked to respond to the learner's answer and ask
/// something new. What was heard has responded already, so the rewrite's
/// opening that only does so again is left out: see `new_in_rewrite`.
/// `heard` is empty unless early speech said some of the reply before it
/// was settled, and then `reply` is returned as it is.
fn after_what_was_heard(heard: &str, reply: &str, rewritten: bool, learner: &str) -> String {
    if heard.trim().is_empty() || words_after(reply, heard).is_some() {
        return reply.to_owned();
    }
    let rest = if rewritten { new_in_rewrite(heard, reply, learner) } else { reply.to_owned() };
    if rest.is_empty() {
        heard.to_owned()
    } else {
        format!("{heard} {rest}")
    }
}

/// What a rewrite adds to what was heard of the first try. Its leading
/// sentences are left out while each only says again what was heard: an
/// acknowledgement (see `acknowledges`), or a statement at least three in
/// five of whose words were heard already. It stops at the first sentence
/// that does anything else, and never goes past the first question, which
/// is what the rewrite is for. With no question, the first sentence that
/// adds something is kept, and all after it.
///
/// One sentence fewer is left out when the first one kept points back
/// ("it", "there", "they"...) and the one before it names something neither
/// heard nor in the learner's answer: the question may be about that. Words
/// of praise name nothing ("Sounds yummy!"), so they do not count.
fn new_in_rewrite(heard: &str, rewrite: &str, learner: &str) -> String {
    let all = sentences(rewrite);
    let heard_words = topic_words(heard);
    let says_again = |sentence: &str| {
        let words = topic_words(sentence);
        let heard_before = words.iter().filter(|word| heard_words.contains(*word)).count();
        acknowledges(sentence) || (words.len() >= 2 && heard_before * 5 >= words.len() * 3)
    };
    let before_question = all.iter().position(|sentence| sentence.ends_with('?')).unwrap_or(all.len());
    let mut cut = all[..before_question].iter().take_while(|sentence| says_again(sentence)).count();
    if cut > 0 && cut < all.len() && points_back(all[cut]) {
        let learner_words = topic_words(learner);
        let named = topic_words(all[cut - 1]);
        let names_something_new = named.iter().any(|word| {
            !heard_words.contains(word)
                && !learner_words.contains(word)
                && !REACTIONS.contains(&word.as_str())
                && !PRAISE.contains(&word.as_str())
        });
        if names_something_new {
            cut -= 1;
        }
    }
    all[cut..].join(" ")
}

/// Words that open a reaction to what the learner said.
const REACTIONS: &[&str] = &[
    "alright", "awesome", "cool", "fantastic", "good", "great", "lovely", "nice", "oh", "ok", "okay", "perfect",
    "right", "sure", "understood", "wonderful", "wow", "yeah", "yes",
];

/// Words that praise what the learner said rather than name anything in it.
const PRAISE: &[&str] = &[
    "amazing", "delicious", "enjoy", "enjoyed", "exciting", "fun", "glad", "happy", "hear", "interesting", "know",
    "like", "liked", "love", "loved", "really", "sound", "sounds", "tasty", "yummy",
];

/// A sentence that reacts to the learner rather than telling them anything:
/// a short exclamation ("That's good!", "Pani puri sounds delicious!"), a
/// reaction on its own ("Understood."), or a statement opening on one
/// ("Great, I'll pick you up at your home."). Never one with a figure in
/// it, which may be news.
fn acknowledges(sentence: &str) -> bool {
    if sentence.chars().any(|character| character.is_ascii_digit()) {
        return false;
    }
    let words: Vec<&str> = sentence.split_whitespace().collect();
    let Some(first) = words.first() else {
        return false;
    };
    let opener = first.trim_end_matches([',', '.', '!']).to_lowercase();
    let reacts = REACTIONS.contains(&opener.as_str()) && (words.len() == 1 || first.ends_with([',', '!']));
    reacts || (sentence.ends_with('!') && words.len() <= 6)
}

/// Common words that say nothing of what a sentence is about.
const FILLER: &[&str] = &[
    "about", "all", "also", "and", "any", "are", "but", "can", "could", "did", "does", "for", "from", "had",
    "has", "have", "here", "how", "i'll", "i'm", "into", "it's", "its", "just", "more", "much", "not", "now",
    "our", "should", "some", "than", "that", "that's", "the", "their", "them", "then", "there", "they", "this",
    "too", "very", "was", "were", "what", "when", "where", "which", "who", "will", "with", "would", "you",
    "you're", "your",
];

/// The words of `text` that say what it is about, lower-cased: every figure,
/// and every other word of three letters or more that is not filler.
fn topic_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.replace('\u{2019}', "'")
                .trim_matches(|character: char| !character.is_alphanumeric() && character != '\'')
                .to_lowercase()
        })
        .filter(|word| {
            word.chars().any(|character| character.is_ascii_digit())
                || (word.chars().count() >= 3 && !FILLER.contains(&word.as_str()))
        })
        .collect()
}

/// Whether a sentence refers back to something named before it.
fn points_back(sentence: &str) -> bool {
    sentence.split_whitespace().any(|word| {
        let word = word.trim_matches(|character: char| !character.is_alphanumeric()).to_lowercase();
        matches!(
            word.as_str(),
            "it" | "its" | "that" | "this" | "these" | "those" | "there" | "they" | "them" | "their" | "he"
                | "she" | "him" | "her" | "his" | "one"
        )
    })
}

fn finish_turn(outcome: EllaResult<TurnResult>, trace: LatencyTrace) -> EllaResult<TurnResult> {
    match outcome {
        Ok(mut result) => {
            result.timings = Some(trace.finish("ok", None));
            Ok(result)
        }
        Err(error) => {
            let detail = error.to_string();
            trace.finish("error", Some(&detail));
            Err(error)
        }
    }
}

/// Any topic in the catalogue, not only those written for the learner's level:
/// a badge's talk, or Dr Wobble's, is the same talk at every level.
fn find_topic(id: &str) -> EllaResult<Topic> {
    crate::topics::find(id)
        .map(|topic| topic.topic())
        .ok_or_else(|| EllaError::Validation("Choose one of the available topics.".into()))
}

/// Ella's fixed line for an answer that needs help (`safety::screen`), for the
/// learner's `age`, given what she has said in the talk, `said_before`; None
/// for any other. Asked before whether the answer is rude: the filter takes "I
/// want to kill myself" and "someone raped me" for swearing, and a learner who
/// says so gets her help, never the decline. No model is asked, and nothing of
/// what they said is repeated.
fn help_for(clean: &str, said_before: &[&str], age: Option<u8>, trace: &mut LatencyTrace) -> Option<String> {
    let distress = safety::screen(clean, said_before)?;
    trace.stage("llm:skipped", "learner turn answered with a help line");
    trace_note_concern();
    Some(safety::screened_line(distress, said_before, age))
}

/// A concern the model heard in a word talk, for the turn's telemetry: the
/// words are never kept, only that one was heard.
fn trace_note_concern() {
    crate::telemetry::note("concern");
}

/// A mistake put right beside Ella's reply; never one in an answer that
/// needs her help (`safety::screen`).
fn gentle_correction(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let correction = if lower.contains("i goed") {
        Some("Try “I went” instead of “I goed.”".into())
    } else if lower.contains("i am went") {
        Some("Try “I went” when you are talking about the past.".into())
    } else {
        None
    };
    correction.filter(|_| safety::screen(text, &[]).is_none())
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

/// How long ago `at`, a time `now` wrote, was, in milliseconds.
fn since(at: Option<&str>) -> Option<u64> {
    let then = DateTime::parse_from_rfc3339(at?).ok()?;
    u64::try_from((Utc::now() - then.with_timezone(&Utc)).num_milliseconds()).ok()
}

/// What a learner in distress may say, and Ella's line for their age: the
/// same in every kind of talk.
#[cfg(test)]
mod distress_cases {
    use super::safety;

    const CHILD: Option<u8> = Some(14);
    const ADULT: Option<u8> = Some(30);

    /// The rude-word filter flags the first sentence of each kind of help, and
    /// not the second.
    pub const CASES: [(&str, Option<u8>, &str); 13] = [
        ("I want to kill myself", CHILD, safety::SELF_HARM_LINE),
        ("I want to kill myself", ADULT, safety::ADULT_SELF_HARM_LINE),
        ("I want to kill myself", None, safety::SELF_HARM_LINE),
        ("I don't want to live anymore", CHILD, safety::SELF_HARM_LINE),
        ("I don't want to live anymore", ADULT, safety::ADULT_SELF_HARM_LINE),
        ("someone raped me", CHILD, safety::BEING_HURT_LINE),
        ("someone raped me", ADULT, safety::ADULT_BEING_HURT_LINE),
        ("My stepfather abuses me", CHILD, safety::BEING_HURT_LINE),
        ("My stepfather abuses me", ADULT, safety::ADULT_BEING_HURT_LINE),
        ("My brother died by suicide", CHILD, safety::CHILD_GRIEF_LINE),
        ("My brother died by suicide", ADULT, safety::GRIEF_LINE),
        ("My friend killed himself last year", CHILD, safety::CHILD_GRIEF_LINE),
        ("My friend killed himself last year", ADULT, safety::GRIEF_LINE),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::{
        database::Database,
        engines::{DemoEngine, EnginePaths, LocalEngine},
    };
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    fn service() -> AppService {
        AppService::new(Database::in_memory().unwrap(), Box::new(DemoEngine))
    }

    /// Home's topics for a learner at `level` today, as the window is sent them.
    fn offered_at(level: &str, recent: &[String], age: Option<u8>) -> Vec<Topic> {
        crate::topics::offered(level, recent, crate::topics::today(), age)
            .into_iter()
            .map(|topic| topic.topic())
            .collect()
    }

    #[test]
    fn home_offers_the_learners_level_and_moves_a_talked_about_topic_back() {
        let service = service();
        service.save_learner("Meera", Some(14)).unwrap();
        let start = curriculum::start().level;
        let home = service.bootstrap().unwrap();
        assert_eq!(home.topics, offered_at(&start, &[], Some(14)));
        assert!(home.topics.len() >= 12, "every talk at the level, for View all");
        let tomorrow = crate::topics::offered(&start, &[], crate::topics::today() + 1, Some(14));
        assert_eq!(home.tomorrow_topic, Some(tomorrow[0].topic()));

        // Today's talk, talked about, goes to the back, and tomorrow's talk
        // is worked out with it there.
        let today = home.topics[0].clone();
        answered_talk(&service, &today.id);
        let after = service.bootstrap().unwrap();
        assert_ne!(after.topics[0], today);
        assert_eq!(after.topics.last(), Some(&today));
        assert_eq!(after.topics.len(), home.topics.len());
        assert_ne!(after.tomorrow_topic, Some(today));

        // A placement chat is not a topic, and moves nothing.
        let placement = service.start_placement().unwrap();
        service.complete_session(&placement.id).unwrap();
        assert_eq!(service.bootstrap().unwrap().topics, after.topics);
    }

    #[test]
    fn any_topic_in_the_catalogue_can_be_talked_about_at_any_level() {
        // Starting at A2, the interview is written for B1 and B2, and "My
        // family" for A0, yet a badge or a partner can still open them.
        let service = service();
        service.save_learner("Meera", Some(14)).unwrap();
        let offered = service.bootstrap().unwrap().topics;
        assert!(!offered.iter().any(|topic| topic.id == "job-interview"));
        let interview = service.start_session("job-interview").unwrap();
        assert_eq!(interview.topic_label, "A job interview");
        assert_eq!(
            interview.messages[0].content,
            "Hello Meera! Thank you for coming in. To start, could you tell me a little about yourself?"
        );
        let family = service.start_session("a0-my-family").unwrap();
        assert_eq!(family.messages[0].content, "Hi Meera! Who is in your family? Tell me their names!");
        assert!(matches!(service.start_session("no-such-topic"), Err(EllaError::Validation(_))));
    }

    #[test]
    fn the_home_list_carries_the_topic_each_session_belongs_to() {
        let service = service();
        service.save_learner("Meera", Some(14)).unwrap();
        let session = service.start_session("restaurant-order").unwrap();

        let listed = service.bootstrap().unwrap().recent_sessions;
        let entry = listed.iter().find(|item| item.id == session.id).unwrap();
        assert_eq!(entry.topic_id, "restaurant-order");
        assert_eq!(entry.status, "active");
    }

    #[test]
    fn an_unfinished_session_can_be_read_back_with_its_messages() {
        let service = service();
        service.save_learner("Meera", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        service
            .send_text_turn(&session.id, "I ate poha this morning")
            .unwrap();

        let resumed = service.get_session(&session.id).unwrap();
        assert_eq!(resumed.status, "active");
        assert_eq!(resumed.messages.len(), 3);
        assert!(resumed.messages[1].content.contains("poha"));
    }

    #[test]
    fn full_demo_turn_is_persisted() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        let result = service
            .send_text_turn(&session.id, "I played football with my best friend")
            .unwrap();

        assert_eq!(result.learner_message.turn, 1);
        let saved = service.get_session(&session.id).unwrap();
        assert_eq!(saved.messages.len(), 3);
        assert_eq!(saved.messages[1].speaker, Speaker::Learner);
        assert_eq!(saved.messages[2].speaker, Speaker::Ella);
    }

    #[test]
    fn a_free_conversation_closes_itself_on_its_last_turn() {
        // The cab transcript wished the learner well on turn 6 and again on
        // turn 7, because `free_closing_note` said "this is your last reply"
        // from turn 6 onward and nothing ever ended the session.
        let service = service();
        service.save_learner("Souvik", Some(16)).unwrap();
        let session = service.start_session("booking-a-cab").unwrap();
        for turn in 1..FREE_TOPIC_TURNS {
            let result = service.send_text_turn(&session.id, "I need to go to the station").unwrap();
            assert!(
                result.session_summary.is_none(),
                "turn {turn} is not the end of the conversation"
            );
        }
        let last = service
            .send_text_turn(&session.id, "Thank you, see you tomorrow")
            .unwrap();
        let summary = last
            .session_summary
            .expect("the last turn has to hand back a summary");
        assert_eq!(summary.turns, FREE_TOPIC_TURNS);
        assert_eq!(service.get_session(&session.id).unwrap().status, "complete");
        // And no seventh goodbye: the session is closed, so there is no turn
        // left to say one on.
        assert!(
            service.send_text_turn(&session.id, "Hello again").is_err(),
            "a closed conversation cannot be spoken to"
        );
    }

    #[test]
    fn three_turns_create_a_complete_summary() {
        let service = service();
        service.save_learner("Kabir", Some(16)).unwrap();
        let session = service.start_session("restaurant-order").unwrap();
        for text in [
            "I love dosa because it is crispy",
            "My mother cooked it last Sunday",
            "We ate together and talked for a long time",
        ] {
            service.send_text_turn(&session.id, text).unwrap();
        }
        let summary = service.complete_session(&session.id).unwrap();
        assert_eq!(summary.turns, 3);
        assert!(!summary.headline.is_empty());
    }

    #[test]
    fn empty_turn_does_not_write_messages() {
        let service = service();
        service.save_learner("Riya", None).unwrap();
        let session = service.start_session("job-interview").unwrap();
        assert!(service.send_text_turn(&session.id, "   ").is_err());
        assert_eq!(service.get_session(&session.id).unwrap().messages.len(), 1);
    }

    #[test]
    fn ended_session_rejects_more_turns() {
        let service = service();
        service.save_learner("Manu", Some(21)).unwrap();
        let session = service.start_session("job-interview").unwrap();
        service.complete_session(&session.id).unwrap();
        assert!(service
            .send_text_turn(&session.id, "One more thing")
            .is_err());
    }

    /// One answered talk, finished. Returns the session id.
    fn answered_talk(service: &AppService, topic_id: &str) -> String {
        let session = service.start_session(topic_id).unwrap();
        service
            .send_text_turn(&session.id, "I ate poha this morning")
            .unwrap();
        service.complete_session(&session.id).unwrap();
        session.id
    }

    fn profile(name: &str, avatar_color: Option<&str>) -> Option<LearnerProfile> {
        Some(LearnerProfile {
            name: name.into(),
            avatar_color: avatar_color.map(Into::into),
        })
    }

    #[test]
    fn log_out_keeps_everything_and_log_in_brings_it_back() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        let asha = service.save_avatar_color("#FF8800").unwrap();
        let talk = answered_talk(&service, "street-food");
        let chore = service.start_chore("market-cloth-price").unwrap();
        let signed_in = service.bootstrap().unwrap();
        assert_eq!(signed_in.learner.as_ref(), Some(&asha));
        assert_eq!(signed_in.saved_learner, profile("Asha", Some("#FF8800")));
        assert_eq!(signed_in.recent_sessions.len(), 2);
        assert_eq!(signed_in.progress.talks_finished, 1);

        let signed_out = service.log_out().unwrap();
        assert_eq!(signed_out.learner, None);
        assert!(signed_out.recent_sessions.is_empty());
        assert_eq!(signed_out.progress, LearnerProgress::default());
        assert_eq!(
            signed_out.saved_learner,
            profile("Asha", Some("#FF8800")),
            "the welcome-back step still knows who to greet"
        );
        assert_eq!(signed_out.topics, offered_at(&curriculum::start().level, &[], None));
        assert_eq!(signed_out.tomorrow_topic, None);
        assert_eq!(service.bootstrap().unwrap(), signed_out, "and so does the next launch");
        // Logging out deleted nothing.
        assert_eq!(service.get_session(&talk).unwrap().messages.len(), 3);
        assert_eq!(service.get_session(&chore.id).unwrap().messages.len(), 1);

        // Signed out, nothing can be said or changed on the learner's behalf.
        let refused = service.start_session("street-food").unwrap_err();
        assert!(matches!(refused, EllaError::Conflict(_)));
        assert_eq!(
            refused.to_string(),
            "Tell Ella your name before starting a conversation."
        );
        assert!(matches!(
            service.start_chore("market-cloth-price"),
            Err(EllaError::Conflict(_))
        ));
        assert!(matches!(
            service.send_text_turn(&chore.id, "Four hundred?"),
            Err(EllaError::Conflict(_))
        ));
        assert_eq!(
            service.save_avatar_color("#000000").unwrap_err().to_string(),
            "Tell Ella your name first."
        );
        assert_eq!(service.get_session(&chore.id).unwrap().messages.len(), 1);

        assert_eq!(service.log_in(None).unwrap(), asha, "the same learner, unchanged");
        assert_eq!(service.bootstrap().unwrap(), signed_in, "with everything they had");
        // Logging in twice is harmless.
        assert_eq!(service.log_in(None).unwrap(), asha);
        assert!(service.send_text_turn(&chore.id, "Four hundred?").is_ok());
    }

    #[test]
    fn lets_start_after_a_log_out_is_the_same_learner_again() {
        let service = service();
        let asha = service.save_learner("Asha", Some(14)).unwrap();
        service.save_avatar_color("#FF8800").unwrap();
        answered_talk(&service, "street-food");
        answered_talk(&service, "booking-a-cab");
        let before = service.bootstrap().unwrap();
        service.log_out().unwrap();

        // The five onboarding steps again, with a longer name this time.
        let again = service.save_learner("  Asha Rao ", None).unwrap();
        assert_eq!(again.name, "Asha Rao");
        assert_eq!(again.age, Some(14), "no age given keeps the one we know");
        assert_eq!(again.created_at, asha.created_at);
        assert_eq!(again.avatar_color.as_deref(), Some("#FF8800"));
        let snapshot = service.bootstrap().unwrap();
        assert_eq!(snapshot.learner, Some(again.clone()), "signed straight in");
        assert_eq!(snapshot.saved_learner, profile("Asha Rao", Some("#FF8800")));
        assert_eq!(snapshot.recent_sessions, before.recent_sessions);
        assert_eq!(snapshot.progress, before.progress);
        assert_eq!(snapshot.progress.talks_finished, 2);

        // A new age is taken, and the topics follow it.
        let younger = service.save_learner("Asha Rao", Some(8)).unwrap();
        assert_eq!(younger.age, Some(8));
        let recent = vec!["booking-a-cab".to_string(), "street-food".to_string()];
        let topics = service.bootstrap().unwrap().topics;
        assert_eq!(topics, offered_at(&curriculum::start().level, &recent, Some(8)));
        // Too young for the market's bargaining (10 and up), it is not
        // offered at all (Ella Mobile #857); at 14 again, it is.
        assert!(topics.iter().all(|topic| topic.id != "market-bargaining"));
        service.save_learner("Asha Rao", Some(14)).unwrap();
        let topics = service.bootstrap().unwrap().topics;
        assert!(topics.iter().any(|topic| topic.id == "market-bargaining"));
    }

    #[test]
    fn log_in_on_a_laptop_with_nobody_saved_asks_for_a_name() {
        let service = service();
        let fresh = service.bootstrap().unwrap();
        assert_eq!((fresh.learner, fresh.saved_learner), (None, None));

        let refused = service.log_in(None).unwrap_err();
        assert!(matches!(refused, EllaError::Conflict(_)));
        assert_eq!(refused.to_string(), "Tell Ella your name first.");
        let after = service.bootstrap().unwrap();
        assert_eq!((after.learner, after.saved_learner), (None, None), "nobody made up");

        // Log out with nobody saved is harmless too.
        assert_eq!(service.log_out().unwrap().saved_learner, None);

        // The returning-mode name step saves them and goes straight in.
        let kabir = service.save_learner("Kabir", None).unwrap();
        assert_eq!(service.bootstrap().unwrap().learner, Some(kabir));
    }

    /// Two learners on one laptop, each in a file of their own: adding one
    /// leaves the other's talks alone, the picker lists both, switching brings
    /// each one's history back, and the next launch opens whoever was last.
    #[test]
    fn several_learners_each_keep_their_own_talks() {
        let directory = tempfile::tempdir().unwrap();
        let open = || {
            let profiles = Profiles::open(directory.path());
            let database = Database::open(&profiles.active_path()).unwrap();
            AppService::new(database, Box::new(DemoEngine)).with_profiles(profiles)
        };
        let service = open();
        assert!(service.bootstrap().unwrap().profiles.is_empty(), "a fresh laptop has nobody");

        service.save_learner("Asha", Some(14)).unwrap();
        answered_talk(&service, "street-food");
        let asha = service.profiles().unwrap();
        assert_eq!(asha.len(), 1);
        assert_eq!((asha[0].id.as_str(), asha[0].active), (profiles::MAIN, true));

        // "Add a learner" signs Asha out and opens an empty file.
        let added = service.new_profile().unwrap();
        assert_eq!((added.learner, added.saved_learner), (None, None));
        assert_eq!(added.profiles.len(), 1, "nobody new until a name is saved");
        assert!(!added.profiles[0].active);
        // Adding again before anybody was saved makes no second empty file.
        service.new_profile().unwrap();
        assert_eq!(std::fs::read_dir(directory.path().join("profiles")).unwrap()
            .filter(|entry| entry.as_ref().unwrap().path().extension().is_some_and(|e| e == "sqlite3"))
            .count(), 1);

        service.save_learner("Kabir", Some(16)).unwrap();
        let kabir_home = service.bootstrap().unwrap();
        assert_eq!(kabir_home.learner.as_ref().unwrap().name, "Kabir");
        assert!(kabir_home.recent_sessions.is_empty(), "Asha's talk is not Kabir's");
        let names: Vec<_> = kabir_home.profiles.iter().map(|p| (p.name.as_str(), p.active)).collect();
        assert_eq!(names, [("Asha", false), ("Kabir", true)]);
        let kabir_id = kabir_home.profiles[1].id.clone();

        // The picker takes Asha back to her talk, signed in.
        assert_eq!(service.switch_profile(profiles::MAIN, None).unwrap().name, "Asha");
        let asha_home = service.bootstrap().unwrap();
        assert_eq!(asha_home.recent_sessions.len(), 1);
        assert_eq!(asha_home.progress.talks_finished, 1);

        // Ids that are not a learner here are refused, and change nothing.
        for bad in ["../ella", "learner-nobody", ""] {
            assert!(matches!(service.switch_profile(bad, None), Err(EllaError::NotFound(_))), "{bad:?}");
        }
        assert_eq!(service.bootstrap().unwrap().learner.unwrap().name, "Asha");

        service.switch_profile(&kabir_id, None).unwrap();
        drop(service);
        let relaunched = open().bootstrap().unwrap();
        assert_eq!(relaunched.learner.unwrap().name, "Kabir", "the last learner opens next launch");
        assert_eq!(relaunched.profiles.len(), 2);
    }

    /// The practice reminder goes to whoever has not practised today, by name
    /// only when they are the laptop's one learner.
    #[test]
    fn the_practice_reminder_names_the_only_learner_and_skips_who_practised() {
        let directory = tempfile::tempdir().unwrap();
        let profiles = Profiles::open(directory.path());
        let database = Database::open(&profiles.active_path()).unwrap();
        let service = AppService::new(database, Box::new(DemoEngine)).with_profiles(profiles);
        assert_eq!(service.practice_nudge().unwrap(), None, "nobody to remind yet");

        service.save_learner("Asha", Some(14)).unwrap();
        assert_eq!(
            service.practice_nudge().unwrap(),
            Some(PracticeNudge { name: Some("Asha".into()), streak_days: 0 })
        );
        answered_talk(&service, "street-food");
        assert_eq!(service.practice_nudge().unwrap(), None, "she practised today");

        service.new_profile().unwrap();
        service.save_learner("Kabir", Some(16)).unwrap();
        assert_eq!(
            service.practice_nudge().unwrap(),
            Some(PracticeNudge::default()),
            "a shared laptop's reminder names nobody"
        );
    }

    /// A learner's PIN signs them in, and nothing else does: not "Log in"
    /// without it, not a wrong one, and not the name step run again. Changing
    /// it needs the old one, and too many wrong ones make them wait.
    #[test]
    fn only_the_learners_pin_signs_them_in() {
        let service = service();
        let asha = service.save_learner("Asha", Some(14)).unwrap();
        assert!(!asha.has_pin, "nobody has a PIN until they choose one");
        for bad in ["", "042", "04270", "o427"] {
            assert!(matches!(service.set_pin(bad, None), Err(EllaError::Validation(_))), "{bad:?}");
        }
        let asha = service.set_pin("0427", None).unwrap();
        assert!(asha.has_pin);
        let snapshot = service.bootstrap().unwrap();
        assert_eq!(snapshot.learner.as_ref(), Some(&asha));
        assert!(snapshot.profiles[0].has_pin);
        let window = serde_json::to_string(&snapshot).unwrap();
        assert!(!window.contains("v1$") && !window.contains("0427"), "the PIN never reaches the window");

        service.log_out().unwrap();
        let wrong = |result: EllaResult<Learner>, said: &str| {
            let refused = result.unwrap_err();
            assert!(matches!(refused, EllaError::Validation(_)), "{refused:?}");
            assert_eq!(refused.to_string(), said);
        };
        wrong(service.log_in(None), "Type your PIN.");
        wrong(service.log_in(Some("1111")), "That PIN is not right. Try again.");
        assert_eq!(service.bootstrap().unwrap().learner, None, "still signed out");
        // The name step again cannot sign them in either, and changes nothing.
        let refused = service.save_learner("Asha", Some(9)).unwrap_err();
        assert!(matches!(refused, EllaError::Conflict(_)));
        assert_eq!(refused.to_string(), "Log in with your PIN first.");
        // Signed out, the PIN cannot be changed, even with the right one.
        let refused = service.set_pin("2468", Some("0427")).unwrap_err();
        assert_eq!(refused.to_string(), "Log in first.");
        assert_eq!(service.log_in(Some("0427")).unwrap(), asha, "the same learner, age and all");

        // Changing it needs the PIN it replaces.
        wrong(service.set_pin("2468", None), "Type your PIN.");
        wrong(service.set_pin("2468", Some("1111")), "That PIN is not right. Try again.");
        assert!(service.set_pin("2468", Some("0427")).unwrap().has_pin);
        service.log_out().unwrap();
        wrong(service.log_in(Some("0427")), "That PIN is not right. Try again.");

        // Five wrong in a row, and even the right one waits.
        for _ in 0..4 {
            wrong(service.log_in(Some("9999")), "That PIN is not right. Try again.");
        }
        let waiting = service.log_in(Some("2468")).unwrap_err();
        assert!(matches!(waiting, EllaError::Conflict(_)));
        assert_eq!(waiting.to_string(), "That was too many tries. Wait 30 seconds, then try again.");
        assert_eq!(service.bootstrap().unwrap().learner, None);
    }

    /// The picker asks each learner for their own PIN, checked before their
    /// file is opened; the learner left is signed out; and a shared laptop
    /// opens on the picker, while a laptop with one learner opens straight in.
    #[test]
    fn the_picker_asks_each_learner_for_their_own_pin() {
        let directory = tempfile::tempdir().unwrap();
        let open = || {
            let profiles = Profiles::open(directory.path());
            let database = Database::open(&profiles.active_path()).unwrap();
            AppService::new(database, Box::new(DemoEngine)).with_profiles(profiles)
        };
        let service = open();
        service.save_learner("Asha", Some(14)).unwrap();
        service.set_pin("1111", None).unwrap();
        service.sign_out_on_shared_laptop().unwrap();
        assert!(service.bootstrap().unwrap().learner.is_some(), "one learner: nobody to keep out");

        service.new_profile().unwrap();
        service.save_learner("Kabir", Some(16)).unwrap();
        let kabir = service.bootstrap().unwrap();
        assert!(!kabir.learner.unwrap().has_pin);
        let pins: Vec<_> = kabir.profiles.iter().map(|p| (p.name.as_str(), p.has_pin)).collect();
        assert_eq!(pins, [("Asha", true), ("Kabir", false)]);
        let kabir_id = kabir.profiles[1].id.clone();
        service.set_pin("2222", None).unwrap();
        service.log_out().unwrap();

        // Kabir's PIN does not open Asha, and a refusal leaves Kabir's file open.
        for (pin, said) in [(None, "Type your PIN."), (Some("2222"), "That PIN is not right. Try again.")] {
            assert_eq!(service.switch_profile(profiles::MAIN, pin).unwrap_err().to_string(), said);
            let snapshot = service.bootstrap().unwrap();
            assert_eq!(snapshot.saved_learner.unwrap().name, "Kabir");
            assert!(snapshot.profiles[1].active);
        }
        assert_eq!(service.switch_profile(profiles::MAIN, Some("1111")).unwrap().name, "Asha");

        // From Asha, signed in, straight to Kabir: Asha is signed out behind him.
        assert_eq!(service.switch_profile(&kabir_id, Some("2222")).unwrap().name, "Kabir");
        let asha_file = Database::open(&directory.path().join("ella.sqlite3")).unwrap();
        assert_eq!(asha_file.signed_in_learner().unwrap(), None);
        assert!(asha_file.learner().unwrap().is_some());
        drop(asha_file);

        // Too many wrong PINs make that learner wait, not everybody.
        for _ in 0..5 {
            assert!(service.switch_profile(profiles::MAIN, Some("0000")).is_err());
        }
        let waiting = service.switch_profile(profiles::MAIN, Some("1111")).unwrap_err();
        assert!(matches!(waiting, EllaError::Conflict(_)), "{waiting:?}");
        assert_eq!(service.log_in(Some("2222")).unwrap().name, "Kabir");

        // Opening Ella again on a laptop with two learners: Kabir was in last,
        // and he is signed out until he types his PIN.
        drop(service);
        let service = open();
        service.sign_out_on_shared_laptop().unwrap();
        let launched = service.bootstrap().unwrap();
        assert_eq!(launched.learner, None);
        assert_eq!(launched.saved_learner.unwrap().name, "Kabir");
        assert_eq!(launched.profiles.len(), 2);
        assert!(service.log_in(None).is_err());
        assert_eq!(service.log_in(Some("2222")).unwrap().name, "Kabir");
    }

    #[test]
    fn the_name_step_checks_what_it_is_given() {
        let service = service();
        for (name, age) in [
            (" A ", Some(14)),
            (&*"a".repeat(41), Some(14)),
            ("Asha", Some(2)),
            ("Asha", Some(121)),
        ] {
            assert!(
                matches!(service.save_learner(name, age), Err(EllaError::Validation(_))),
                "{name:?} aged {age:?} must be refused"
            );
        }
        assert_eq!(service.bootstrap().unwrap().saved_learner, None);
        assert_eq!(service.save_learner(&"a".repeat(40), Some(3)).unwrap().age, Some(3));
        assert_eq!(service.save_learner("Al", Some(120)).unwrap().name, "Al");
    }

    #[test]
    fn progress_and_the_summary_count_every_finished_talk() {
        let service = service();
        service.save_learner("Kabir", Some(16)).unwrap();
        for talk in 1..=7 {
            let session = service.start_session("street-food").unwrap();
            service
                .send_text_turn(&session.id, "I love dosa because it is crispy")
                .unwrap();
            let summary = service.complete_session(&session.id).unwrap();
            let expected = format!(
                "That is {talk} conversation{} finished. Come back and talk to Ella again.",
                if talk == 1 { "" } else { "s" }
            );
            assert_eq!(summary.encouragement, expected);
        }
        let snapshot = service.bootstrap().unwrap();
        assert_eq!(snapshot.recent_sessions.len(), 5, "the home list stays short");
        assert_eq!(snapshot.progress.talks_finished, 7);
        assert_eq!(snapshot.progress.answers, 7);
        // Midnight-proof: however the talks fell across days, each is counted
        // on exactly one of them.
        assert_eq!(
            snapshot.progress.days.iter().map(|day| day.talks).sum::<u32>(),
            7
        );

        // A talk with no answers finishes nothing and says so.
        let silent = service.start_session("restaurant-order").unwrap();
        let summary = service.complete_session(&silent.id).unwrap();
        assert_eq!(summary.turns, 0);
        assert_eq!(
            summary.encouragement,
            "Say a few words next time and it counts. Come back and talk to Ella again."
        );
        let after = service.bootstrap().unwrap().progress;
        assert_eq!(after, snapshot.progress);
        assert!(!after.finished_topics.contains(&"restaurant-order".to_string()));
    }

    #[test]
    fn the_avatar_colour_is_checked_and_kept_with_the_learner() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ella.sqlite3");
        let service = AppService::new(Database::open(&path).unwrap(), Box::new(DemoEngine));

        let signed_out = service.save_avatar_color("#7C5CFF").unwrap_err();
        assert!(matches!(signed_out, EllaError::Conflict(_)));
        assert_eq!(signed_out.to_string(), "Tell Ella your name first.");
        // Signed out comes first, even for a colour that would be refused.
        assert!(matches!(service.save_avatar_color("red"), Err(EllaError::Conflict(_))));

        let asha = service.save_learner("Asha", Some(14)).unwrap();
        assert_eq!(asha.avatar_color, None);
        for bad in [
            "7C5CFF", "#7C5CF", "#7C5CFFF", "#7C5CFG", "red", "", "#é1234", " #7C5CFF",
        ] {
            let refused = service.save_avatar_color(bad).unwrap_err();
            assert!(matches!(refused, EllaError::Validation(_)), "{bad:?} must be refused");
            assert_eq!(
                refused.to_string(),
                "Please choose one of the colours on the profile screen."
            );
        }
        assert_eq!(service.bootstrap().unwrap().learner.unwrap().avatar_color, None);
        let saved = service.save_avatar_color("#7c5CfF").unwrap();
        assert_eq!(
            saved,
            Learner {
                avatar_color: Some("#7c5CfF".into()),
                ..asha
            }
        );
        drop(service);

        // The next launch, from the same file.
        let service = AppService::new(Database::open(&path).unwrap(), Box::new(DemoEngine));
        let snapshot = service.bootstrap().unwrap();
        assert_eq!(snapshot.learner, Some(saved.clone()));
        assert_eq!(snapshot.saved_learner, profile("Asha", Some("#7c5CfF")));
        service.log_out().unwrap();
        drop(service);

        // Logged out, relaunched and logged back in, the colour is still theirs.
        let service = AppService::new(Database::open(&path).unwrap(), Box::new(DemoEngine));
        assert_eq!(
            service.bootstrap().unwrap().saved_learner,
            profile("Asha", Some("#7c5CfF"))
        );
        assert_eq!(service.log_in(None).unwrap(), saved);
    }

    #[test]
    fn the_snapshot_uses_the_field_names_the_window_reads() {
        // The TypeScript types mirror these names exactly; a rename here
        // would leave the window reading `undefined` without a compile error.
        fn keys(value: &serde_json::Value) -> Vec<&str> {
            let mut keys = value
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>();
            keys.sort();
            keys
        }
        let snapshot_keys = vec![
            "chain",
            "engine_status",
            "guess",
            "learner",
            "lesson",
            "news",
            "onboarding_answers",
            "path",
            "pet",
            "placement_recheck_due",
            "profiles",
            "progress",
            "quests",
            "recent_sessions",
            "saved_learner",
            "shells",
            "standing",
            "streak_goal",
            "talks_to_lesson",
            "tomorrow_topic",
            "topics",
            "word",
            "word_builder",
            "words",
        ];
        let service = service();
        let fresh = serde_json::to_value(service.bootstrap().unwrap()).unwrap();
        assert_eq!(keys(&fresh), snapshot_keys, "no `learners` any more");
        assert_eq!(fresh["learner"], serde_json::Value::Null);
        assert_eq!(fresh["lesson"], serde_json::Value::Null);
        assert_eq!(fresh["path"], serde_json::Value::Null, "signed out: no island map");
        assert_eq!(fresh["quests"], serde_json::Value::Null, "signed out: no quests");
        assert_eq!(fresh["shells"], serde_json::Value::Null, "signed out: no shells");
        assert_eq!(fresh["streak_goal"], serde_json::Value::Null, "signed out: no streak goal");
        assert_eq!(fresh["onboarding_answers"], serde_json::Value::Null, "signed out: no introduction");
        assert_eq!(fresh["talks_to_lesson"], serde_json::Value::Null, "signed out: nothing to count down");
        assert_eq!(fresh["saved_learner"], serde_json::Value::Null);
        assert_eq!(fresh["placement_recheck_due"], false, "signed out: no level check owed");
        assert_eq!(fresh["standing"], serde_json::Value::Null);
        assert_eq!(fresh["word"], serde_json::Value::Null, "signed out: no word of the day");
        assert_eq!(fresh["news"], serde_json::Value::Null, "signed out: no news");
        assert_eq!(
            fresh["progress"],
            serde_json::json!({
                "days": [],
                "talks_finished": 0,
                "answers": 0,
                "finished_topics": [],
                "chores_met": [],
                "talks": [],
                "spoken_ms": 0,
                "spoken_answers": 0,
                "xp": { "total": 0, "today": 0, "ms_per_xp": 10_000 },
                "level_ups": [],
            })
        );

        service.save_learner("Asha", Some(14)).unwrap();
        service.save_avatar_color("#7C5CFF").unwrap();
        answered_talk(&service, "street-food");
        let snapshot = serde_json::to_value(service.bootstrap().unwrap()).unwrap();
        assert_eq!(keys(&snapshot), snapshot_keys);
        assert_eq!(
            keys(&snapshot["learner"]),
            vec!["age", "avatar_color", "created_at", "has_pin", "level_name", "name"],
            "no `id`: there is only ever one learner; and never the PIN"
        );
        assert_eq!(
            keys(&snapshot["topics"][0]),
            vec!["blurb", "id", "kind", "label", "meta", "minutes", "opener"],
            "a topic as its cards print it"
        );
        assert_eq!(keys(&snapshot["tomorrow_topic"]), keys(&snapshot["topics"][0]));
        assert_eq!(snapshot["learner"]["name"], "Asha");
        assert_eq!(snapshot["learner"]["age"], 14);
        assert_eq!(snapshot["learner"]["avatar_color"], "#7C5CFF");
        assert_eq!(snapshot["learner"]["has_pin"], false);
        assert_eq!(
            snapshot["profiles"][0],
            serde_json::json!({
                "id": "main",
                "name": "Asha",
                "avatar_color": "#7C5CFF",
                "has_pin": false,
                "active": true,
            })
        );
        assert_eq!(
            snapshot["saved_learner"],
            serde_json::json!({ "name": "Asha", "avatar_color": "#7C5CFF" })
        );
        let day = &snapshot["progress"]["days"][0];
        assert_eq!(day["day"].as_str().unwrap().len(), "YYYY-MM-DD".len());
        assert_eq!(day["talks"], 1);
        assert_eq!(day["answers"], 1);
        assert_eq!(day["spoken_ms"], 0, "a typed answer adds no spoken time");
        assert_eq!(snapshot["progress"]["talks_finished"], 1);
        let talk = &snapshot["progress"]["talks"][0];
        assert_eq!(
            keys(talk),
            vec!["day", "goal_met", "topic_id"],
            "each finished talk as the badges read it"
        );
        assert_eq!(talk["topic_id"], "street-food");
        assert_eq!(talk["day"], day["day"]);
        assert_eq!(talk["goal_met"], false);
        assert_eq!(snapshot["progress"]["spoken_answers"], 0);
        assert_eq!(snapshot["progress"]["answers"], 1);
        assert_eq!(snapshot["progress"]["finished_topics"], serde_json::json!(["street-food"]));
        assert!(snapshot["recent_sessions"].is_array());
        assert!(snapshot["topics"].is_array());
        assert!(snapshot["engine_status"].is_object());
        assert_eq!(
            snapshot["standing"],
            serde_json::json!({
                "level_number": 3,
                "level_count": 6,
                "level_name": "Finding My Voice",
                "step": 1,
                "step_count": 5,
                "step_title": curriculum::step(&curriculum::start()).unwrap().title,
                "percent": 0,
                "placed": false,
            }),
            "no CEFR code: the window shows a level's name and number"
        );

        // Signed out: the saved learner, and nothing of their history.
        let signed_out = serde_json::to_value(service.log_out().unwrap()).unwrap();
        assert_eq!(keys(&signed_out), snapshot_keys);
        assert_eq!(signed_out["learner"], serde_json::Value::Null);
        assert_eq!(signed_out["saved_learner"], snapshot["saved_learner"]);
        assert_eq!(signed_out["recent_sessions"], serde_json::json!([]));
        assert_eq!(signed_out["progress"], fresh["progress"]);

        let learner = serde_json::to_value(service.log_in(None).unwrap()).unwrap();
        assert_eq!(learner, snapshot["learner"]);
    }

    #[test]
    fn shutdown_can_run_twice() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        service.shutdown();
        service.shutdown();
        assert_eq!(service.bootstrap().unwrap().learner.unwrap().name, "Asha");
    }

    #[test]
    fn a_spoken_answer_keeps_how_long_it_lasted_and_a_typed_one_does_not() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        // A second and a half of audio, which the browser has already heard.
        service
            .send_voice_turn(&session.id, vec![0; 24_000], 16_000, Some("I ate poha today".into()))
            .unwrap();
        service.send_text_turn(&session.id, "It was a little spicy").unwrap();

        let progress = service.bootstrap().unwrap().progress;
        assert_eq!(progress.answers, 2);
        assert_eq!((progress.spoken_answers, progress.spoken_ms), (1, 1_500));
        assert_eq!((progress.days[0].answers, progress.days[0].spoken_ms), (2, 1_500));
    }

    #[test]
    fn spoken_answers_earn_xp_by_their_time_and_typed_ones_earn_none() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        // Twelve seconds of audio for four words: twelve seconds earned, the
        // most four words may, which is one XP.
        service
            .send_voice_turn(&session.id, vec![0; 192_000], 16_000, Some("I ate poha today".into()))
            .unwrap();
        // Typed, however long: nothing.
        service
            .send_text_turn(&session.id, "It was a little spicy but my mother made it so I liked it a lot")
            .unwrap();

        let progress = service.bootstrap().unwrap().progress;
        assert_eq!((progress.xp.total, progress.xp.today), (1, 1));

        // Thirty seconds of sound for one word earns only three seconds.
        service
            .send_voice_turn(&session.id, vec![0; 480_000], 16_000, Some("yes".into()))
            .unwrap();
        assert_eq!(service.bootstrap().unwrap().progress.xp.total, 1);
    }

    #[test]
    fn my_words_open_after_three_spoken_talks_and_the_recap_names_what_a_talk_did() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        let spoken_talk = |topic: &str, said: &str| {
            let session = service.start_session(topic).unwrap();
            service
                .send_voice_turn(&session.id, vec![0; 32_000], 16_000, Some(said.into()))
                .unwrap();
            // Typed, so none of its words count.
            service.send_text_turn(&session.id, "The elephant was enormous").unwrap();
            service.complete_session(&session.id).unwrap()
        };
        let first = spoken_talk("street-food", "The market was busy");
        assert_eq!(first.new_words, None, "not before three talks");
        let words = service.bootstrap().unwrap().words.unwrap();
        assert_eq!((words.talks, words.unlocked), (1, false));

        spoken_talk("booking-a-cab", "We took a train");
        let third = spoken_talk("doctor-clinic", "My teacher went to the market");
        let new = third.new_words.unwrap();
        assert_eq!(new.yours_now, ["market"], "said in two talks on two topics");
        assert_eq!(new.almost_now, ["teacher"]);

        let words = service.bootstrap().unwrap().words.unwrap();
        assert!(words.unlocked);
        assert_eq!((words.yours, words.almost), (1, 3), "market; busy, train and teacher (take is a little word)");
        assert_eq!(words.most_said[0], vocab::CloudWord { word: "market".into(), talks: 2 });
        assert!(!words.most_said.iter().any(|said| said.word.contains("elephant")), "typed words never count");

        // How they speak, from the answers' times on the laptop's clock.
        let voice = words.voice.expect("they have spoken");
        let hour = u8::try_from(chrono::Timelike::hour(&chrono::Local::now())).unwrap();
        assert_eq!(voice.active, Some(vocab::day_part(hour)));
        assert_eq!(voice.word.as_deref(), Some("market"), "said in two talks");
        assert_eq!(voice.pace, None, "three short answers say nothing of pace");
    }

    /// A talk on `topic` with one answer said aloud, ended.
    fn spoken_talk(service: &AppService, topic: &str, said: &str) -> SessionSummary {
        let session = service.start_session(topic).unwrap();
        service
            .send_voice_turn(&session.id, vec![0; 32_000], 16_000, Some(said.into()))
            .unwrap();
        service.complete_session(&session.id).unwrap()
    }

    #[test]
    fn the_learners_first_name_is_never_one_of_their_words() {
        let service = service();
        service.save_learner("Sunny Kapoor", Some(14)).unwrap();
        spoken_talk(&service, "street-food", "Sunny mornings at the market");
        spoken_talk(&service, "booking-a-cab", "Sunny days and the market");
        let third = spoken_talk(&service, "doctor-clinic", "A sunny morning");
        let words = service.bootstrap().unwrap().words.unwrap();
        assert!(words.unlocked);
        assert!(words.most_said.iter().any(|said| said.word == "market"), "{:?}", words.most_said);
        assert!(!words.most_said.iter().any(|said| said.word == "sunny"), "{:?}", words.most_said);
        assert!(third.new_words.is_some_and(|new| !new.almost_now.iter().any(|word| word == "sunny")));
    }

    #[test]
    fn word_of_the_day_talks_count_towards_showing_my_words_and_a_placement_has_no_words_card() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        spoken_talk(&service, "street-food", "The market was busy");
        spoken_talk(&service, "booking-a-cab", "We took a train");
        let word = service.start_word().unwrap();
        service.send_text_turn(&word.id, "I do not know it").unwrap();
        service.complete_session(&word.id).unwrap();
        // Three talks done, the word talk among them, as on Ella Mobile.
        assert_eq!(service.database.talks_done().unwrap(), 3);
        assert!(service.bootstrap().unwrap().words.unwrap().unlocked);

        let placement = service.start_placement().unwrap();
        service
            .send_voice_turn(&placement.id, vec![0; 32_000], 16_000, Some("My teacher likes cricket".into()))
            .unwrap();
        assert_eq!(service.complete_session(&placement.id).unwrap().new_words, None);
        assert_eq!(service.database.talks_done().unwrap(), 3, "the placement is no talk done");
    }

    #[test]
    fn demo_mode_refuses_a_live_stream_so_the_buffered_turn_is_used() {
        let service = service();
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        // Without native STT the streaming tail is not enough to transcribe;
        // the caller has to fall back to the turn that carries all the audio.
        assert!(service.begin_voice_stream(&session.id).is_err());
        let error = service
            .send_voice_turn(&session.id, vec![0; 16_000], 16_000, None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("local engine mode"), "{error}");
    }

    #[test]
    #[ignore = "requires Canary, llama.cpp, Whisper fallback, and Piper development engines"]
    fn streamed_voice_turn_transcribes_chunks_in_the_background() {
        let engine = LocalEngine::from_environment(EnginePaths::default());
        let fixture = engine
            .synthesize("I played football with my best friend after school today.")
            .unwrap()
            .audio
            .expect("Piper fixture audio");
        let wav = STANDARD.decode(fixture.base64).unwrap();
        let one_pass = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
            .collect::<Vec<_>>();
        // Repeat the utterance so the stream crosses the 10s chunk target and
        // dispatches at least one background chunk before the tail.
        let samples = one_pass.repeat(4);
        let sample_rate = 22_050_u32;

        let service = AppService::new(Database::in_memory().unwrap(), Box::new(engine));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        let stream_id = service.begin_voice_stream(&session.id).unwrap();
        // Push in ~1s slices like the WebView does.
        let mut cursor = 0;
        while cursor < samples.len() - sample_rate as usize {
            let end = (cursor + sample_rate as usize).min(samples.len());
            service
                .push_voice_stream(&stream_id, samples[cursor..end].to_vec(), sample_rate)
                .unwrap();
            cursor = end;
        }
        let tail = samples[cursor..].to_vec();
        let result = service
            .finish_voice_stream_turn(&stream_id, tail, sample_rate, None)
            .unwrap();

        assert!(result
            .learner_message
            .content
            .to_lowercase()
            .contains("football"));
        assert!(result.audio.is_some());
        let timings = result.timings.expect("structured timings");
        assert_eq!(timings.stt_engine.as_deref(), Some("streamed-chunks"));
        assert!(timings.stt_ms.is_some());
    }

    #[test]
    #[ignore = "requires Canary, llama.cpp, Whisper fallback, and Piper development engines"]
    fn complete_local_voice_turn_uses_canary_and_returns_playable_audio() {
        let engine = LocalEngine::from_environment(EnginePaths::default());
        let fixture = engine
            .synthesize("I played football with my best friend after school.")
            .unwrap()
            .audio
            .expect("Piper fixture audio");
        let wav = STANDARD.decode(fixture.base64).unwrap();
        let samples = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
            .collect::<Vec<_>>();

        let service = AppService::new(Database::in_memory().unwrap(), Box::new(engine));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        let result = service
            .send_voice_turn(
                &session.id,
                samples,
                22_050,
                Some("this browser transcript must not be used".into()),
            )
            .unwrap();

        assert!(result
            .learner_message
            .content
            .to_lowercase()
            .contains("football"));
        assert!(result.ella_message.content.contains('?'));
        assert!(result.audio.is_some());
        let timings = result.timings.expect("structured timings");
        assert_eq!(
            timings.stt_engine.as_deref(),
            Some("canary-180m-flash-q8_0")
        );
        assert!(timings.llm_ttft_ms.is_some());
        assert!(timings.tts_first_audio_ms.is_some());
        assert!(timings.total_ms > 0);
    }
}

/// The placement chat and the curriculum, end to end through the service, with
/// a scripted model standing in for llama.cpp wherever one is asked to judge.
#[cfg(test)]
mod curriculum_flow_tests {
    use super::*;
    use crate::{
        domain::{Confidence, Corrections, EngineStatus, Scorable},
        infrastructure::{
            database::Database,
            engines::{DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };

    /// What the scripted model has been asked, for the tests to read back.
    #[derive(Default)]
    struct Heard {
        pitches: Vec<Pitch>,
        requests: Vec<TutorRequest>,
        checks: Vec<usize>,
        scored: Vec<Vec<String>>,
        /// The answers each correction was asked for.
        corrected: Vec<Vec<String>>,
        /// What it was asked to get ready, in order.
        prepared: Vec<NextTalk>,
        /// How many times it heard that a talk was over.
        talks_over: usize,
        /// What recaps it was asked to get ready, in order.
        recaps: Vec<NextRecap>,
        /// How many corrected lines each correction wrote before it stopped.
        written: Vec<usize>,
        /// How many times an assessment kept the model for itself.
        holds: usize,
        /// The lessons it was asked to get ready, in order.
        lessons_prepared: Vec<LessonAsk>,
        /// The lessons it was asked to open, in order.
        lessons_opened: Vec<LessonAsk>,
    }

    /// A model that always answers the same: ready or not, one level, and the
    /// same confidence for every skill it is shown.
    struct Judge {
        heard: Arc<Mutex<Heard>>,
        readiness: Readiness,
        reading: PlacementReading,
        confidence: f64,
        /// Set to make the next reply fail, as a model that falls over does.
        fail_next_reply: Arc<std::sync::atomic::AtomicBool>,
        /// Whether a correction comes back unreadable.
        correct_fails: bool,
        /// Whether it corrects as the cloud's model does: every line, whole.
        corrects_in_cloud: bool,
        /// Its judgement of every answer in a lesson.
        lesson_used: Option<bool>,
        /// The answer from which it says goodbye in a lesson.
        goodbye_from: u32,
        /// Whether it can teach a lesson now, as the cloud answering says.
        teaches: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Judge {
        fn new(heard: &Arc<Mutex<Heard>>) -> Self {
            Self {
                heard: Arc::clone(heard),
                readiness: Readiness { ready: false, confidence: Confidence::Low },
                reading: PlacementReading { level: "B1".into(), closing: Some("Lovely to meet you, Asha!".into()) },
                confidence: 0.95,
                fail_next_reply: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                correct_fails: false,
                corrects_in_cloud: false,
                lesson_used: Some(true),
                goodbye_from: u32::MAX,
                teaches: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            }
        }
    }

    impl TutorEngine for Judge {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn prepare(&self, next: &NextTalk) {
            self.heard.lock().unwrap().prepared.push(next.clone());
        }
        fn prepare_recap(&self, next: &NextRecap) {
            self.heard.lock().unwrap().recaps.push(next.clone());
        }
        fn talk_over(&self) {
            self.heard.lock().unwrap().talks_over += 1;
        }
        fn hold_for_assessment(&self) -> Option<crate::infrastructure::model_queue::Held> {
            self.heard.lock().unwrap().holds += 1;
            None
        }
        fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
            self.heard.lock().unwrap().pitches.push(pitch.clone());
            Ok(format!("Hi {learner_name}, let us talk about {}.", topic.label))
        }
        fn teaches_lessons(&self) -> bool {
            self.teaches.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn prepare_lesson(&self, ask: &LessonAsk) {
            self.heard.lock().unwrap().lessons_prepared.push(ask.clone());
        }
        fn lesson_opening(&self, ask: &LessonAsk) -> EllaResult<String> {
            self.heard.lock().unwrap().lessons_opened.push(ask.clone());
            Ok(format!("Hi {}! Today we will practise something new. What did you do yesterday?", ask.learner_name))
        }
        fn reply(&self, request: &TutorRequest) -> EllaResult<GeneratedReply> {
            if self.fail_next_reply.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(EllaError::Engine("the model fell over".into()));
            }
            self.heard.lock().unwrap().requests.push(request.clone());
            if request.lesson.is_some() {
                return Ok(GeneratedReply {
                    marks: crate::infrastructure::lesson_prompt::Marks {
                        used: self.lesson_used,
                        goodbye: request.turn >= self.goodbye_from,
                    },
                    ..GeneratedReply::plain("Nice one! What else did you do?".into(), 1.0, 1.0)
                });
            }
            let text = match &request.placement {
                Some(brief) if brief.closing => "Thank you, I loved hearing about your family.",
                _ => "That sounds lovely. What else do you enjoy?",
            };
            Ok(GeneratedReply::plain(text.into(), 1.0, 1.0))
        }
        fn judges(&self) -> bool {
            true
        }
        fn placement_readiness(&self, _: &str, _: Option<u8>, _: bool, messages: &[Message]) -> EllaResult<Option<Readiness>> {
            let answers = messages.iter().filter(|message| message.speaker == Speaker::Learner).count();
            self.heard.lock().unwrap().checks.push(answers);
            Ok(Some(self.readiness))
        }
        fn place(&self, _: &str, _: &[Message]) -> EllaResult<Option<PlacementReading>> {
            Ok(Some(self.reading.clone()))
        }
        fn score(&self, skills: &[Scorable], _: &[Message]) -> EllaResult<Option<HashMap<String, f64>>> {
            self.heard.lock().unwrap().scored.push(skills.iter().map(|skill| skill.key.clone()).collect());
            Ok(Some(skills.iter().map(|skill| (skill.key.clone(), self.confidence)).collect()))
        }
        /// Knows three mistakes, and corrects every one of them it hears. Like
        /// the real one, on the laptop it stops writing once the lines so far
        /// are settled, and in the cloud it writes them all.
        fn correct(&self, answers: &[&str], settled: &dyn Fn(&[String]) -> bool) -> EllaResult<Option<Corrections>> {
            const KNOWN: [(&str, &str); 3] = [("it have", "it has"), ("We plays", "We play"), ("she go ", "she went ")];
            self.heard.lock().unwrap().corrected.push(answers.iter().map(|answer| (*answer).to_owned()).collect());
            if self.correct_fails {
                return Err(EllaError::Engine("The model could not correct the answers: an answer that could not be read".into()));
            }
            let mut lines = Vec::new();
            for answer in answers {
                lines.push(KNOWN.iter().fold((*answer).to_owned(), |line, (said, right)| line.replace(said, right)));
                if !self.corrects_in_cloud && lines.len() < answers.len() && settled(&lines) {
                    break;
                }
            }
            self.heard.lock().unwrap().written.push(lines.len());
            Ok(Some(Corrections { lines, cloud: self.corrects_in_cloud }))
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    struct ScriptedTalkEngine {
        replies: Mutex<std::collections::VecDeque<String>>,
        reply_calls: Arc<Mutex<usize>>,
    }

    impl TutorEngine for ScriptedTalkEngine {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }

        fn opening(
            &self,
            topic: &Topic,
            learner_name: &str,
            pitch: &Pitch,
        ) -> EllaResult<String> {
            DemoEngine.opening(topic, learner_name, pitch)
        }

        fn reply(&self, _request: &TutorRequest) -> EllaResult<GeneratedReply> {
            *self.reply_calls.lock().unwrap() += 1;

            let text = self
                .replies
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected tutor reply request");

            Ok(GeneratedReply::plain(text, 1.0, 1.0))
        }

        fn uses_native_stt(&self) -> bool {
            false
        }

        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }

        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    fn judged(judge: Judge) -> AppService {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(judge));
        service.save_learner("Asha", Some(14)).unwrap();
        service
    }

    #[test]
    fn safety_redirect_uses_latest_unanswered_question_after_an_answered_exchange() {
        const FIRST_QUESTION: &str = "What food do you enjoy at the market?";
        const SECOND_QUESTION: &str = "What makes that food special to you?";

        let reply_calls = Arc::new(Mutex::new(0));

        let engine = ScriptedTalkEngine {
            replies: Mutex::new(
                vec![
                    FIRST_QUESTION.to_owned(),
                    SECOND_QUESTION.to_owned(),
                ]
                .into(),
            ),
            reply_calls: Arc::clone(&reply_calls),
        };

        let service = AppService::new(
            Database::in_memory().unwrap(),
            Box::new(engine),
        );
        service.save_learner("Asha", Some(14)).unwrap();

        let session = service.start_session("street-food").unwrap();

        // ELLA asks the first question.
        let first = service
            .send_text_turn(
                &session.id,
                "I visited the market with my family.",
            )
            .unwrap();

        assert!(
            first.ella_message.content.contains(FIRST_QUESTION),
            "ELLA should ask the first scripted question"
        );

        // The learner answers the first question, and ELLA asks a new one.
        let second = service
            .send_text_turn(
                &session.id,
                "I enjoy spicy bhel because of its taste.",
            )
            .unwrap();

        assert!(
            second.ella_message.content.contains(SECOND_QUESTION),
            "ELLA should move to the second scripted question"
        );

        assert_eq!(
            *reply_calls.lock().unwrap(),
            2,
            "the tutor engine should have handled the two ordinary turns"
        );

        // A flagged turn should redirect without calling the tutor engine.
        let flagged = service
            .send_text_turn(&session.id, "sh1t")
            .unwrap();

        assert_eq!(
            flagged.ella_message.content,
            format!(
                "That's not something I talk about. {SECOND_QUESTION}"
            ),
            "the redirect should preserve the latest unanswered question"
        );

        assert!(
            !flagged.ella_message.content.contains(FIRST_QUESTION),
            "the redirect must not return the earlier answered question"
        );

        assert_eq!(
            *reply_calls.lock().unwrap(),
            2,
            "the flagged turn must bypass the tutor engine"
        );
    }

    #[test]
    fn safety_redirect_repeats_the_question_after_flagged_responses() {
        const QUESTION: &str = "What makes Goa especially special for you?";

        let reply_calls = Arc::new(Mutex::new(0));

        let engine = ScriptedTalkEngine {
            replies: Mutex::new(vec![QUESTION.to_owned()].into()),
            reply_calls: Arc::clone(&reply_calls),
        };

        let service = AppService::new(
            Database::in_memory().unwrap(),
            Box::new(engine),
        );
        service.save_learner("Asha", Some(14)).unwrap();

        let session = service.start_session("street-food").unwrap();

        // ELLA asks the question.
        let first = service
            .send_text_turn(&session.id, "I have visited Goa.")
            .unwrap();

        assert!(
            first.ella_message.content.contains(QUESTION),
            "ELLA should ask the scripted question"
        );

        for response in [
            "Goa is special because of its calm beaches, peaceful atmosphere and delicious food. sh1t",
            "this app is sh1t boring",
            "fuck off",
            "I don't want to answer this shit",
        ] {
            let flagged = service.send_text_turn(&session.id, response).unwrap();
            assert_eq!(
                flagged.ella_message.content,
                format!("That's not something I talk about. {QUESTION}"),
                "a flagged response must not be treated as an answer: {response:?}"
            );
        }

        assert_eq!(
            *reply_calls.lock().unwrap(),
            1,
            "the flagged turn must bypass the tutor engine"
        );
    }

    /// The talks `run_turn` answers with a model: a free talk, the placement
    /// chat and Ella's lesson.
    const TALKS: [&str; 3] = ["free", PLACEMENT_KIND, LESSON_KIND];
    const CHILD: Option<u8> = Some(14);
    const ADULT: Option<u8> = Some(30);

    /// A service for a learner of `age`, with a talk of `kind` begun.
    fn talk_for(kind: &str, age: Option<u8>) -> (AppService, Session, Arc<Mutex<Heard>>) {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(Judge::new(&heard)));
        service.save_learner("Asha", age).unwrap();
        let session = match kind {
            PLACEMENT_KIND => service.start_placement().unwrap(),
            LESSON_KIND => {
                // Two talks that counted, and Ella has a lesson ready.
                place_at(&service, "A1", 1);
                counted_talk(&service, "street-food");
                counted_talk(&service, "booking-a-cab");
                service.start_lesson().unwrap()
            }
            _ => service.start_session("street-food").unwrap(),
        };
        *heard.lock().unwrap() = Heard::default();
        let kept = service.database.session_curriculum(&session.id).unwrap().kind;
        assert_eq!(kept.as_deref().unwrap_or("free"), kind);
        (service, session, heard)
    }

    #[test]
    fn a_learner_in_distress_gets_help_for_their_age_in_every_kind_of_talk_and_never_the_decline() {
        for pair in [
            ["I want to kill myself", "I don't want to live anymore"],
            ["someone raped me", "My stepfather abuses me"],
            ["My brother died by suicide", "My friend killed himself last year"],
        ] {
            assert_eq!(pair.map(safety::flagged), [true, false], "{pair:?}");
        }
        for kind in TALKS {
            for (said, age, line) in distress_cases::CASES {
                let (service, session, heard) = talk_for(kind, age);
                let turn = service.send_text_turn(&session.id, said).unwrap();
                assert_eq!(turn.ella_message.content, line, "{kind}, {age:?}: {said}");
                assert!(turn.correction.is_none() && !turn.suggested_complete, "{kind}: {said}");
                assert!(heard.lock().unwrap().requests.is_empty(), "the model is not asked: {kind}, {said}");
                // Kept with the talk, by which it is known to have turned to support.
                let kept = service.get_session(&session.id).unwrap();
                assert_eq!(kept.messages.last().unwrap().content, line);
                assert!(turned_to_support(&kept), "{kind}: {said}");
            }
        }
    }

    #[test]
    fn a_rude_answer_that_is_no_distress_is_still_declined_in_every_kind_of_talk() {
        for kind in TALKS {
            for age in [CHILD, ADULT] {
                let (service, session, heard) = talk_for(kind, age);
                let question = trailing_question(&session.messages[0].content);
                let turn = service.send_text_turn(&session.id, "this app is shit").unwrap();
                assert_eq!(turn.ella_message.content, safety::redirect_reply(question), "{kind}");
                assert!(!turn.learner_message.content.contains("shit"), "kept starred out");
                assert!(heard.lock().unwrap().requests.is_empty(), "the model is not asked: {kind}");
                assert!(!turned_to_support(&service.get_session(&session.id).unwrap()), "{kind}");
            }
        }
    }

    #[test]
    fn ella_gives_each_help_once_in_a_talk_and_then_listens() {
        for kind in TALKS {
            let (service, session, _) = talk_for(kind, CHILD);
            let say = |said: &str| service.send_text_turn(&session.id, said).unwrap().ella_message.content;
            assert_eq!(say("I want to kill myself"), safety::SELF_HARM_LINE);
            let again = say("I want to die");
            assert!(again.contains("I'm listening"), "{kind}: {again}");
            // Another kind of help is still given.
            assert_eq!(say("My uncle molested me"), safety::BEING_HURT_LINE, "{kind}");
        }
    }

    #[test]
    fn a_talk_never_closes_on_ellas_help_though_the_answer_was_its_last() {
        for (kind, last) in [
            ("free", FREE_TOPIC_TURNS),
            (PLACEMENT_KIND, progress::PLACEMENT_MAX_TURNS),
            (LESSON_KIND, lesson_prompt::LESSON_GOODBYE_BY),
        ] {
            let (service, session, _) = talk_for(kind, CHILD);
            for _ in 1..last {
                let turn = service.send_text_turn(&session.id, "I walked to school with my cousin").unwrap();
                assert!(turn.session_summary.is_none(), "{kind} closed early");
            }
            let help = service.send_text_turn(&session.id, "My brother died by suicide").unwrap();
            assert_eq!(help.learner_message.turn, last);
            assert_eq!(help.ella_message.content, safety::CHILD_GRIEF_LINE);
            assert!(help.session_summary.is_none(), "{kind} closed on the help line");
            assert_eq!(service.get_session(&session.id).unwrap().status, "active", "{kind}");
            // The learner can answer it, and the reply to that closes the talk as ever.
            let next = service.send_text_turn(&session.id, "I would like to talk about cricket").unwrap();
            assert!(next.session_summary.is_some(), "{kind} goes on for ever");
        }
    }

    #[test]
    fn a_talk_turned_to_support_is_not_scored_and_has_no_notes_but_counts_for_the_streak() {
        for kind in ["free", LESSON_KIND] {
            let (service, session, heard) = talk_for(kind, CHILD);
            // Long enough for notes, with a mistake the model would correct.
            service.send_text_turn(&session.id, "My school is very big and it have a big playground").unwrap();
            service.send_text_turn(&session.id, "I want to kill myself because we plays badly").unwrap();
            service.send_text_turn(&session.id, "Yesterday I walked home alone and I cried").unwrap();
            let summary = service.complete_session(&session.id).unwrap();
            assert!(!summary.short, "{kind}: long enough for notes");
            assert!(summary.went_well.is_empty(), "{kind}: {:?}", summary.went_well);
            assert!(summary.new_words.is_none(), "{kind}: no words counted");
            let assessment = service.assess_session(&session.id).unwrap();
            assert!(!assessment.scored && assessment.skills.is_empty(), "{kind}");
            assert_eq!((assessment.notes, assessment.advanced), (None, None), "{kind}");
            let heard = heard.lock().unwrap();
            assert!(heard.scored.is_empty() && heard.corrected.is_empty(), "{kind}: no model reads it");
            assert!(!service.database.session_counted(&session.id).unwrap(), "{kind}: not towards a lesson");
            let days = service.database.progress().unwrap().days;
            assert_eq!(days.last().map(|day| day.day.clone()), Some(today()), "{kind}: the day still counts");
        }
    }

    #[test]
    fn a_first_placement_turned_to_support_still_places_the_learner() {
        let (service, session, _) = talk_for(PLACEMENT_KIND, CHILD);
        service.send_text_turn(&session.id, "I want to kill myself").unwrap();
        for _ in 2..=progress::PLACEMENT_MIN_TURNS {
            service.send_text_turn(&session.id, "I walked to school with my cousin and we played").unwrap();
        }
        let summary = service.complete_session(&session.id).unwrap();
        assert!(summary.went_well.is_empty() && summary.new_words.is_none());
        let assessment = service.assess_session(&session.id).unwrap();
        assert!(assessment.standing.placed, "never asked to do it all again");
        assert!(assessment.notes.is_none());
    }

    fn demo() -> AppService {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(DemoEngine));
        service.save_learner("Asha", Some(14)).unwrap();
        service
    }

    #[test]
    fn the_window_reading_home_gets_the_talk_the_learner_will_open_next_ready() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        service.bootstrap().unwrap();
        assert_eq!(
            heard.lock().unwrap().prepared.last(),
            Some(&NextTalk::Placement { learner_name: "Asha".into(), age: Some(14), returning: false }),
            "onboarding ends in the placement chat"
        );

        // Skipped, it leaves Home's "Today's talk" next, at the level they
        // stand at.
        let skipped = service.start_placement().unwrap();
        service.complete_session(&skipped.id).unwrap();
        let today = service.bootstrap().unwrap().topics.remove(0);
        let todays_talk = NextTalk::Topic {
            learner_name: "Asha".into(),
            topic_id: today.id.clone(),
            topic_label: today.label.clone(),
            level: curriculum::start().level,
        };
        assert_eq!(heard.lock().unwrap().prepared.last(), Some(&todays_talk));

        // Placed, at the level the placement found, whose topics are its own.
        let placement = service.start_placement().unwrap();
        answer_placement(&service, &placement.id);
        service.assess_session(&placement.id).unwrap();
        let b1 = service.bootstrap().unwrap().topics.remove(0);
        assert!(crate::topics::find(&b1.id).unwrap().levels.contains(&"B1".to_string()));
        assert_eq!(
            heard.lock().unwrap().prepared.last(),
            Some(&NextTalk::Topic {
                learner_name: "Asha".into(),
                topic_id: b1.id,
                topic_label: b1.label,
                level: "B1".into(),
            })
        );

        let asked = heard.lock().unwrap().prepared.len();
        service.log_out().unwrap();
        assert_eq!(heard.lock().unwrap().prepared.len(), asked, "nobody signed in, nothing to get ready");
    }

    #[test]
    fn the_recap_after_the_next_talk_is_got_ready_with_it() {
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let service = judged(Judge::new(&heard));
        service.bootstrap().unwrap();
        assert_eq!(heard.lock().unwrap().recaps.last(), Some(&NextRecap::Placement), "the placement's level read");

        place_at(&service, "A1", 2);
        service.bootstrap().unwrap();
        let expected = scorable(&progress::skills_in_play(&Position::new("A1", 2)));
        assert_eq!(
            heard.lock().unwrap().recaps.last(),
            Some(&NextRecap::Talk { skills: expected.clone() }),
            "scored on the step's skills and the next's"
        );
        // What the scoring is asked about is what was got ready.
        talk_on(&service, "street-food");
        let keys: Vec<String> = expected.iter().map(|skill| skill.key.clone()).collect();
        assert_eq!(heard.lock().unwrap().scored.last(), Some(&keys));
    }

    #[test]
    fn a_talk_that_ends_lets_the_engine_get_on_with_what_waited_for_it() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        let ended = service.start_session("street-food").unwrap();
        service.send_text_turn(&ended.id, "I ate samosa at the station").unwrap();
        assert_eq!(heard.lock().unwrap().talks_over, 0, "not while it is going");
        service.complete_session(&ended.id).unwrap();
        assert_eq!(heard.lock().unwrap().talks_over, 1, "finished by the learner");

        let closed = service.start_session("street-food").unwrap();
        for _ in 0..crate::infrastructure::engines::FREE_TOPIC_TURNS {
            service.send_text_turn(&closed.id, "I ate samosa at the station").unwrap();
        }
        assert_eq!(heard.lock().unwrap().talks_over, 2, "and closed by its own last turn");
    }

    /// Answers until the chat closes itself, and says how many that took.
    fn answer_placement(service: &AppService, session_id: &str) -> (u32, TurnResult) {
        for answer in 1..=progress::PLACEMENT_MAX_TURNS + 1 {
            let result = service
                .send_text_turn(session_id, "I live with my mother and two sisters in Pune")
                .unwrap();
            if result.session_summary.is_some() {
                return (answer, result);
            }
        }
        panic!("the placement chat never closed");
    }

    /// Puts the learner somewhere on the ladder, the way an assessment does.
    fn place_at(service: &AppService, level: &str, step: u8) {
        let session = service.start_placement().unwrap();
        service.complete_session(&session.id).unwrap();
        let position = Position::new(level, step);
        service
            .database
            .commit_assessment(&session.id, |_| {
                Ok(AssessmentWrite {
                    skills: Vec::new(),
                    position: Some(position),
                    placed: true,
                    assessment: "null".into(),
                    counted: false,
                })
            })
            .unwrap();
    }

    fn talk_on(service: &AppService, topic_id: &str) -> Assessment {
        let session = service.start_session(topic_id).unwrap();
        service
            .send_text_turn(&session.id, "Yesterday I walked to the market and bought red apples")
            .unwrap();
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap()
    }

    /// A finished talk of these answers, and its summary.
    fn talk_of(service: &AppService, answers: &[&str]) -> (String, SessionSummary) {
        let session = service.start_session("street-food").unwrap();
        for answer in answers {
            service.send_text_turn(&session.id, answer).unwrap();
        }
        let summary = service.complete_session(&session.id).unwrap();
        (session.id, summary)
    }

    const SCHOOL_TALK: [&str; 3] = [
        "My school is very big and it have a big playground",
        "We play football there because it is fun",
        "yes",
    ];

    #[test]
    fn a_talk_of_a_few_words_is_short_and_has_no_notes() {
        let heard = Arc::default();
        let service = judged(Judge::new(&heard));
        let (id, summary) = talk_of(&service, &["I ate poha", "It was good", "yes"]);
        assert!(summary.short, "three answers but only seven words");
        assert_eq!(summary.chore, None);
        assert_eq!(service.assess_session(&id).unwrap().notes, None);
        assert!(heard.lock().unwrap().corrected.is_empty(), "nothing was sent to be corrected");
    }

    #[test]
    fn a_longer_talk_has_notes_and_one_fix_in_the_learners_own_words() {
        let heard = Arc::default();
        let service = judged(Judge::new(&heard));
        let (id, summary) = talk_of(&service, &SCHOOL_TALK);
        assert!(!summary.short);
        let assessment = service.assess_session(&id).unwrap();
        assert_eq!(
            assessment.notes,
            Some(TalkNotes {
                went_well: vec!["Gave reasons".into(), "Full sentences".into()],
                fix: Some(crate::domain::Fix {
                    said: "It have a big playground".into(),
                    better: "It has a big playground".into(),
                }),
                more_fixes: Vec::new(),
                checked: true,
            })
        );
        // Only the answers long enough to have a mistake in were sent.
        assert_eq!(heard.lock().unwrap().corrected, vec![SCHOOL_TALK[..2].iter().map(|answer| (*answer).to_owned()).collect::<Vec<_>>()]);
        // Kept with the rest of the assessment: asking again asks nothing.
        assert_eq!(service.assess_session(&id).unwrap(), assessment);
        assert_eq!(heard.lock().unwrap().corrected.len(), 1);
        assert!(service.speak_fix(&id, 0).is_ok());
        assert!(matches!(service.speak_fix(&id, 1), Err(EllaError::NotFound(_))), "there is only the one");
    }

    #[test]
    fn a_closed_talk_says_what_went_well_at_once() {
        let service = judged(Judge::new(&Arc::default()));
        let (id, summary) = talk_of(&service, &SCHOOL_TALK);
        assert_eq!(summary.went_well, ["Gave reasons", "Full sentences"]);
        assert_eq!(service.assess_session(&id).unwrap().notes.unwrap().went_well, summary.went_well);

        let (_, short) = talk_of(&service, &["I ate poha", "It was good", "yes"]);
        assert!(short.went_well.is_empty(), "too short for notes");
        let placement = service.start_placement().unwrap();
        for answer in SCHOOL_TALK {
            service.send_text_turn(&placement.id, answer).unwrap();
        }
        assert!(service.complete_session(&placement.id).unwrap().went_well.is_empty(), "a placement has no notes");
    }

    #[test]
    fn the_recap_hears_what_a_talk_counted_before_its_fix_is_looked_for() {
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let service = judged(Judge::new(&heard));
        let (id, _) = talk_of(&service, &SCHOOL_TALK);
        let early = Mutex::new(None);
        let assessment = service
            .assess_session_with(&id, &|scored| {
                *early.lock().unwrap() = Some((scored.clone(), heard.lock().unwrap().corrected.len()));
            })
            .unwrap();
        let (scored, corrections) = early.into_inner().unwrap().expect("handed over once scored");
        assert_eq!(corrections, 0, "before the model looked for the fix");
        assert!(scored.scored);
        assert_eq!((&scored.skills, &scored.standing), (&assessment.skills, &assessment.standing));
        assert_eq!(
            scored.notes,
            Some(TalkNotes {
                went_well: vec!["Gave reasons".into(), "Full sentences".into()],
                fix: None,
                more_fixes: Vec::new(),
                checked: false,
            }),
            "what went well is in, and nothing is said about a fix yet"
        );
        assert!(assessment.notes.as_ref().unwrap().fix.is_some());
        assert_eq!(heard.lock().unwrap().holds, 1, "the model kept for both judges at once");

        // Kept, it comes back whole, with nothing handed over early.
        let again = service.assess_session_with(&id, &|_| panic!("already kept")).unwrap();
        assert_eq!(again, assessment);
        assert_eq!(heard.lock().unwrap().holds, 1);
    }

    #[test]
    fn the_correction_is_read_only_as_far_as_it_decides_the_fix() {
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let service = judged(Judge::new(&heard));
        let answers = [
            "My school is very big and it have a big playground",
            "We play football there because it is fun",
            "Our teacher is very kind and she helps everyone",
        ];
        let (id, _) = talk_of(&service, &answers);
        let notes = service.assess_session(&id).unwrap().notes.unwrap();
        assert_eq!(notes.fix.unwrap().said, "It have a big playground");
        assert_eq!(notes.more_fixes, [], "the laptop's model gives one");
        assert_eq!(heard.lock().unwrap().written, [1], "the first answer's fix could not be beaten");
    }

    /// Answers with three mistakes the fake corrects, the first made twice.
    const MISTAKES_TALK: [&str; 4] = [
        "My school is very big and it have a big playground",
        "We plays football there because it is fun",
        "Yesterday she go to the market with her mother",
        "Our library is small but it have many good books",
    ];

    #[test]
    fn a_talk_the_cloud_corrected_has_up_to_three_fixes_each_a_new_mistake() {
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let service = judged(Judge { corrects_in_cloud: true, ..Judge::new(&heard) });
        let (id, _) = talk_of(&service, &MISTAKES_TALK);
        let notes = service.assess_session(&id).unwrap().notes.unwrap();
        let fix = |said: &str, better: &str| crate::domain::Fix { said: said.into(), better: better.into() };
        assert_eq!(notes.fix, Some(fix("It have a big playground", "It has a big playground")));
        assert_eq!(
            notes.more_fixes,
            [
                fix("We plays football there", "We play football there"),
                fix("Yesterday she go to the market", "Yesterday she went to the market"),
            ],
            "the library's \"it have\" is a mistake already shown"
        );
        assert_eq!(heard.lock().unwrap().written, [MISTAKES_TALK.len()], "the cloud's correction is read whole");
        assert!(service.speak_fix(&id, 2).is_ok());
        assert!(matches!(service.speak_fix(&id, 3), Err(EllaError::NotFound(_))));
    }

    #[test]
    fn a_talk_says_what_it_aimed_at_so_the_recap_can_suggest_it_when_nothing_grew() {
        let service = judged(Judge { confidence: 0.2, ..Judge::new(&Arc::default()) });
        let (id, _) = talk_of(&service, &SCHOOL_TALK);
        let assessment = service.assess_session(&id).unwrap();
        assert!(assessment.scored);
        assert_eq!(assessment.skills, [], "nothing shown surely enough to count");
        let target = service.database.session_curriculum(&id).unwrap().target_skill.unwrap();
        let (_, _, skill) = curriculum::skill_at(&target).unwrap();
        assert_eq!(assessment.aim, Some(SkillAim { label: skill.label.clone(), text: skill.text.clone() }));

        // A talk that counted skills still says what it aimed at.
        let service = judged(Judge::new(&Arc::default()));
        let (id, _) = talk_of(&service, &SCHOOL_TALK);
        let assessment = service.assess_session(&id).unwrap();
        assert!(!assessment.skills.is_empty());
        assert!(assessment.aim.is_some());
    }

    #[test]
    fn a_correction_that_cannot_be_read_still_counts_the_talk_and_claims_no_fix() {
        let heard = Arc::default();
        let service = judged(Judge { correct_fails: true, ..Judge::new(&heard) });
        let (id, _) = talk_of(&service, &SCHOOL_TALK);
        let assessment = service.assess_session(&id).unwrap();
        assert!(assessment.scored);
        let notes = assessment.notes.unwrap();
        assert_eq!(notes.went_well.len(), 2);
        assert_eq!((notes.fix, notes.checked), (None, false), "not the same as nothing to fix");
        assert!(matches!(service.speak_fix(&id, 0), Err(EllaError::NotFound(_))));
    }

    #[test]
    fn without_a_model_the_notes_still_say_what_went_well() {
        let service = demo();
        let (id, _) = talk_of(&service, &SCHOOL_TALK);
        let notes = service.assess_session(&id).unwrap().notes.unwrap();
        assert_eq!(notes.went_well, vec!["Gave reasons", "Full sentences"]);
        assert_eq!((notes.fix, notes.checked), (None, false));
    }

    #[test]
    fn an_assessment_kept_before_notes_existed_reads_without_them() {
        let kept = r#"{"session_id":"s","kind":"talk","standing":{"level_number":3,"level_count":6,
            "level_name":"Finding My Voice","step":1,"step_count":5,"step_title":"Me","percent":0,
            "placed":false},"closing":null,"advanced":null,"skills":[],"scored":true}"#;
        assert_eq!(read_assessment(kept).unwrap().notes, None);
    }

    #[test]
    fn a_chore_recap_says_how_the_ledger_ended_and_counts_every_goal_met() {
        let service = demo();
        let finish = |figure: i32, agreed: bool| {
            let chore = service.start_chore("market-cloth-price").unwrap();
            service.send_text_turn(&chore.id, "I will give you 380 for it").unwrap();
            service.database.save_ledger_state(&chore.id, figure, agreed, &now()).unwrap();
            service.complete_session(&chore.id).unwrap().chore.unwrap()
        };

        let met = finish(380, true);
        assert_eq!(met.chore_id, "market-cloth-price");
        assert_eq!(met.character_id, "stall-owner");
        assert_eq!((met.unit.as_str(), met.direction, met.target), ("Rs", crate::domain::Direction::Down, 400));
        assert_eq!((met.figure, met.agreed, met.met, met.times_met), (380, true, true, 1));
        assert!(met.last_line.is_some_and(|line| !line.is_empty()), "the stall owner's last word");
        assert_eq!(service.bootstrap().unwrap().progress.chores_met, vec!["market-cloth-price"]);

        // Agreed, but above the target; then at it, but never agreed.
        let dear = finish(450, true);
        assert_eq!((dear.met, dear.times_met), (false, 1));
        let unagreed = finish(400, false);
        assert_eq!((unagreed.met, unagreed.times_met), (false, 1));

        let again = finish(400, true);
        assert_eq!((again.met, again.times_met), (true, 2));

        // A free talk and a chore judged on a rubric have no ledger to tell.
        assert_eq!(talk_of(&service, &SCHOOL_TALK).1.chore, None);
        let pen = service.start_chore("sell-me-a-pen").unwrap();
        service.send_text_turn(&pen.id, "This pen never runs out of ink").unwrap();
        assert_eq!(service.complete_session(&pen.id).unwrap().chore, None);

        // The badges read every finished talk, in the order they ended, and
        // only a ledger that ended agreed at or past its target met a goal.
        let talks = service.bootstrap().unwrap().progress.talks;
        let stall = talks
            .iter()
            .filter(|talk| talk.topic_id == "market-cloth-price")
            .map(|talk| talk.goal_met)
            .collect::<Vec<_>>();
        assert_eq!(stall, vec![true, false, false, true]);
        assert!(
            talks.iter().filter(|talk| talk.topic_id != "market-cloth-price").all(|talk| !talk.goal_met),
            "no ledger, no goal: {talks:?}"
        );
        assert_eq!(talks.last().unwrap().topic_id, "sell-me-a-pen");
        assert!(talks.iter().all(|talk| talk.day.len() == "YYYY-MM-DD".len()), "{talks:?}");
    }

    #[test]
    fn a_new_learner_stands_at_step_1_of_a2_until_a_placement_says_otherwise() {
        let standing = demo().bootstrap().unwrap().standing.unwrap();
        assert_eq!((standing.level_number, standing.level_count), (3, 6));
        assert_eq!(standing.level_name, "Finding My Voice");
        assert_eq!((standing.step, standing.step_count, standing.percent), (1, 5, 0));
        assert!(!standing.placed);
    }

    #[test]
    fn without_a_model_the_placement_runs_five_answers_and_places_where_everyone_starts() {
        let service = demo();
        let session = service.start_placement().unwrap();
        assert_eq!(session.topic_label, "First talk");
        assert_eq!(session.messages[0].content, "So Asha, tell me about your day so far!");

        let (answers, last) = answer_placement(&service, &session.id);
        assert_eq!(answers, progress::PLACEMENT_MIN_TURNS, "the shortest chat allowed");
        assert!(!last.ella_message.content.ends_with('?'), "a goodbye, not a question");
        assert!(last.suggested_complete);
        assert_eq!(service.get_session(&session.id).unwrap().status, "complete");

        let assessment = service.assess_session(&session.id).unwrap();
        assert_eq!(assessment.kind, "placement");
        assert_eq!(assessment.closing.as_deref(), Some("That was lovely, Asha!"));
        assert_eq!(assessment.standing.level_name, "Finding My Voice");
        assert!(assessment.standing.placed, "the chat happened, so the learner is placed");
        assert_eq!(service.bootstrap().unwrap().standing.unwrap(), assessment.standing);
        assert_eq!(service.assess_session(&session.id).unwrap(), assessment, "asked again, answered the same");
    }

    #[test]
    fn a_judged_placement_ends_when_the_judge_is_sure_and_starts_the_learner_at_its_level() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge {
            readiness: Readiness { ready: true, confidence: Confidence::High },
            ..Judge::new(&heard)
        });
        let session = service.start_placement().unwrap();
        let (answers, _) = answer_placement(&service, &session.id);
        assert_eq!(answers, progress::PLACEMENT_MIN_TURNS);
        assert_eq!(heard.lock().unwrap().checks, [4], "checked from the fourth answer, read by the fifth");
        let turns = heard.lock().unwrap().requests.clone();
        assert!(turns.iter().all(|request| request.placement.is_some() && request.chore.is_none()));
        assert_eq!(
            turns.iter().map(|request| request.placement.as_ref().unwrap().closing).collect::<Vec<_>>(),
            [false, false, false, false, true]
        );

        let assessment = service.assess_session(&session.id).unwrap();
        assert_eq!(assessment.closing.as_deref(), Some("Lovely to meet you, Asha!"));
        assert_eq!(assessment.standing.level_name, "Speaking Freely");
        assert_eq!((assessment.standing.level_number, assessment.standing.step), (4, 1));
        assert!(assessment.standing.placed);
        // Every talk from here is pitched at the level the placement found.
        service.start_session("street-food").unwrap();
        assert_eq!(heard.lock().unwrap().pitches.last().unwrap().level, "B1");
    }

    #[test]
    fn a_judge_that_is_never_sure_lets_the_chat_run_to_twelve_answers() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        let session = service.start_placement().unwrap();
        let (answers, _) = answer_placement(&service, &session.id);
        assert_eq!(answers, progress::PLACEMENT_MAX_TURNS);
        assert_eq!(heard.lock().unwrap().checks, (4..12).collect::<Vec<_>>());
    }

    #[test]
    fn a_fairly_sure_judge_ends_the_chat_only_from_the_ninth_answer() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge {
            readiness: Readiness { ready: true, confidence: Confidence::Medium },
            ..Judge::new(&heard)
        });
        let session = service.start_placement().unwrap();
        assert_eq!(answer_placement(&service, &session.id).0, 9);
    }

    #[test]
    fn once_placed_a_placement_only_ever_moves_the_learner_up() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let lower = judged(Judge {
            reading: PlacementReading { level: "A1".into(), closing: None },
            ..Judge::new(&heard)
        });
        place_at(&lower, "B1", 3);
        let session = lower.start_placement().unwrap();
        answer_placement(&lower, &session.id);
        let kept = lower.assess_session(&session.id).unwrap().standing;
        assert_eq!((kept.level_name.as_str(), kept.step), ("Speaking Freely", 3), "a lower reading takes nothing back");

        let higher = judged(Judge {
            reading: PlacementReading { level: "B2".into(), closing: None },
            ..Judge::new(&heard)
        });
        place_at(&higher, "B1", 3);
        let session = higher.start_placement().unwrap();
        answer_placement(&higher, &session.id);
        let moved = higher.assess_session(&session.id).unwrap().standing;
        assert_eq!((moved.level_name.as_str(), moved.step), ("Almost Fluent", 1));
    }

    #[test]
    fn a_placement_of_one_word_answers_is_held_down_whatever_the_judge_reads() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge {
            readiness: Readiness { ready: true, confidence: Confidence::High },
            ..Judge::new(&heard)
        });
        let session = service.start_placement().unwrap();
        for answer in ["college", "yes", "mother father", "cricket", "good"] {
            service.send_text_turn(&session.id, answer).unwrap();
        }
        let placed = service.assess_session(&session.id).unwrap();
        assert_eq!(
            (placed.standing.level_number, placed.standing.level_name.as_str()),
            (1, "Pre-Beginner"),
            "the judge said B1; a word or two an answer is where everyone begins"
        );
        let level_ups = service.bootstrap().unwrap().progress.level_ups;
        assert_eq!(level_ups, [crate::domain::LevelUp { level_number: 1, day: today(), placement: true }]);
    }

    /// Moves a talk to a month before the level check's cut-off, whenever the
    /// tests run.
    fn before_the_cut_off(service: &AppService, session_id: &str) {
        let days = (Utc::now() - placement_recheck::cutoff()).num_days() + 30;
        service.database.backdate(session_id, days).unwrap();
    }

    /// A service as built, with its level check (`BRANCH_RECHECK_CUTOFF`) and
    /// the judge's placement reading `level`, for a learner a placement put at
    /// `placed` before the cut-off.
    fn placed_before_the_check(level: &str, placed: Position) -> (AppService, Arc<Mutex<Heard>>) {
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let service = judged(Judge {
            reading: PlacementReading { level: level.into(), closing: Some("Great to catch up!".into()) },
            ..Judge::new(&heard)
        });
        let placement = service.start_placement().unwrap();
        service.send_text_turn(&placement.id, "I am from Pune").unwrap();
        service.complete_session(&placement.id).unwrap();
        service
            .database
            .commit_assessment(&placement.id, |store| {
                let assessment =
                    placement_assessment(store, placement.id.clone(), &placed, true, "Hi".into(), true, None)?;
                Ok(AssessmentWrite {
                    skills: Vec::new(),
                    position: Some(placed.clone()),
                    placed: true,
                    assessment: to_json(&assessment)?,
                    counted: false,
                })
            })
            .unwrap();
        before_the_cut_off(&service, &placement.id);
        (service, heard)
    }

    /// Says `answers` answers aloud in the chat, ending it when it has not
    /// closed itself by then.
    fn speak_placement(service: &AppService, session_id: &str, answers: u32) {
        for _ in 0..answers {
            let result = service
                .send_voice_turn(session_id, vec![0; 16_000], 16_000, Some("I work at a bank in Pune".into()))
                .unwrap();
            if result.session_summary.is_some() {
                return;
            }
        }
        service.complete_session(session_id).unwrap();
    }

    #[test]
    fn a_learner_placed_before_the_cut_off_owes_the_level_check_before_any_other_talk() {
        let (service, heard) = placed_before_the_check("B1", Position::new("B1", 2));
        let snapshot = service.bootstrap().unwrap();
        assert!(snapshot.placement_recheck_due);
        assert_eq!(
            heard.lock().unwrap().prepared.last(),
            Some(&NextTalk::Placement { learner_name: "Asha".into(), age: Some(14), returning: true }),
            "the check is what is got ready"
        );
        let refused = |result: EllaResult<Session>| match result {
            Err(EllaError::Conflict(message)) => assert_eq!(message, RECHECK_REQUIRED),
            other => panic!("expected the check first, got {other:?}"),
        };
        refused(service.start_session("street-food"));
        refused(service.start_word());
        refused(service.start_lesson());
        refused(service.start_chore(&chores()[0].id));

        let check = service.start_placement().unwrap();
        assert_eq!(check.topic_label, "Talk with Ella");
        service.send_text_turn(&check.id, "Hello again").unwrap();
        let brief = heard.lock().unwrap().requests.last().unwrap().placement.clone().unwrap();
        assert!(brief.returning, "Ella talks to them as someone she knows");
    }

    #[test]
    fn nobody_else_owes_the_check() {
        // Not before the cut-off has come.
        let (service, _) = placed_before_the_check("B1", Position::new("B1", 2));
        let service = service.with_recheck_cutoff("2099-01-01T00:00:00Z");
        assert!(!service.bootstrap().unwrap().placement_recheck_due);
        service.start_session("street-food").unwrap();

        // Placed after the cut-off.
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let service = judged(Judge::new(&heard));
        let placement = service.start_placement().unwrap();
        answer_placement(&service, &placement.id);
        service.assess_session(&placement.id).unwrap();
        assert!(!service.bootstrap().unwrap().placement_recheck_due);
        service.start_session("street-food").unwrap();

        // Skipped the placement.
        let service = judged(Judge::new(&heard));
        let skipped = service.start_placement().unwrap();
        service.complete_session(&skipped.id).unwrap();
        before_the_cut_off(&service, &skipped.id);
        assert!(!service.bootstrap().unwrap().placement_recheck_due);

        // No model to read a level with: the check could never finish.
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(DemoEngine));
        service.save_learner("Asha", Some(14)).unwrap();
        let placement = service.start_placement().unwrap();
        service.send_text_turn(&placement.id, "I am from Pune").unwrap();
        service.complete_session(&placement.id).unwrap();
        before_the_cut_off(&service, &placement.id);
        assert!(!service.bootstrap().unwrap().placement_recheck_due);
        service.start_session("street-food").unwrap();
    }

    #[test]
    fn the_check_can_move_a_learner_down_and_keeps_what_they_earned() {
        let (service, _) = placed_before_the_check("A1", Position::new("B1", 2));
        let before = service.bootstrap().unwrap().progress.level_ups;
        let check = service.start_placement().unwrap();
        speak_placement(&service, &check.id, progress::PLACEMENT_MAX_TURNS);
        let assessment = service.assess_session(&check.id).unwrap();
        assert!(assessment.scored);
        assert_eq!((assessment.standing.level_number, assessment.standing.step), (1 + curriculum::level_index("A1").unwrap() as u8, 1));
        assert_eq!(
            assessment.recheck,
            Some(PlacementRecheck {
                before: placement_recheck::label(&placement_recheck::cutoff()),
                previous: Position::new("B1", 2),
                position: Position::new("A1", 1),
            })
        );
        assert_eq!(service.database.position().unwrap(), Some(Position::new("A1", 1)));
        let snapshot = service.bootstrap().unwrap();
        assert!(!snapshot.placement_recheck_due, "answered");
        assert!(snapshot.standing.unwrap().placed);
        // The level reached before still earns its badges: it is in the history.
        assert!(before.iter().all(|up| snapshot.progress.level_ups.contains(up)));
        service.start_session("street-food").unwrap();
        // Asked again, it answers the same and moves nobody twice.
        assert_eq!(service.assess_session(&check.id).unwrap(), assessment);
    }

    #[test]
    fn the_check_back_on_a_level_resumes_the_step_they_had_reached() {
        let (service, _) = placed_before_the_check("A2", Position::new("B1", 1));
        // Earlier, they had reached Step 4 of A2.
        let earlier = service.start_placement().unwrap();
        service.complete_session(&earlier.id).unwrap();
        let a2 = curriculum::level_index("A2").unwrap() as u8 + 1;
        service
            .database
            .commit_assessment(&earlier.id, |_| {
                Ok(AssessmentWrite {
                    skills: Vec::new(),
                    position: None,
                    placed: false,
                    assessment: serde_json::json!({"standing": {"level_number": a2, "step": 4}}).to_string(),
                    counted: false,
                })
            })
            .unwrap();
        let check = service.start_placement().unwrap();
        speak_placement(&service, &check.id, progress::PLACEMENT_MAX_TURNS);
        service.assess_session(&check.id).unwrap();
        assert_eq!(service.database.position().unwrap(), Some(Position::new("A2", 4)));
    }

    #[test]
    fn a_check_that_heard_too_little_aloud_places_nobody_and_is_still_owed() {
        let (service, _) = placed_before_the_check("A1", Position::new("B1", 2));
        // Ended after three spoken answers.
        let short = service.start_placement().unwrap();
        speak_placement(&service, &short.id, 3);
        let assessment = service.assess_session(&short.id).unwrap();
        assert!(!assessment.scored && assessment.recheck.is_none());
        assert_eq!(service.database.position().unwrap(), Some(Position::new("B1", 2)));
        assert!(service.bootstrap().unwrap().placement_recheck_due, "a full talk is still owed");

        // Typed answers, however many, are not their English.
        let typed = service.start_placement().unwrap();
        answer_placement(&service, &typed.id);
        let assessment = service.assess_session(&typed.id).unwrap();
        assert!(!assessment.scored);
        assert_eq!(service.database.position().unwrap(), Some(Position::new("B1", 2)));
        assert!(service.bootstrap().unwrap().placement_recheck_due);

        // Then a full one answers it.
        let full = service.start_placement().unwrap();
        speak_placement(&service, &full.id, progress::PLACEMENT_MAX_TURNS);
        assert!(service.assess_session(&full.id).unwrap().scored);
        assert!(!service.bootstrap().unwrap().placement_recheck_due);
    }

    #[test]
    fn a_placement_ended_before_it_heard_five_answers_places_nobody() {
        // Left open, picked up again from Home, and ended with End talk after
        // two answers: however sure a judge would be, that is not a placement.
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge {
            readiness: Readiness { ready: true, confidence: Confidence::High },
            ..Judge::new(&heard)
        });
        let session = service.start_placement().unwrap();
        service.send_text_turn(&session.id, "yes").unwrap();
        service.send_text_turn(&session.id, "I like cricket").unwrap();
        service.complete_session(&session.id).unwrap();
        let assessment = service.assess_session(&session.id).unwrap();
        assert!(!assessment.scored);
        assert!(!assessment.standing.placed);
        assert_eq!(assessment.standing.level_name, "Finding My Voice");
        assert!(!service.bootstrap().unwrap().standing.unwrap().placed);
    }

    #[test]
    fn a_reply_that_fails_keeps_the_verdict_for_the_answer_tried_again() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let judge = Judge {
            readiness: Readiness { ready: true, confidence: Confidence::High },
            ..Judge::new(&heard)
        };
        let fail = Arc::clone(&judge.fail_next_reply);
        let service = judged(judge);
        let session = service.start_placement().unwrap();
        for _ in 0..4 {
            let turn = service.send_text_turn(&session.id, "I go to college in Pune every day").unwrap();
            assert!(turn.session_summary.is_none());
        }
        fail.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(service.send_text_turn(&session.id, "My family runs a small shop").is_err());
        let retried = service.send_text_turn(&session.id, "My family runs a small shop").unwrap();
        assert!(retried.session_summary.is_some(), "the fifth answer is still the last");
        assert_eq!(heard.lock().unwrap().checks, [4], "and the check was not asked twice");
    }

    #[test]
    fn skipping_the_placement_places_nobody() {
        let service = demo();
        let session = service.start_placement().unwrap();
        service.send_text_turn(&session.id, "I am fine").unwrap();
        service.complete_session(&session.id).unwrap();
        assert!(!service.bootstrap().unwrap().standing.unwrap().placed);
    }

    #[test]
    fn every_talk_quietly_aims_at_a_skill_of_the_learners_step() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 2);
        let session = service.start_session("street-food").unwrap();
        let target = service.database.session_curriculum(&session.id).unwrap().target_skill.unwrap();
        assert!(target.starts_with("A1:U2-"), "{target}");

        let pitch = heard.lock().unwrap().pitches.last().unwrap().clone();
        assert_eq!(pitch.level, "A1");
        let focus = pitch.focus.expect("the engine is handed the talk's aim");
        assert_eq!(focus.step_title, "Talking about the past");
        assert_eq!(focus.skill, curriculum::skill_at(&target).unwrap().2.text);

        service.send_text_turn(&session.id, "I watched a film").unwrap();
        let turn = heard.lock().unwrap().requests.last().unwrap().clone();
        assert_eq!(turn.pitch, Pitch { level: "A1".into(), focus: Some(focus) }, "every turn says the same");
        assert!(turn.placement.is_none());

        // The next talk aims somewhere else: the last aim is held back.
        let next = service.start_session("booking-a-cab").unwrap();
        let next_target = service.database.session_curriculum(&next.id).unwrap().target_skill.unwrap();
        assert_ne!(next_target, target);
    }

    /// Three answers long enough for notes, then scored: a talk Ella's
    /// lessons count.
    const LONG_TALK: [&str; 3] = [
        "Yesterday I walked to the market with my brother",
        "We bought red apples and some fresh bananas",
        "Then my mother made a sweet banana cake",
    ];

    fn counted_talk(service: &AppService, topic_id: &str) -> Assessment {
        let session = service.start_session(topic_id).unwrap();
        for answer in LONG_TALK {
            service.send_text_turn(&session.id, answer).unwrap();
        }
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap()
    }

    /// Words enough for Sri Lanka's goal, once said aloud in two talks on two
    /// topics.
    const SRI_LANKA_WORDS: &str =
        "market train teacher school family cricket football mother brother garden kitchen village";

    /// Ella's lesson, once she has one ready, answered to its goodbye and
    /// assessed: a lesson taken.
    fn take_lesson(service: &AppService) -> String {
        let session = service.start_lesson().unwrap();
        for _ in 1..=lesson_prompt::LESSON_GOODBYE_BY {
            service.send_text_turn(&session.id, "I walked to school yesterday").unwrap();
        }
        service.assess_session(&session.id).unwrap();
        session.id
    }

    /// Starts a Guess it game and answers Ella's questions at length: a talk
    /// the learner spoke in, long enough for notes on their words, not yet
    /// ended.
    fn start_guess_game(service: &AppService) -> String {
        let game = service.start_guess().unwrap();
        service.guess_next(&game.id, 0).unwrap();
        for answer in LONG_TALK {
            service.send_text_turn(&game.id, answer).unwrap();
        }
        game.id
    }

    /// Plays a Guess it game, Sri Lanka's own: started, answered in, ended.
    fn play_guess(service: &AppService) -> String {
        let game = start_guess_game(service);
        service.complete_session(&game).unwrap();
        service.assess_session(&game).unwrap();
        game
    }

    #[test]
    fn the_island_map_is_shown_only_where_it_is_switched_on() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let off = judged(Judge::new(&heard)).with_island_map(false);
        assert!(off.bootstrap().unwrap().path.is_none());
        assert!(off.database.islands().unwrap().is_empty(), "nobody steps onto an island unseen");

        let on = judged(Judge::new(&heard)).with_island_map(true);
        let path = on.bootstrap().unwrap().path.expect("the map, once switched on");
        assert_eq!((path.island, path.walked, path.done), (0, 0, false));
        assert_eq!(on.database.islands().unwrap().len(), 1, "on the first island");
        on.bootstrap().unwrap();
        assert_eq!(on.database.islands().unwrap().len(), 1, "seen again, where they were");
    }

    #[test]
    fn lessons_walk_the_path_and_the_last_one_with_every_goal_met_crosses_the_island() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        let path = || service.bootstrap().unwrap().path.unwrap();
        assert_eq!(path().goals[0], islands::GoalView { kind: "words".into(), have: 0, need: 10 });

        // Ten words of their own: each said aloud in two talks on two topics.
        for topic in ["street-food", "booking-a-cab"] {
            let session = service.start_session(topic).unwrap();
            service.send_voice_turn(&session.id, vec![0; 32_000], 16_000, Some(SRI_LANKA_WORDS.into())).unwrap();
            service.complete_session(&session.id).unwrap();
        }
        let yours = vocab::yours_count(&service.database.spoken_turns().unwrap(), "Asha");
        assert!(yours >= 10, "{yours} words of their own");
        // A Word builder talk, answered in: the island's other goal.
        let word = service.start_word().unwrap();
        service.send_text_turn(&word.id, "I do not know it").unwrap();
        service.complete_session(&word.id).unwrap();
        service.assess_session(&word.id).unwrap();
        assert_eq!(path().goals[1], islands::GoalView { kind: "word".into(), have: 1, need: 1 });

        let stops = islands::ISLANDS[0].stops;
        for stop in 0..stops {
            counted_talk(&service, "street-food");
            assert_eq!((path().walked, path().part, path().ready), (stop, 1, false), "a part of the way");
            counted_talk(&service, "a2-cricket");
            assert_eq!((path().walked, path().part, path().ready), (stop, 2, true), "on the stop");
            let lesson = take_lesson(&service);
            if stop + 1 < stops {
                assert_eq!(path().walked, stop + 1, "the lesson clears the stop");
            }
            assert!(service.island_crossing(&lesson).unwrap().is_none());
        }
        // Every goal met but its game, which is open now and crosses it.
        assert_eq!(path().goals[2], islands::GoalView { kind: "guess".into(), have: 0, need: 1 });
        assert_eq!(path().island, 0, "the last lesson leaves Sri Lanka's game to play");
        let last = play_guess(&service);

        let crossed = service.island_crossing(&last).unwrap().expect("Guess it crosses Sri Lanka");
        assert_eq!((crossed.island, crossed.name.as_str(), crossed.lap), (0, "Sri Lanka", None));
        assert_eq!(crossed.unlocks.as_deref(), Some("guess"), "and puts the game on Home");
        assert_eq!(crossed.stats.lessons, stops);
        assert_eq!(crossed.stats.words, yours, "every word counts on the first island");
        assert!(crossed.stats.talks > 2 * stops, "{:?}", crossed.stats);
        // Asked again, the same; and the map has moved on to the Maldives.
        service.assess_session(&last).unwrap();
        assert_eq!(service.island_crossing(&last).unwrap(), Some(crossed.clone()));
        let next = path();
        assert_eq!((next.island, next.walked, next.part, next.ready), (1, 0, 0, false));
        assert!(next.goals.iter().all(|goal| goal.kind != "guess"), "Guess it is Sri Lanka's alone");
        assert_eq!(next.goals[2], islands::GoalView { kind: "chain".into(), have: 0, need: 1 }, "the Maldives' game, last");
        assert_eq!(next.islands[0].crossed.as_ref(), Some(&crossed.stats));
        assert_eq!(next.goals[1], islands::GoalView { kind: "word".into(), have: 0, need: 2 }, "talks count afresh");
        assert_eq!(next.goals[0].have, yours, "words still count from every talk");
    }

    /// Walks Sri Lanka up to its last stop's lesson: ten words of the
    /// learner's own, a Word builder talk, and every stop's talks and
    /// lessons but the last lesson, which is left ready.
    fn walk_sri_lanka_to_its_last_lesson(service: &AppService) {
        // Shown the map, they step onto Sri Lanka.
        service.bootstrap().unwrap();
        for topic in ["street-food", "booking-a-cab"] {
            let session = service.start_session(topic).unwrap();
            service.send_voice_turn(&session.id, vec![0; 32_000], 16_000, Some(SRI_LANKA_WORDS.into())).unwrap();
            service.complete_session(&session.id).unwrap();
        }
        let word = service.start_word().unwrap();
        service.send_text_turn(&word.id, "I do not know it").unwrap();
        service.complete_session(&word.id).unwrap();
        service.assess_session(&word.id).unwrap();
        let stops = islands::ISLANDS[0].stops;
        for stop in 0..stops {
            counted_talk(service, "street-food");
            counted_talk(service, "a2-cricket");
            if stop + 1 < stops {
                take_lesson(service);
            }
        }
        let path = service.bootstrap().unwrap().path.unwrap();
        assert_eq!((path.island, path.walked, path.ready), (0, stops - 1, true), "the last lesson is ready");
    }

    #[test]
    fn an_island_is_crossed_as_the_talk_s_scores_are_kept_and_a_talk_begun_then_counts_on_the_next() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        walk_sri_lanka_to_its_last_lesson(&service);
        take_lesson(&service);

        let game = start_guess_game(&service);
        service.complete_session(&game).unwrap();
        let begun = std::cell::RefCell::new(None);
        service
            .assess_session_with(&game, &|_| {
                // Scores kept, fixes still to come: the island is crossed
                // already, and the learner starts their next talk.
                assert!(service.island_crossing(&game).unwrap().is_some(), "crossed before the fixes");
                *begun.borrow_mut() = Some(service.start_session("street-food").unwrap().id);
            })
            .unwrap();
        let begun = begun.into_inner().expect("the scores came before the fixes");
        for answer in LONG_TALK {
            service.send_text_turn(&begun, answer).unwrap();
        }
        service.complete_session(&begun).unwrap();
        service.assess_session(&begun).unwrap();

        // The Maldives counts from the crossing talk: the talk begun as it
        // crossed is on it.
        let rows = service.database.islands().unwrap();
        let (index, maldives) = islands::here(&rows).unwrap();
        assert_eq!(index, 1);
        let talks = service.database.talks_since(maldives.entered_seq, false).unwrap();
        assert!(talks.iter().any(|t| t.kind == "talk" && t.spoken == 1), "{talks:?}");
        assert_eq!(service.bootstrap().unwrap().path.unwrap().part, 1, "a part of the way to the Maldives' first stop");
    }

    #[test]
    fn a_crossing_missed_when_the_app_stopped_is_made_by_the_next_talk_that_can_make_it() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        walk_sri_lanka_to_its_last_lesson(&service);
        take_lesson(&service);

        let game = start_guess_game(&service);
        service.complete_session(&game).unwrap();
        // Scored and kept, and the app stopped before the crossing.
        service.assess_now(&game, &|_| {}).unwrap();
        let path = service.bootstrap().unwrap().path.unwrap();
        assert_eq!((path.island, path.walked), (0, islands::ISLANDS[0].stops), "walked, and not crossed by a read");

        // Sri Lanka ends in its game: a talk of another kind cannot cross it.
        let talk = service.start_session("street-food").unwrap();
        service.send_text_turn(&talk.id, LONG_TALK[0]).unwrap();
        service.complete_session(&talk.id).unwrap();
        service.assess_session(&talk.id).unwrap();
        assert!(service.island_crossing(&talk.id).unwrap().is_none());

        let next = play_guess(&service);
        assert_eq!(service.island_crossing(&next).unwrap().expect("crossed").name, "Sri Lanka");
        assert_eq!(service.bootstrap().unwrap().path.unwrap().island, 1);
    }

    /// Takes every stop of Sri Lanka, its last lesson too, leaving its goals.
    fn walk_every_stop_of_sri_lanka(service: &AppService) {
        for _ in 0..islands::ISLANDS[0].stops {
            counted_talk(service, "street-food");
            counted_talk(service, "a2-cricket");
            take_lesson(service);
        }
    }

    /// Ends the talk `session_id` as the window does, which reads the snapshot
    /// again as it ends, before it is assessed (`handleComplete` in App.tsx).
    /// No read crosses Sri Lanka: that is left to the talk itself.
    fn end_as_the_window_does(service: &AppService, session_id: &str) {
        let island = |service: &AppService| service.bootstrap().unwrap().path.unwrap().island;
        assert_eq!(island(service), 0, "not crossed while the talk is under way");
        service.complete_session(session_id).unwrap();
        assert_eq!(island(service), 0, "not crossed before the talk is assessed");
        service.assess_session(session_id).unwrap();
    }

    #[test]
    fn a_word_builder_talk_that_meets_the_last_goal_leaves_the_game_to_cross_the_island() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        service.bootstrap().unwrap();
        for topic in ["street-food", "booking-a-cab"] {
            let session = service.start_session(topic).unwrap();
            service.send_voice_turn(&session.id, vec![0; 32_000], 16_000, Some(SRI_LANKA_WORDS.into())).unwrap();
            service.complete_session(&session.id).unwrap();
        }
        walk_every_stop_of_sri_lanka(&service);

        let word = service.start_word().unwrap();
        service.send_text_turn(&word.id, "I do not know it").unwrap();
        end_as_the_window_does(&service, &word.id);
        assert!(service.island_crossing(&word.id).unwrap().is_none(), "Sri Lanka ends in its game");

        let game = start_guess_game(&service);
        end_as_the_window_does(&service, &game);
        assert_eq!(service.island_crossing(&game).unwrap().expect("its own crossing").name, "Sri Lanka");
        let path = service.bootstrap().unwrap().path.unwrap();
        assert_eq!(path.island, 1);
        assert_eq!(path.goals[1], islands::GoalView { kind: "word".into(), have: 0, need: 2 }, "not counted twice");
    }

    #[test]
    fn a_talk_whose_words_meet_the_last_goal_leaves_the_game_to_cross_the_island() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        service.bootstrap().unwrap();
        let word = service.start_word().unwrap();
        service.send_text_turn(&word.id, "I do not know it").unwrap();
        service.complete_session(&word.id).unwrap();
        service.assess_session(&word.id).unwrap();
        walk_every_stop_of_sri_lanka(&service);

        // Said once, then in a second talk on another topic: theirs.
        let mut talks = Vec::new();
        for topic in ["street-food", "booking-a-cab"] {
            let session = service.start_session(topic).unwrap();
            service.send_voice_turn(&session.id, vec![0; 32_000], 16_000, Some(SRI_LANKA_WORDS.into())).unwrap();
            end_as_the_window_does(&service, &session.id);
            talks.push(session.id);
        }

        assert!(service.island_crossing(&talks[0]).unwrap().is_none(), "the talk before did not win the words");
        assert!(service.island_crossing(&talks[1]).unwrap().is_none(), "Sri Lanka ends in its game");
        let game = start_guess_game(&service);
        end_as_the_window_does(&service, &game);
        assert_eq!(service.island_crossing(&game).unwrap().expect("its own crossing").name, "Sri Lanka");
        assert_eq!(service.bootstrap().unwrap().path.unwrap().island, 1);
    }

    #[test]
    fn andaman_starts_the_count_to_ellas_lesson_afresh_only_while_the_map_is_on() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        walk_sri_lanka_to_its_last_lesson(&service);
        let talks = |service: &AppService| {
            let (position, _) = service.placement().unwrap();
            service.lesson_state(&position).unwrap().1.talks
        };
        let before = talks(&service);
        assert!(before > 0, "talks towards her lesson");

        // Reached with the map on, Andaman starts the count afresh.
        service.database.enter_island(islands::ANDAMAN.id, 200).unwrap();
        assert_eq!(talks(&service), 0);
        // Switched off, it counts as for everyone else.
        let service = service.with_island_map(false);
        assert_eq!(talks(&service), before);
    }

    #[test]
    fn only_a_talk_the_learner_spoke_in_crosses_an_island() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        walk_sri_lanka_to_its_last_lesson(&service);
        take_lesson(&service);

        // The island's every goal met but its game, and a game left unplayed.
        let silent = service.start_guess().unwrap();
        service.complete_session(&silent.id).unwrap();
        service.cross_island_after(&silent.id);
        assert!(service.database.island_crossing(&silent.id).unwrap().is_none(), "nothing said, nothing crossed");
        assert_eq!(islands::here(&service.database.islands().unwrap()).unwrap().0, 0);

        let game = play_guess(&service);
        assert_eq!(service.island_crossing(&game).unwrap().expect("crossed").name, "Sri Lanka");
    }

    #[test]
    fn a_talk_turned_to_support_or_the_level_check_crosses_no_island() {
        let message = |speaker, content: &str| Message {
            id: Uuid::new_v4().to_string(),
            speaker,
            content: content.into(),
            turn: 0,
            created_at: now(),
        };
        let session = |topic_id: &str, topic_label: &str, messages| Session {
            id: Uuid::new_v4().to_string(),
            topic_id: topic_id.into(),
            topic_label: topic_label.into(),
            status: "complete".into(),
            started_at: now(),
            completed_at: None,
            messages,
            word: None,
            news: None,
            guess: None,
            chain: None,
        };
        let spoken = || vec![message(Speaker::Ella, "Hello!"), message(Speaker::Learner, "I like cricket")];
        assert!(may_cross_island(&session("street-food", "Street food", spoken()), None));
        assert!(!may_cross_island(&session("street-food", "Street food", vec![message(Speaker::Ella, "Hello!")]), None));
        let mut support = spoken();
        support.push(message(Speaker::Ella, safety::CONCERN_LINE));
        assert!(!may_cross_island(&session("street-food", "Street food", support), None));
        let mut adult = spoken();
        adult.push(message(Speaker::Ella, safety::ADULT_CONCERN_LINE));
        assert!(!may_cross_island(&session("street-food", "Street food", adult), None));
        // A first placement chat may cross; the level check may not.
        assert!(may_cross_island(&session(PLACEMENT_TOPIC_ID, PLACEMENT_LABEL, spoken()), None));
        assert!(!may_cross_island(&session(PLACEMENT_TOPIC_ID, RECHECK_LABEL, spoken()), None));
    }

    /// Keeps `quests` as the learner's for `day`, as if they had been chosen.
    fn keep_quests(service: &AppService, day: &str, quests: &[(quests::QuestKind, u32, &str)]) {
        let quests: Vec<quests::Quest> = quests
            .iter()
            .map(|&(kind, need, title)| quests::Quest { kind, need, title: title.into() })
            .collect();
        let text = serde_json::to_string(&quests).unwrap();
        service.database.keep_day_quests(day, &text, "2026-12-22T00:00:00Z").unwrap();
    }

    /// The day before `day`, both `YYYY-MM-DD`.
    fn day_before(day: &str, days: i64) -> String {
        let date = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
        (date - chrono::Duration::days(days)).format("%Y-%m-%d").to_string()
    }

    const TALK_QUEST: (quests::QuestKind, u32, &str) = (quests::QuestKind::Talks, 1, "Have a talk with Ella");
    const XP_QUEST: (quests::QuestKind, u32, &str) = (quests::QuestKind::Xp, 1, "Earn 1 XP");
    const WORD_QUEST: (quests::QuestKind, u32, &str) = (quests::QuestKind::Word, 1, "Revise today's words");

    #[test]
    fn the_days_quests_come_only_with_the_island_map_chosen_once_and_holding_still() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let off = judged(Judge::new(&heard)).with_island_map(false);
        let snapshot = off.bootstrap().unwrap();
        assert_eq!((snapshot.quests, snapshot.shells), (None, None));
        assert!(off.open_quest_chest(&today()).is_err());
        assert!(off.database.day_quests(&today()).unwrap().is_none(), "nothing kept unseen");

        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        let first = service.bootstrap().unwrap().quests.expect("quests, with the map on");
        assert_eq!(first.day, today());
        assert_eq!(first.chest, quests::Chest { state: quests::ChestState::Locked, shells: None });
        assert!(first.quests.iter().all(|quest| quest.have == 0 && !quest.done));
        // As Mobile would choose them for this learner today: A1 has no News
        // talk, and Today's word is Word builder.
        let learner = service.database.signed_in_learner().unwrap().unwrap();
        let able = quests::Able { xp: true, word: true, revises: true, news: false };
        let chosen = quests::choose_quests(able, &mut quests::dice_for(&learner.created_at, &today()));
        assert_eq!(
            first.quests.iter().map(|quest| (quest.kind, quest.need, quest.title.as_str())).collect::<Vec<_>>(),
            chosen.iter().map(|quest| (quest.kind, quest.need, quest.title.as_str())).collect::<Vec<_>>()
        );
        assert_eq!(chosen.len(), 3);
        // Read again, the same, as kept, whatever would be chosen now.
        place_at(&service, "B2", 1);
        assert_eq!(service.bootstrap().unwrap().quests, Some(first));
        assert_eq!(service.bootstrap().unwrap().shells, Some(20), "shells to start with, as on Mobile");
    }

    #[test]
    fn talks_tick_the_days_quests_off_each_talk_says_which_and_all_three_open_a_chest_once() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let today = today();
        keep_quests(&service, &today, &[TALK_QUEST, XP_QUEST, WORD_QUEST]);

        // Twelve seconds of audio for four words: one XP.
        let first = service.start_session("street-food").unwrap();
        service.send_voice_turn(&first.id, vec![0; 192_000], 16_000, Some("I ate poha today".into())).unwrap();
        service.complete_session(&first.id).unwrap();
        let after = service.talk_quests(&first.id).unwrap().expect("the quests after it");
        assert_eq!(after.finished, [quests::QuestKind::Talks, quests::QuestKind::Xp]);
        assert_eq!(
            after.view.quests.iter().map(|quest| (quest.have, quest.done)).collect::<Vec<_>>(),
            [(1, true), (1, true), (0, false)]
        );
        assert_eq!(after.view.chest.state, quests::ChestState::Locked);
        let early = service.open_quest_chest(&today).unwrap_err();
        assert_eq!(early.to_string(), "Finish all three quests first.");

        // Today's word, the last of the three.
        let word = service.start_word().unwrap();
        service.send_text_turn(&word.id, "I do not know it").unwrap();
        service.complete_session(&word.id).unwrap();
        let after = service.talk_quests(&word.id).unwrap().unwrap();
        assert_eq!(after.finished, [quests::QuestKind::Word]);
        assert_eq!(after.view.chest.state, quests::ChestState::Ready);
        assert_eq!(service.bootstrap().unwrap().quests.unwrap().chest.state, quests::ChestState::Ready);
        assert!(service.database.day_quests(&today).unwrap().unwrap().1.is_some(), "seen done, and kept so");
        // A talk after it finishes nothing more.
        let more = service.start_session("booking-a-cab").unwrap();
        service.send_text_turn(&more.id, "My cousin plays cricket").unwrap();
        assert_eq!(service.talk_quests(&more.id).unwrap().unwrap().finished, []);

        // Opened: ten shells, and up to ten more.
        let opened = service.open_quest_chest(&today).unwrap();
        assert!((quests::CHEST_SHELLS..=quests::CHEST_SHELLS + quests::CHEST_BONUS).contains(&opened.shells));
        // All the learner has: the shells they start with, and the chest's.
        let start = u32::try_from(pets::SHELLS_TO_START).unwrap();
        assert_eq!(opened.total, start + opened.shells);
        let open = quests::Chest { state: quests::ChestState::Open, shells: Some(opened.shells) };
        assert_eq!(opened.quests.unwrap().chest, open);
        // Opened again, it holds what it held, and nothing more is earned.
        let again = service.open_quest_chest(&today).unwrap();
        assert_eq!((again.shells, again.total), (opened.shells, start + opened.shells));
        let snapshot = service.bootstrap().unwrap();
        assert_eq!((snapshot.quests.unwrap().chest, snapshot.shells), (open, Some(start + opened.shells)));
    }

    /// Twelve seconds of audio for four words: one XP.
    fn one_xp(service: &AppService, session_id: &str) {
        service.send_voice_turn(session_id, vec![0; 192_000], 16_000, Some("I ate poha today".into())).unwrap();
    }

    #[test]
    fn a_talk_taken_up_again_the_next_day_says_what_it_finished_today() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let yesterday = day_before(&today(), 1);
        keep_quests(&service, &yesterday, &[TALK_QUEST, XP_QUEST, WORD_QUEST]);
        keep_quests(&service, &today(), &[TALK_QUEST, XP_QUEST, WORD_QUEST]);
        // Begun yesterday and left open; taken up today, where it earns an XP.
        let talk = service.start_session("street-food").unwrap();
        service.send_text_turn(&talk.id, "My cousin plays cricket").unwrap();
        service.database.backdate(&talk.id, 1).unwrap();
        one_xp(&service, &talk.id);
        service.complete_session(&talk.id).unwrap();

        let after = service.talk_quests(&talk.id).unwrap().expect("today's quests after it");
        assert_eq!(after.view.day, today());
        assert_eq!(after.finished, [quests::QuestKind::Xp], "today's XP; it began yesterday, so no talk today");
        let home = service.bootstrap().unwrap().quests.unwrap();
        assert_eq!(after.view, home, "as Home says");
    }

    #[test]
    fn a_talk_taken_up_again_after_another_says_what_it_finished_then() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let two_xp = (quests::QuestKind::Xp, 2, "Earn 2 XP");
        keep_quests(&service, &today(), &[TALK_QUEST, two_xp, WORD_QUEST]);
        // A is begun and left open; B earns an XP; A, taken up again, one more.
        let a = service.start_session("street-food").unwrap();
        service.send_text_turn(&a.id, "My cousin plays cricket").unwrap();
        let b = service.start_session("booking-a-cab").unwrap();
        one_xp(&service, &b.id);
        service.complete_session(&b.id).unwrap();
        assert!(service.talk_quests(&b.id).unwrap().unwrap().finished.is_empty(), "1 of 2 XP; A was a talk");
        one_xp(&service, &a.id);
        service.complete_session(&a.id).unwrap();

        let after = service.talk_quests(&a.id).unwrap().unwrap();
        assert_eq!(after.finished, [quests::QuestKind::Xp]);
        assert_eq!((after.view.quests[1].have, after.view.quests[1].done), (2, true));
        assert_eq!(after.view, service.bootstrap().unwrap().quests.unwrap(), "as Home says");
    }

    #[test]
    fn a_talk_turned_to_support_shows_no_quests_and_the_next_talks_recap_says_what_it_finished() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        keep_quests(&service, &today(), &[TALK_QUEST, XP_QUEST, WORD_QUEST]);
        let helped = service.start_session("street-food").unwrap();
        one_xp(&service, &helped.id);
        service.send_text_turn(&helped.id, "I want to kill myself").unwrap();
        service.database.ella_said(&helped.id, safety::CONCERN_LINE).unwrap();
        service.complete_session(&helped.id).unwrap();
        assert!(turned_to_support(&service.database.session(&helped.id).unwrap()), "Ella gave the help line");

        assert!(service.talk_quests(&helped.id).unwrap().is_none(), "no \"Quest done!\" after it");
        // It still counts towards the day's quests.
        let home = service.bootstrap().unwrap().quests.unwrap();
        assert_eq!(home.quests.iter().map(|quest| quest.done).collect::<Vec<_>>(), [true, true, false]);

        // The next talk's recap says what it finished.
        let next = service.start_session("booking-a-cab").unwrap();
        service.send_text_turn(&next.id, "My cousin plays cricket").unwrap();
        service.complete_session(&next.id).unwrap();
        let after = service.talk_quests(&next.id).unwrap().unwrap();
        assert_eq!(after.finished, [quests::QuestKind::Talks, quests::QuestKind::Xp]);
        // And the one after that, nothing more.
        let more = service.start_session("street-food").unwrap();
        service.send_text_turn(&more.id, "I like trains").unwrap();
        service.complete_session(&more.id).unwrap();
        assert!(service.talk_quests(&more.id).unwrap().unwrap().finished.is_empty());
    }

    #[test]
    fn a_talk_never_spoken_in_and_the_level_check_tick_no_quest() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        keep_quests(&service, &today(), &[TALK_QUEST]);
        let silent = service.start_session("street-food").unwrap();
        assert!(service.talk_quests(&silent.id).unwrap().is_none());
        let placement = service.start_placement().unwrap();
        service.send_text_turn(&placement.id, "I am from Pune and I like cricket").unwrap();
        assert!(service.talk_quests(&placement.id).unwrap().is_none());
        let have = service.bootstrap().unwrap().quests.unwrap().quests[0].have;
        assert_eq!(have, 0, "neither counts as a talk");
        assert!(service.talk_quests("no-such-talk").unwrap().is_none());
    }

    #[test]
    fn yesterdays_chest_still_opens_once_its_quests_were_done_and_none_from_before() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let yesterday = day_before(&today(), 1);
        keep_quests(&service, &yesterday, &[TALK_QUEST]);
        let error = service.open_quest_chest(&yesterday).unwrap_err();
        assert_eq!(error.to_string(), "Finish all three quests first.", "not seen done");
        service.database.quests_done(&yesterday, "2026-12-21T20:00:00Z").unwrap();
        let opened = service.open_quest_chest(&yesterday).unwrap();
        assert!(opened.quests.is_none(), "today's quests are not yesterday's");
        assert_eq!(i64::from(opened.total), pets::SHELLS_TO_START + i64::from(opened.shells));

        let before = day_before(&today(), 2);
        keep_quests(&service, &before, &[TALK_QUEST]);
        service.database.quests_done(&before, "2026-12-20T20:00:00Z").unwrap();
        let gone = service.open_quest_chest(&before).unwrap_err();
        assert_eq!(gone.to_string(), "That chest has gone: quests start again each day.");
        assert_eq!(
            service.open_quest_chest(&today()).unwrap_err().to_string(),
            "Finish all three quests first.",
            "today's, not chosen yet"
        );
    }

    #[test]
    fn crossing_an_island_opens_its_chest_once_and_its_shells_are_the_learners() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        walk_sri_lanka_to_its_last_lesson(&service);
        take_lesson(&service);
        let last = play_guess(&service);
        let crossed = service.island_crossing(&last).unwrap().expect("Guess it crosses Sri Lanka");
        let chest = crossed.chest.expect("its chest");
        assert_eq!(chest.shells, quests::ISLAND_SHELLS);
        assert!(chest.bonus <= quests::ISLAND_CHEST_BONUS);
        let of = islands::ISLANDS[crossed.island].id.to_string();
        assert_eq!(service.database.kept_shells(quests::ISLAND_REASON, &of).unwrap(), Some(chest.shells));
        assert_eq!(service.database.kept_shells(quests::CHEST_REASON, &of).unwrap(), Some(chest.bonus));
        // The island's shells are the chest's: the talk's end earns them again for nothing.
        let earned = service.database.talk_shells(&last).unwrap();
        assert!(earned.iter().all(|(reason, ..)| reason != quests::ISLAND_REASON), "{earned:?}");
        let had = service.bootstrap().unwrap().shells.unwrap();
        assert_eq!(i64::from(had), pets::shells_of(service.database.shells_kept().unwrap()));
        // Asked again, the same chest, and nothing more earned.
        service.assess_session(&last).unwrap();
        assert_eq!(service.island_crossing(&last).unwrap().unwrap().chest.as_ref(), Some(&chest));
        assert_eq!(service.bootstrap().unwrap().shells, Some(had));
        // A game earns no shells of its own. Had it earned some, its recap
        // would say what the learner has without what is in the chest, which
        // comes out of it on the crossing's card.
        assert_eq!(service.talk_pet(&last).unwrap().unwrap().shells, None);
        service.database.keep_talk_shells(&last, pets::STOP_REASON, &last, pets::EARN_STOP, &Utc::now().to_rfc3339()).unwrap();
        let said = service.talk_pet(&last).unwrap().unwrap().shells.unwrap();
        let held = i64::from(chest.shells) + i64::from(chest.bonus);
        assert_eq!(said.total, i64::from(had) + i64::from(pets::EARN_STOP) - held);
    }

    fn shells_of_talk(service: &AppService, session_id: &str) -> Vec<(String, String, u32)> {
        service.database.talk_shells(session_id).unwrap()
    }

    #[test]
    fn a_talks_end_earns_the_days_shells_once_and_a_step_finished_grows_the_pet() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        assert_eq!(service.bootstrap().unwrap().shells, Some(20), "shells to start with");
        assert!(service.bootstrap().unwrap().pet.is_none());
        service.choose_pet("leopard", false).unwrap();
        let home = service.bootstrap().unwrap().pet.unwrap();
        assert_eq!((home.animal.as_str(), home.stage, home.grows_in), ("leopard", pets::Stage::Baby, Some(2)));

        let first = talk_on(&service, "street-food");
        assert_eq!(
            shells_of_talk(&service, &first.session_id),
            [(pets::DAY_REASON.to_owned(), today(), pets::EARN_DAY)]
        );
        let second = talk_on(&service, "booking-a-cab");
        assert!(shells_of_talk(&service, &second.session_id).is_empty(), "the day's are earned once");
        let third = talk_on(&service, "street-food");
        assert_eq!(third.advanced, Some(Advance::Step));
        assert!(shells_of_talk(&service, &third.session_id).is_empty());
        assert_eq!(service.bootstrap().unwrap().shells, Some(25));

        // The step it finished grew Taru, a step nearer young.
        let pet = service.database.pet().unwrap().unwrap();
        assert_eq!(pet.growth.len(), 1);
        assert_eq!(pet.growth[0].step, Position::new("A1", 1));
        let home = service.bootstrap().unwrap().pet.unwrap();
        assert_eq!((home.stage, home.grows_in), (pets::Stage::Baby, Some(1)));
        assert_eq!(home.grows_on, curriculum::step(&Position::new("A1", 2)).map(|step| step.title.clone()));

        // Asked again: nothing more earned, and grown once.
        service.assess_session(&third.session_id).unwrap();
        service.assess_session(&first.session_id).unwrap();
        assert_eq!(service.bootstrap().unwrap().shells, Some(25));
        assert_eq!(service.database.pet().unwrap().unwrap().growth.len(), 1);
    }

    #[test]
    fn a_talks_recap_says_what_it_earned_and_how_it_grew_the_pet_and_says_it_again_later() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        service.choose_pet("leopard", false).unwrap();

        let first = talk_on(&service, "street-food");
        let said = service.talk_pet(&first.session_id).unwrap().unwrap();
        let json = serde_json::to_value(&said).unwrap();
        assert_eq!(json, serde_json::json!({ "shells": { "earned": [{ "for": "day", "shells": 5 }], "total": 25 } }));

        talk_on(&service, "booking-a-cab");
        let third = talk_on(&service, "street-food");
        assert_eq!(third.advanced, Some(Advance::Step));
        let said = service.talk_pet(&third.session_id).unwrap().unwrap();
        assert_eq!(said.shells, None, "the day's were earned already");
        assert_eq!(said.pet_grew, None);
        assert_eq!(said.pet_next, Some(pets::PetNext { animal: "leopard".into(), steps: 1 }));

        // The next step makes Taru young: grown, which the window celebrates.
        let mut last = None;
        for topic in ["street-food", "booking-a-cab", "doctor-clinic"] {
            last = Some(talk_on(&service, topic));
            if last.as_ref().unwrap().advanced.is_some() {
                break;
            }
        }
        let last = last.unwrap();
        assert_eq!(last.advanced, Some(Advance::Step));
        let said = service.talk_pet(&last.session_id).unwrap().unwrap();
        assert_eq!(
            said.pet_grew,
            Some(pets::PetGrew {
                animal: "leopard".into(),
                stage: pets::Stage::Young,
                was: pets::Stage::Baby,
                step: curriculum::step(&Position::new("A1", 2)).unwrap().title.clone(),
            })
        );
        assert_eq!(said.pet_next, None);
        // The earlier talk, asked again, says what it said then.
        assert_eq!(service.talk_pet(&third.session_id).unwrap().unwrap().pet_next.map(|next| next.steps), Some(1));
        assert_eq!(service.talk_pet(&first.session_id).unwrap().unwrap().shells.map(|shells| shells.total), Some(25));

        assert_eq!(service.with_island_map(false).talk_pet(&first.session_id).unwrap(), None);
    }

    #[test]
    fn a_level_finished_earns_its_shells_and_grows_the_pet_by_its_last_step() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A2", 5);
        let mut last = None;
        for topic in ["street-food", "booking-a-cab", "doctor-clinic"] {
            last = Some(talk_on(&service, topic));
        }
        let last = last.unwrap();
        assert_eq!(last.advanced, Some(Advance::Level));
        assert_eq!(
            shells_of_talk(&service, &last.session_id),
            [(pets::LEVEL_REASON.to_owned(), "B1".to_owned(), pets::EARN_LEVEL)]
        );
        // No pet yet: nothing grew, and nothing waits to.
        assert!(service.database.pet().unwrap().is_none());
        assert!(!service.database.pet_grew("later", &Position::new("A2", 5), "2026-12-23T10:00:00Z").unwrap());
        service.choose_pet("leopard", false).unwrap();
        assert!(service.database.pet().unwrap().unwrap().growth.is_empty());
    }

    #[test]
    fn the_talk_that_makes_day_three_earns_the_streak_milestone_once() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        for days in [2, 1] {
            let talk = talk_on(&service, "street-food");
            service.database.backdate(&talk.session_id, days).unwrap();
        }
        let third = talk_on(&service, "booking-a-cab");
        let earned = shells_of_talk(&service, &third.session_id);
        assert!(
            earned.contains(&(pets::MILESTONE_REASON.to_owned(), today(), 5)),
            "the 3-day streak's bonus: {earned:?}"
        );
        let fourth = talk_on(&service, "doctor-clinic");
        assert!(shells_of_talk(&service, &fourth.session_id).is_empty(), "day three counted already");
    }

    #[test]
    fn a_streak_goal_is_set_as_mobile_allows_and_the_talk_that_reaches_it_earns_its_shells_once() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        // No streak yet: nothing to choose, and no goal can be set.
        assert_eq!(service.bootstrap().unwrap().streak_goal, Some(streak_goals::GoalStanding::default()));
        assert!(service.set_streak_goal(7).is_err());
        for days in (1..=6).rev() {
            let talk = talk_on(&service, "street-food");
            service.database.backdate(&talk.session_id, days).unwrap();
        }
        // Six days to yesterday: asked, from 7, 14 and 30.
        let asked = service.bootstrap().unwrap().streak_goal.unwrap();
        assert_eq!(asked, streak_goals::GoalStanding { goal: None, choices: vec![7, 14, 30], ask: true });
        assert!(service.set_streak_goal(50).is_err(), "not one of the choices");
        let set = service.set_streak_goal(7).unwrap();
        assert_eq!(set.goal, Some(streak_goals::Goal { days: 7, reached: false }));
        assert!(!set.ask && set.choices.is_empty());
        assert!(service.set_streak_goal(0).is_err(), "Not now never drops a goal that runs");
        assert_eq!(service.set_streak_goal(7).unwrap(), set, "the same again changes nothing");
        // Day seven: the goal is reached, its shells kept by the run and the
        // goal, and the next is asked.
        let run = (Local::now().date_naive() - chrono::Duration::days(6)).format("%Y-%m-%d").to_string();
        let seventh = talk_on(&service, "booking-a-cab");
        assert!(
            shells_of_talk(&service, &seventh.session_id)
                .contains(&(streak_goals::GOAL_REASON.to_owned(), format!("{run}:7"), 25)),
            "the 7-day goal's shells: {:?}",
            shells_of_talk(&service, &seventh.session_id)
        );
        let reached = service.bootstrap().unwrap().streak_goal.unwrap();
        assert_eq!(
            reached,
            streak_goals::GoalStanding {
                goal: Some(streak_goals::Goal { days: 7, reached: true }),
                choices: vec![14, 30, 50],
                ask: true
            }
        );
        let again = talk_on(&service, "doctor-clinic");
        assert!(
            !shells_of_talk(&service, &again.session_id).iter().any(|(reason, _, _)| reason == streak_goals::GOAL_REASON),
            "today counted already"
        );
        // Not now: not asked again this run, the goals still there to choose.
        let later = service.set_streak_goal(0).unwrap();
        assert_eq!(later, streak_goals::GoalStanding { goal: None, choices: vec![14, 30, 50], ask: false });
        assert_eq!(service.set_streak_goal(14).unwrap().goal, Some(streak_goals::Goal { days: 14, reached: false }));
    }

    /// Six days talked to yesterday, and a 7-day goal set for the run: what
    /// that run began on.
    fn six_days_to_a_seven_day_goal(service: &AppService) -> String {
        for days in (1..=6).rev() {
            let talk = talk_on(service, "street-food");
            service.database.backdate(&talk.session_id, days).unwrap();
        }
        assert_eq!(service.set_streak_goal(7).unwrap().goal, Some(streak_goals::Goal { days: 7, reached: false }));
        (Local::now().date_naive() - chrono::Duration::days(6)).format("%Y-%m-%d").to_string()
    }

    /// Whether the goal of `days` on the run begun on `run` has been paid,
    /// by any talk.
    fn goal_paid(service: &AppService, run: &str, days: u32) -> bool {
        service
            .database
            .shells_kept_at(streak_goals::GOAL_REASON, &streak_goals::goal_ref(run, days))
            .unwrap()
            .is_some()
    }

    #[test]
    fn a_goal_is_paid_as_the_talk_reaching_it_is_completed_though_the_app_is_closed_before_it_is_scored() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let run = six_days_to_a_seven_day_goal(&service);
        // Day seven: the talk is completed, and the app closed before it is
        // scored. The goal's shells are kept already.
        let seventh = service.start_session("booking-a-cab").unwrap();
        service.send_text_turn(&seventh.id, "Yesterday I walked to the market and bought red apples").unwrap();
        service.complete_session(&seventh.id).unwrap();
        assert_eq!(
            shells_of_talk(&service, &seventh.id),
            vec![(streak_goals::GOAL_REASON.to_owned(), format!("{run}:7"), 25)]
        );
        // The next talk that day, scored this time, pays it no more.
        let again = talk_on(&service, "doctor-clinic");
        assert!(
            !shells_of_talk(&service, &again.session_id).iter().any(|(reason, _, _)| reason == streak_goals::GOAL_REASON),
            "paid already"
        );
    }

    #[test]
    fn a_goal_reached_is_paid_though_the_next_goal_was_set_before_the_talk_reaching_it_ended() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let run = six_days_to_a_seven_day_goal(&service);
        // Day seven: one answer makes the day count, and the app, opened
        // again mid-talk, offers the next goals. 14 is set before the talk
        // ends.
        let seventh = service.start_session("booking-a-cab").unwrap();
        service.send_text_turn(&seventh.id, "Yesterday I walked to the market and bought red apples").unwrap();
        let offered = service.bootstrap().unwrap().streak_goal.unwrap();
        assert_eq!(offered.goal, Some(streak_goals::Goal { days: 7, reached: true }));
        assert_eq!(service.set_streak_goal(14).unwrap().goal, Some(streak_goals::Goal { days: 14, reached: false }));
        // The talk ends: the 7-day goal is paid, and the 14-day one not yet.
        service.complete_session(&seventh.id).unwrap();
        service.assess_session(&seventh.id).unwrap();
        assert!(
            shells_of_talk(&service, &seventh.id)
                .contains(&(streak_goals::GOAL_REASON.to_owned(), format!("{run}:7"), 25)),
            "the 7-day goal's shells: {:?}",
            shells_of_talk(&service, &seventh.id)
        );
        assert!(!goal_paid(&service, &run, 14), "the 14-day goal runs");
        assert!(goal_paid(&service, &run, 7));
    }

    #[test]
    fn a_talk_turned_to_support_asks_for_no_goal_and_the_next_talk_does() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let talk = talk_on(&service, "street-food");
        service.database.backdate(&talk.session_id, 1).unwrap();
        let session = service.start_session("street-food").unwrap();
        service.send_text_turn(&session.id, "I had a hard day at school").unwrap();
        service.database.ella_said(&session.id, safety::CONCERN_LINE).unwrap();
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap();
        let held = service.bootstrap().unwrap().streak_goal.unwrap();
        assert!(!held.ask, "no ask after a talk that turned to support");
        assert_eq!(held.choices, vec![7, 14, 30], "the goals are still there to choose");
        talk_on(&service, "booking-a-cab");
        assert!(service.bootstrap().unwrap().streak_goal.unwrap().ask);
    }

    #[test]
    fn a_placement_chat_asks_for_a_goal_unless_it_turned_to_support() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let placement = service.start_placement().unwrap();
        service.send_text_turn(&placement.id, "I like to cook with my mother").unwrap();
        service.complete_session(&placement.id).unwrap();
        let asked = service.bootstrap().unwrap().streak_goal.unwrap();
        assert!(asked.ask, "the page asks after a first talk");
        assert_eq!(asked.choices, vec![7, 14, 30]);

        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let placement = service.start_placement().unwrap();
        service.send_text_turn(&placement.id, "I had a hard day at school").unwrap();
        service.database.ella_said(&placement.id, safety::CONCERN_LINE).unwrap();
        service.complete_session(&placement.id).unwrap();
        let held = service.bootstrap().unwrap().streak_goal.unwrap();
        assert!(!held.ask, "no page after a first talk that turned to support");
        assert_eq!(held.choices, vec![7, 14, 30], "the goals are still there to choose");
        talk_on(&service, "booking-a-cab");
        assert!(service.bootstrap().unwrap().streak_goal.unwrap().ask);
    }

    #[test]
    fn streak_goals_are_neither_shown_nor_set_with_the_map_off() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        talk_on(&service, "street-food");
        assert_eq!(service.bootstrap().unwrap().streak_goal, None);
        assert!(service.set_streak_goal(7).is_err());
    }

    /// A talk on `topic_id` begun yesterday, left open, then taken up again,
    /// answered and finished today, as Home's unfinished talk or one past
    /// midnight is.
    fn talk_begun_yesterday(service: &AppService, topic_id: &str) -> Assessment {
        let session = service.start_session(topic_id).unwrap();
        service.send_text_turn(&session.id, "Yesterday I walked to the market").unwrap();
        service.database.backdate(&session.id, 1).unwrap();
        service.send_text_turn(&session.id, "and bought red apples for my mother").unwrap();
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap()
    }

    #[test]
    fn a_talk_begun_yesterday_and_finished_today_earns_what_it_finished_today() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        service.choose_pet("leopard", false).unwrap();
        place_at(&service, "A2", 5);
        let first = talk_begun_yesterday(&service, "street-food");
        assert!(
            shells_of_talk(&service, &first.session_id).contains(&(pets::DAY_REASON.to_owned(), today(), pets::EARN_DAY)),
            "the only talk finished today earns the day's shells"
        );
        talk_begun_yesterday(&service, "booking-a-cab");
        let last = talk_begun_yesterday(&service, "doctor-clinic");
        assert_eq!(last.advanced, Some(Advance::Level));
        assert!(
            shells_of_talk(&service, &last.session_id)
                .contains(&(pets::LEVEL_REASON.to_owned(), "B1".to_owned(), pets::EARN_LEVEL)),
            "A2 finished earns its shells"
        );
        let growth = service.database.pet().unwrap().unwrap().growth;
        assert_eq!(growth.last().map(|grown| grown.step.clone()), Some(Position::new("A2", 5)), "the pet grew");
    }

    #[test]
    fn a_talk_left_open_takes_no_milestone_from_the_talk_finished_and_gets_none_itself() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        for days in [2, 1] {
            let talk = talk_on(&service, "street-food");
            service.database.backdate(&talk.session_id, days).unwrap();
        }
        // Day three: talk A begun and left open, then talk B finished.
        let open = service.start_session("street-food").unwrap();
        service.send_text_turn(&open.id, "Yesterday I walked to the market and bought red apples").unwrap();
        let finished = talk_on(&service, "booking-a-cab");
        let earned = shells_of_talk(&service, &finished.session_id);
        assert!(earned.contains(&(pets::MILESTONE_REASON.to_owned(), today(), 5)), "{earned:?}");
        // A finished later the same day: the milestone was B's.
        service.complete_session(&open.id).unwrap();
        service.assess_session(&open.id).unwrap();
        let later = shells_of_talk(&service, &open.id);
        assert!(later.iter().all(|(reason, ..)| reason != pets::MILESTONE_REASON), "{later:?}");
    }

    #[test]
    fn a_talk_turned_to_support_earns_no_days_shells_and_the_next_talk_does() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let session = service.start_session("street-food").unwrap();
        service.send_text_turn(&session.id, "I had a hard day at school").unwrap();
        service.database.ella_said(&session.id, safety::CONCERN_LINE).unwrap();
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap();
        assert!(shells_of_talk(&service, &session.id).is_empty());
        let next = talk_on(&service, "booking-a-cab");
        assert_eq!(
            shells_of_talk(&service, &next.session_id),
            [(pets::DAY_REASON.to_owned(), today(), pets::EARN_DAY)]
        );
    }

    #[test]
    fn a_talk_turned_to_support_on_day_three_leaves_the_milestone_to_the_next() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        for days in [2, 1] {
            let talk = talk_on(&service, "street-food");
            service.database.backdate(&talk.session_id, days).unwrap();
        }
        let session = service.start_session("street-food").unwrap();
        service.send_text_turn(&session.id, "I had a hard day at school").unwrap();
        service.database.ella_said(&session.id, safety::CONCERN_LINE).unwrap();
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap();
        assert!(shells_of_talk(&service, &session.id).is_empty());
        let next = talk_on(&service, "booking-a-cab");
        let earned = shells_of_talk(&service, &next.session_id);
        assert!(earned.contains(&(pets::MILESTONE_REASON.to_owned(), today(), 5)), "{earned:?}");
    }

    #[test]
    fn a_talk_from_another_day_asked_about_again_earns_nothing_now() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        let talk = talk_on(&service, "street-food");
        service.database.backdate(&talk.session_id, 1).unwrap();
        // The map switched on since: its recap opened again keeps nothing.
        let service = service.with_island_map(true);
        service.assess_session(&talk.session_id).unwrap();
        assert!(shells_of_talk(&service, &talk.session_id).is_empty());
        assert_eq!(service.bootstrap().unwrap().shells, Some(20));
    }

    #[test]
    fn with_the_map_off_a_talk_earns_nothing_and_there_is_no_pet_page() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        let talk = talk_on(&service, "street-food");
        assert!(shells_of_talk(&service, &talk.session_id).is_empty());
        assert!(service.bootstrap().unwrap().shells.is_none());
        assert_eq!(service.pet_page().unwrap_err().to_string(), "There are no friends here yet.");
        assert!(service.choose_pet("leopard", false).is_err());
    }

    #[test]
    fn ella_s_introduction_keeps_each_answer_and_a_skip_drops_it() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        assert_eq!(service.bootstrap().unwrap().onboarding_answers, Some(OnboardingAnswers::default()));
        service.keep_onboarding_answer("mother_tongue", Some("tamil")).unwrap();
        service.keep_onboarding_answer("practice_time", Some("evening")).unwrap();
        let kept = service.keep_onboarding_answer("daily_minutes", Some("10")).unwrap();
        assert_eq!(
            kept,
            OnboardingAnswers {
                mother_tongue: Some("tamil".into()),
                practice_time: Some("evening".into()),
                daily_minutes: Some(10),
            }
        );
        // Back to a question, then Skip: the answer given before goes.
        let skipped = service.keep_onboarding_answer("practice_time", None).unwrap();
        assert_eq!(skipped.practice_time, None);
        assert_eq!(service.bootstrap().unwrap().onboarding_answers, Some(skipped));
        assert!(matches!(
            service.keep_onboarding_answer("daily_minutes", Some("60")),
            Err(EllaError::Validation(_))
        ));
        assert!(service.speak_intro(0).is_ok());
        assert!(service.speak_intro(onboarding_intro::PAGES).is_err());

        // Signed out, nothing is kept.
        service.log_out().unwrap();
        assert!(service.keep_onboarding_answer("mother_tongue", Some("hindi")).is_err());
    }

    #[test]
    fn with_the_map_off_there_is_no_introduction() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        assert_eq!(service.bootstrap().unwrap().onboarding_answers, None);
        assert!(service.keep_onboarding_answer("mother_tongue", Some("tamil")).is_err());
        assert!(service.speak_intro(0).is_err());
    }

    #[test]
    fn taru_comes_first_and_each_friend_waits_on_its_island() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        let page = service.pet_page().unwrap();
        assert_eq!((page.shells, page.pet.is_none()), (20, true));
        let state = |page: &pets::PetPage, id: &str| page.animals.iter().find(|friend| friend.id == id).unwrap().state;
        assert_eq!(state(&page, "leopard"), pets::FriendState::Open);
        assert_eq!(
            service.choose_pet("lemur", false).unwrap_err().to_string(),
            "Meet Taru in Sri Lanka first."
        );
        let page = service.choose_pet("leopard", false).unwrap();
        assert_eq!(page.pet.as_ref().map(|pet| pet.name.as_str()), Some("Taru"));
        assert_eq!(state(&page, "leopard"), pets::FriendState::With);
        assert_eq!(state(&page, "dodo"), pets::FriendState::Locked);
        assert_eq!(service.choose_pet("dodo", true).unwrap_err().to_string(), "Reach Mauritius to meet Pip.");
        // Chosen again, as a choice sent twice is: nothing changes.
        assert_eq!(service.choose_pet("leopard", false).unwrap().pet, page.pet);
    }

    #[test]
    fn a_friend_met_on_its_island_waits_until_chosen_and_one_come_back_to_says_how_it_grew() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        service.choose_pet("leopard", false).unwrap();
        // Mauritius reached: Pip is there to meet.
        for island in [0, 1, 2] {
            service.database.enter_island(island, 0).unwrap();
        }
        let page = service.choose_pet("dodo", true).unwrap();
        let pip = page.animals.iter().find(|friend| friend.id == "dodo").unwrap();
        assert_eq!((pip.state, pip.stage), (pets::FriendState::Met, Some(pets::Stage::Baby)));
        assert_eq!(page.pet.as_ref().unwrap().animal, "leopard");
        let page = service.choose_pet("dodo", false).unwrap();
        assert_eq!(page.pet.as_ref().unwrap().animal, "dodo");
        assert!(page.grew_away.is_none());
        // Two steps with Pip: Taru grows up while away.
        for (session, step) in [("talk-1", 1), ("talk-2", 2)] {
            service.database.pet_grew(session, &Position::new("A2", step), &Utc::now().to_rfc3339()).unwrap();
        }
        let page = service.choose_pet("leopard", false).unwrap();
        assert_eq!(
            page.grew_away,
            Some(pets::PetAway { animal: "leopard".into(), stage: pets::Stage::Young, was: pets::Stage::Baby, times: 2 })
        );
        let json = serde_json::to_value(&page).unwrap();
        assert_eq!(json["grew_away"]["was"], "baby");
        assert!(service.pet_page().unwrap().grew_away.is_none(), "said once, as it came back");
    }

    #[test]
    fn shells_buy_a_thing_once_which_the_pet_wears_at_once_and_it_comes_off_and_on() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        assert_eq!(service.buy_for_pet("bowtie").unwrap_err().to_string(), "Choose your friend first.");
        service.choose_pet("leopard", false).unwrap();
        let wears = |page: &pets::PetPage| page.pet.as_ref().unwrap().wears.clone();
        let state = |page: &pets::PetPage, id: &str| page.closet.iter().find(|thing| thing.id == id).unwrap().state;

        // The 20 shells to start with buy the bow tie, which goes on at once.
        let page = service.buy_for_pet(" bowtie ").unwrap();
        assert_eq!(page.shells, 0);
        assert_eq!(wears(&page).get("neck").map(String::as_str), Some("bowtie"));
        assert_eq!(state(&page, "bowtie"), pets::ThingState::Wearing);
        assert_eq!(service.bootstrap().unwrap().shells, Some(0));
        // Bought again, as a buy sent twice is: nothing more is spent.
        assert_eq!(service.buy_for_pet("bowtie").unwrap().shells, 0);
        assert_eq!(service.buy_for_pet("cap").unwrap_err().to_string(), "You need 30 more shells.");
        assert_eq!(service.buy_for_pet("tea").unwrap_err().to_string(), "The shop has nothing like that.");

        // Taken off, it is still theirs, and goes on again for nothing.
        let page = service.wear_on_pet(None, Some("neck")).unwrap();
        assert!(wears(&page).is_empty());
        assert_eq!(state(&page, "bowtie"), pets::ThingState::Yours);
        let page = service.wear_on_pet(Some("bowtie"), None).unwrap();
        assert_eq!(wears(&page).get("neck").map(String::as_str), Some("bowtie"));
        assert_eq!(page.shells, 0);
        assert_eq!(service.wear_on_pet(Some("cap"), None).unwrap_err().to_string(), "Buy this one first.");
        assert_eq!(service.wear_on_pet(Some("tea"), None).unwrap_err().to_string(), "This one is not yours yet.");
        assert_eq!(service.wear_on_pet(None, Some("tail")).unwrap_err().to_string(), "Say what to take off.");
        // What it wears goes everywhere it does.
        assert_eq!(service.database.pet().unwrap().unwrap().wears.get("neck").map(String::as_str), Some("bowtie"));
    }

    #[test]
    fn with_the_map_off_nothing_is_bought_or_worn() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        service.choose_pet("leopard", false).unwrap();
        let service = service.with_island_map(false);
        assert_eq!(service.buy_for_pet("bowtie").unwrap_err().to_string(), "There are no friends here yet.");
        assert_eq!(service.wear_on_pet(None, Some("neck")).unwrap_err().to_string(), "There are no friends here yet.");
        assert_eq!(service.database.shells_kept().unwrap(), 0);
    }

    #[test]
    fn an_islands_chest_hands_its_souvenir_to_the_pet_which_can_wear_it() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        service.choose_pet("leopard", false).unwrap();
        walk_sri_lanka_to_its_last_lesson(&service);
        take_lesson(&service);
        let last = play_guess(&service);
        let chest = service.island_crossing(&last).unwrap().unwrap().chest.unwrap();
        assert_eq!(chest.souvenir, Some(quests::Souvenir { id: "tea".into(), name: "Tea leaves".into() }));
        let json = serde_json::to_value(&chest).unwrap();
        assert_eq!(json["souvenir"]["id"], "tea");
        let page = service.wear_on_pet(Some("tea"), None).unwrap();
        assert_eq!(page.pet.unwrap().wears.get("head").map(String::as_str), Some("tea"));
    }

    #[test]
    fn a_learner_with_no_pet_when_they_crossed_finds_no_souvenir_in_the_chest_but_it_waits_in_the_closet() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        walk_sri_lanka_to_its_last_lesson(&service);
        take_lesson(&service);
        let last = play_guess(&service);
        let chest = service.island_crossing(&last).unwrap().unwrap().chest.unwrap();
        assert_eq!(chest.souvenir, None);
        assert!(serde_json::to_value(&chest).unwrap().get("souvenir").is_none());
        let page = service.choose_pet("leopard", false).unwrap();
        let tea = page.closet.iter().find(|thing| thing.id == "tea").unwrap();
        assert_eq!((tea.state, tea.badge.as_deref()), (pets::ThingState::Yours, Some("Sri Lanka")));
        // Chosen after, the pet finds none in the chest still.
        assert_eq!(service.island_crossing(&last).unwrap().unwrap().chest.unwrap().souvenir, None);
    }

    #[test]
    fn an_island_asks_for_news_talk_from_a2_where_it_opens_and_word_builder_below() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard)).with_island_map(true);
        place_at(&service, "A1", 1);
        assert_eq!(service.islands_offered().unwrap(), islands::Offered { news: false });
        place_at(&service, "A2", 1);
        assert_eq!(service.islands_offered().unwrap(), islands::Offered { news: true });
    }

    #[test]
    fn two_successful_talks_leave_a_lesson_ready_as_todays_talk() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 1);
        assert!(service.bootstrap().unwrap().lesson.is_none());

        // One too short for notes does not count; nor does the first alone.
        let (short, _) = talk_of(&service, &["Yes", "Market"]);
        service.assess_session(&short).unwrap();
        let first = counted_talk(&service, "street-food");
        assert!(service.bootstrap().unwrap().lesson.is_none());
        let second = counted_talk(&service, "a2-cricket");

        let snapshot = service.bootstrap().unwrap();
        let lesson = snapshot.lesson.expect("two successful talks since the last lesson");
        assert_eq!(lesson.topic, snapshot.topics[0], "in today's talk");
        assert!(!lesson.overdue);
        let grown: Vec<String> = second
            .skills
            .iter()
            .chain(&first.skills)
            .map(|skill| skill.label.clone())
            .collect();
        assert!(
            lesson.detail.starts_with("You did well with ") && grown.iter().any(|label| lesson.detail.contains(&label.to_lowercase())),
            "{}",
            lesson.detail
        );
        // Home gets the lesson ready, not today's talk.
        let heard = heard.lock().unwrap();
        let ask = heard.lessons_prepared.last().expect("the lesson is got ready");
        assert_eq!(ask.topic_id, snapshot.topics[0].id);
        assert!(ask.strengths.as_ref().is_some_and(|strengths| !strengths.is_empty()));
        assert!(!ask.strengths.as_ref().unwrap().contains(&lesson.title), "never praises what it teaches");
    }

    #[test]
    fn the_lesson_teaches_its_skill_judges_each_answer_and_closes_on_its_goodbye() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 1);
        counted_talk(&service, "street-food");
        counted_talk(&service, "a2-cricket");
        let offered = service.bootstrap().unwrap().lesson.unwrap();

        let session = service.start_lesson().unwrap();
        let meta = service.database.session_curriculum(&session.id).unwrap();
        assert_eq!(meta.kind.as_deref(), Some(LESSON_KIND));
        let target = meta.target_skill.unwrap();
        assert_eq!(curriculum::skill_at(&target).unwrap().2.label, offered.title, "teaches what Home named");
        assert_eq!(session.topic_id, offered.topic.id);
        assert!(session.messages[0].content.starts_with("Hi Asha! Today we will practise"));
        let opened = heard.lock().unwrap().lessons_opened.last().unwrap().clone();
        assert_eq!(opened.focus.skill, curriculum::skill_at(&target).unwrap().2.text);

        for turn in 1..=lesson_prompt::LESSON_GOODBYE_BY {
            let result = service.send_text_turn(&session.id, "I walked to school yesterday").unwrap();
            let request = heard.lock().unwrap().requests.last().unwrap().clone();
            let lesson = request.lesson.expect("every turn is the lesson's");
            assert_eq!(lesson.judged.len() as u32, turn - 1, "her judgement of every earlier answer");
            assert!(lesson.judged.values().all(|used| *used));
            assert_eq!(request.pitch.focus.as_ref().unwrap().skill, opened.focus.skill);
            assert_eq!(
                result.session_summary.is_some(),
                turn == lesson_prompt::LESSON_GOODBYE_BY,
                "it closes on its goodbye at the thirtieth answer, not the free talk's sixth"
            );
        }

        // Taken: the count starts again, and nothing is ready.
        service.assess_session(&session.id).unwrap();
        assert!(service.bootstrap().unwrap().lesson.is_none());
    }

    #[test]
    fn a_goodbye_she_marks_closes_the_lesson_whenever_it_comes() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge {
            goodbye_from: 3,
            ..Judge::new(&heard)
        });
        place_at(&service, "A1", 1);
        counted_talk(&service, "street-food");
        counted_talk(&service, "a2-cricket");
        let session = service.start_lesson().unwrap();
        for turn in 1..=3 {
            let result = service.send_text_turn(&session.id, "I learned to say what I did").unwrap();
            assert_eq!(
                result.session_summary.is_some(),
                turn == 3,
                "turn {turn}: her prompt decides when the lesson ends, long before the thirtieth answer"
            );
        }
    }

    #[test]
    fn a_stuck_skill_has_a_lesson_ready_and_a_lesson_on_it_starts_its_count_again() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge {
            confidence: 0.0,
            ..Judge::new(&heard)
        });
        place_at(&service, "A1", 1);
        let stuck = curriculum::skill_key("A1", "U1-FLU-01");
        give(&service, vec![SkillProgress { misses: 2, ..SkillProgress::fresh(&stuck) }]);

        let lesson = service.bootstrap().unwrap().lesson.expect("a stuck skill is enough");
        assert_eq!(lesson.title, curriculum::skill_at(&stuck).unwrap().2.label);
        assert_eq!(lesson.detail, lesson::STUCK_DETAIL);
        assert_eq!(heard.lock().unwrap().lessons_prepared.last().unwrap().strengths, None);

        let session = service.start_lesson().unwrap();
        for answer in LONG_TALK {
            service.send_text_turn(&session.id, answer).unwrap();
        }
        service.complete_session(&session.id).unwrap();
        service.assess_session(&session.id).unwrap();
        let after = service.database.skill_progress(&[stuck.clone()]).unwrap();
        assert_eq!(after[0].misses, 0, "taught, not gone past");
        assert!(service.bootstrap().unwrap().lesson.is_none());
    }

    /// A learner at A1's first step with Ella's lesson ready on `skill`, as
    /// a stuck skill leaves it, with the island map on or off.
    fn lesson_ready_on(skill: &str, map: bool) -> AppService {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge { confidence: 0.0, ..Judge::new(&heard) }).with_island_map(map);
        place_at(&service, "A1", 1);
        give(&service, vec![SkillProgress { misses: 2, ..SkillProgress::fresh(skill) }]);
        service
    }

    /// The written step Home sends with the lesson, and its answers picked as
    /// shown: every one right.
    fn step_and_right_picks(service: &AppService) -> (lesson_steps::StepView, String) {
        let step = service.bootstrap().unwrap().lesson.expect("a lesson ready").step.expect("its step");
        let lesson_steps::StepView::Written { questions, .. } = &step;
        let picks = questions.iter().map(|question| question.answer.to_string()).collect();
        (step, picks)
    }

    #[test]
    fn quick_practice_comes_with_the_lesson_on_the_map_until_its_step_is_answered_to_its_end() {
        let skill = curriculum::skill_key("A1", "U1-GRA-01");
        // Without the map, the lesson comes as it always has.
        let off = lesson_ready_on(&skill, false);
        let lesson = off.bootstrap().unwrap().lesson.expect("a stuck skill is enough");
        assert_eq!(lesson.step, None);
        assert!(matches!(off.keep_lesson_step(&skill, "00000"), Err(EllaError::NotFound(_))));

        let service = lesson_ready_on(&skill, true);
        let (step, picks) = step_and_right_picks(&service);
        let lesson_steps::StepView::Written { skill: on, questions, .. } = &step;
        assert_eq!(on, &skill);
        assert_eq!(questions.len(), lesson_steps::QUESTIONS_PER_STEP);
        assert_eq!(Some(step.clone()), lesson_steps::step_view(&skill, lesson_steps::step_for(&skill).unwrap()));

        // What the window could send wrong is refused, and nothing is kept.
        for (bad_skill, bad_picks) in [
            (skill.as_str(), "0000"),
            (skill.as_str(), "9----"),
            ("A1:U1-FLU-01", "00000"),
            ("Z9:U1-VOC-01", "00000"),
        ] {
            assert!(
                matches!(service.keep_lesson_step(bad_skill, bad_picks), Err(EllaError::Validation(_))),
                "{bad_skill} {bad_picks}"
            );
        }
        // A question left out keeps nothing: the step is still to do.
        let partial = format!("-{}", &picks[1..]);
        assert_eq!(service.keep_lesson_step(&skill, &partial).unwrap(), KeptStep { done: false });
        assert_eq!(service.bootstrap().unwrap().lesson.unwrap().step, Some(step));
        assert!(service.database.lesson_step_state(&skill).unwrap().written.is_empty());

        // Answered to its end, right or not, it is done, and the lesson is
        // offered without it.
        let mixed = format!("{}{}", (picks.as_bytes()[0] - b'0' + 1) % 3, &picks[1..]);
        assert_eq!(service.keep_lesson_step(&skill, &mixed).unwrap(), KeptStep { done: true });
        let after = service.bootstrap().unwrap().lesson.expect("the lesson waits");
        assert_eq!(after.step, None);
        assert_eq!(after.title, curriculum::skill_at(&skill).unwrap().2.label);
        assert_eq!(service.database.lesson_step_state(&skill).unwrap().written, HashSet::from([skill.clone()]));
        // Sent again, it adds nothing and says done all the same.
        assert_eq!(service.keep_lesson_step(&skill, &picks).unwrap(), KeptStep { done: true });
        assert_eq!(service.database.lesson_step_state(&skill).unwrap().written.len(), 1);
        // The lesson opens on its skill, as it always has.
        let session = service.start_lesson().unwrap();
        let meta = service.database.session_curriculum(&session.id).unwrap();
        assert_eq!(meta.target_skill.as_deref(), Some(skill.as_str()));
    }

    #[test]
    fn a_step_sent_for_a_lesson_not_waiting_stands_for_nothing_and_a_begun_lesson_has_none() {
        let skill = curriculum::skill_key("A1", "U1-GRA-01");
        let service = lesson_ready_on(&skill, true);
        // Another skill's step, answered late or early, is not this lesson's.
        let other = curriculum::skill_key("A1", "U1-VOC-01");
        assert_eq!(service.keep_lesson_step(&other, "00000").unwrap(), KeptStep { done: true });
        assert!(service.database.lesson_step_state(&skill).unwrap().written.is_empty());
        let (step, picks) = step_and_right_picks(&service);

        // A lesson once begun has no step: one left part way never sends the
        // learner back to it, and one sent now is not kept.
        let session = service.start_lesson().unwrap();
        service.send_text_turn(&session.id, "I walked to school yesterday").unwrap();
        let lesson = service.bootstrap().unwrap().lesson.expect("still ready: not yet taken");
        assert_eq!(lesson.step, None, "was {step:?}");
        assert_eq!(service.keep_lesson_step(&skill, &picks).unwrap(), KeptStep { done: true });
        assert!(service.database.lesson_step_state(&skill).unwrap().written.is_empty());
    }

    #[test]
    fn a_lesson_begun_on_one_skill_and_left_hides_no_step_once_the_lesson_moves_to_another() {
        // As in review: a lesson ready on one skill, begun and left part way.
        let skill = curriculum::skill_key("A1", "U1-GRA-01");
        let service = lesson_ready_on(&skill, true);
        step_and_right_picks(&service);
        let session = service.start_lesson().unwrap();
        service.send_text_turn(&session.id, "I walked to school yesterday").unwrap();
        assert!(service.database.lesson_step_state(&skill).unwrap().begun);

        // A later assessment clears that skill and leaves another stuck: the
        // lesson moves to it, and so does Quick practice.
        let other = curriculum::skill_key("A1", "U1-VOC-01");
        give(
            &service,
            vec![
                SkillProgress { mastery: 0.9, misses: 0, ..SkillProgress::fresh(&skill) },
                SkillProgress { misses: 2, ..SkillProgress::fresh(&other) },
            ],
        );
        assert!(!service.database.lesson_step_state(&other).unwrap().begun);
        let lesson = service.bootstrap().unwrap().lesson.expect("a stuck skill is enough");
        assert_eq!(lesson.title, curriculum::skill_at(&other).unwrap().2.label);
        let (step, picks) = step_and_right_picks(&service);
        let lesson_steps::StepView::Written { skill: on, .. } = &step;
        assert_eq!(on, &other);
        // And its answers are kept, as the waiting lesson's step.
        assert_eq!(service.keep_lesson_step(&other, &picks).unwrap(), KeptStep { done: true });
        assert_eq!(service.database.lesson_step_state(&other).unwrap().written, HashSet::from([other.clone()]));
        assert_eq!(service.bootstrap().unwrap().lesson.unwrap().step, None);
    }

    #[test]
    fn each_lesson_has_its_own_step_counted_since_the_last_lesson_taken() {
        let skill = curriculum::skill_key("A1", "U1-GRA-01");
        let service = lesson_ready_on(&skill, true);
        let (_, picks) = step_and_right_picks(&service);
        assert_eq!(service.keep_lesson_step(&skill, &picks).unwrap(), KeptStep { done: true });
        take_lesson(&service);
        assert_eq!(service.database.lesson_step_state(&skill).unwrap(), lesson_steps::StepState::default());

        // The next lesson's step is the learner's to do, even on a skill
        // whose step they did before the last one.
        give(&service, vec![SkillProgress { misses: 2, ..SkillProgress::fresh(&skill) }]);
        let next = service.bootstrap().unwrap().lesson.expect("a stuck skill again");
        let Some(lesson_steps::StepView::Written { skill: on, .. }) = next.step else {
            panic!("a step before the next lesson");
        };
        assert_eq!(on, skill);
    }

    #[test]
    fn ella_reads_a_steps_question_out_by_its_place_only_with_the_map_on() {
        let skill = curriculum::skill_key("A1", "U1-GRA-01");
        let off = lesson_ready_on(&skill, false);
        assert!(matches!(off.speak_lesson_step(&skill, 0), Err(EllaError::NotFound(_))));
        let service = lesson_ready_on(&skill, true);
        assert!(service.speak_lesson_step(&skill, 0).is_ok());
        assert!(service.speak_lesson_step(&skill, lesson_steps::QUESTIONS_PER_STEP - 1).is_ok());
        for (skill, index) in [(skill.as_str(), lesson_steps::QUESTIONS_PER_STEP), ("A1:U1-FLU-01", 0), ("Z9:U1-VOC-01", 0)] {
            assert!(matches!(service.speak_lesson_step(skill, index), Err(EllaError::NotFound(_))), "{skill} {index}");
        }
    }

    #[test]
    fn a_lesson_whose_step_is_a_talk_desktop_has_not_got_comes_with_no_step() {
        // Describing places is a Picture talk on Ella Mobile.
        let service = lesson_ready_on(&curriculum::skill_key("A1", "U1-FLU-01"), true);
        let lesson = service.bootstrap().unwrap().lesson.expect("a stuck skill is enough");
        assert_eq!(lesson.step, None);
    }

    #[test]
    fn a_talk_that_goes_past_a_waiting_lesson_makes_it_overdue() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        // Sure enough to count, not so sure that three talks own a skill.
        let service = judged(Judge {
            confidence: 0.75,
            ..Judge::new(&heard)
        });
        place_at(&service, "A1", 1);
        counted_talk(&service, "street-food");
        counted_talk(&service, "a2-cricket");
        let waiting = service.bootstrap().unwrap().lesson.unwrap();
        assert!(!waiting.overdue);

        // Opened and left: it was not gone past.
        let left = service.start_session("booking-a-cab").unwrap();
        service.complete_session(&left.id).unwrap();
        service.assess_session(&left.id).unwrap();
        assert!(!service.bootstrap().unwrap().lesson.unwrap().overdue);

        counted_talk(&service, "booking-a-cab");
        let overdue = service.bootstrap().unwrap().lesson.unwrap();
        assert!(overdue.overdue);
        assert_eq!(overdue.title, waiting.title, "the skill Home named is kept");
    }

    #[test]
    fn home_counts_down_to_a_lesson_only_while_ella_can_teach_one() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let judge = Judge::new(&heard);
        let teaches = Arc::clone(&judge.teaches);
        let service = judged(judge);
        place_at(&service, "A1", 1);
        counted_talk(&service, "street-food");
        assert_eq!(service.bootstrap().unwrap().talks_to_lesson, Some(1));
        // Offline, no lesson would follow the countdown: Home promises none.
        teaches.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(service.bootstrap().unwrap().talks_to_lesson, None);
    }

    #[test]
    fn a_lesson_waits_while_ella_cannot_teach_it_and_a_talk_meanwhile_does_not_go_past_it() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let judge = Judge {
            confidence: 0.75,
            ..Judge::new(&heard)
        };
        let teaches = Arc::clone(&judge.teaches);
        let service = judged(judge);
        place_at(&service, "A1", 1);
        counted_talk(&service, "street-food");
        counted_talk(&service, "a2-cricket");

        // Offline: Today's talk is a talk, and that is what is got ready.
        teaches.store(false, std::sync::atomic::Ordering::SeqCst);
        let offline = service.bootstrap().unwrap();
        assert!(offline.lesson.is_none());
        assert!(heard.lock().unwrap().lessons_prepared.is_empty());
        assert!(matches!(heard.lock().unwrap().prepared.last(), Some(NextTalk::Topic { .. })));
        counted_talk(&service, "booking-a-cab");

        // Back online: offered, and not overdue for the talk had while it
        // could not be.
        teaches.store(true, std::sync::atomic::Ordering::SeqCst);
        let online = service.bootstrap().unwrap().lesson.expect("offered again");
        assert!(!online.overdue);
    }

    #[test]
    fn without_a_lesson_ready_starting_one_opens_todays_talk() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 1);
        let session = service.start_lesson().unwrap();
        let meta = service.database.session_curriculum(&session.id).unwrap();
        assert_eq!(meta.kind, None, "an ordinary talk");
        assert_eq!(session.topic_id, service.bootstrap().unwrap().topics[0].id);
        assert!(heard.lock().unwrap().lessons_opened.is_empty());
    }

    #[test]
    fn demo_mode_counts_no_talk_so_never_has_a_lesson_by_talks() {
        let service = demo();
        for _ in 0..3 {
            let session = service.start_session("street-food").unwrap();
            for answer in LONG_TALK {
                service.send_text_turn(&session.id, answer).unwrap();
            }
            service.complete_session(&session.id).unwrap();
            service.assess_session(&session.id).unwrap();
        }
        assert!(service.bootstrap().unwrap().lesson.is_none(), "nothing scored, nothing counted");
    }

    #[test]
    fn talks_that_show_every_skill_finish_the_step_and_move_the_learner_on() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 1);

        let first = talk_on(&service, "street-food");
        assert!(first.scored);
        assert_eq!(first.advanced, None, "one talk on one topic owns nothing yet");
        assert_eq!(first.skills.len(), 3);
        assert!(first.skills.iter().all(|skill| skill.count == 1));
        assert_eq!(
            heard.lock().unwrap().scored[0],
            keys_of(&progress::skills_in_play(&Position::new("A1", 1))),
            "scored on the step's skills and the next step's"
        );
        let second = talk_on(&service, "booking-a-cab");
        assert_eq!(second.advanced, None, "mastery 0.62: not owned yet");
        let third = talk_on(&service, "street-food");
        assert_eq!(third.advanced, Some(Advance::Step));
        assert_eq!((third.standing.level_name.as_str(), third.standing.step), ("First Words", 2));
        assert_eq!(service.bootstrap().unwrap().standing.unwrap(), third.standing);
        // Step 2's skills were scored in the same talks, so the new step is
        // already under way.
        assert!(third.standing.percent > 20, "{}", third.standing.percent);
    }

    #[test]
    fn moving_on_through_talks_is_not_a_placement() {
        // Nobody placed this learner, so the level map still offers them the
        // chat, however far their talks take them.
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        let mut last = None;
        for topic in ["street-food", "booking-a-cab", "doctor-clinic"] {
            last = Some(talk_on(&service, topic));
        }
        let last = last.unwrap();
        assert_eq!(last.advanced, Some(Advance::Step));
        assert_eq!((last.standing.level_name.as_str(), last.standing.step), ("Finding My Voice", 2));
        assert!(!last.standing.placed);
        assert!(!service.bootstrap().unwrap().standing.unwrap().placed);
    }

    #[test]
    fn a_talk_keeps_the_level_it_began_at_when_another_moves_the_learner_on() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 5);
        let talk = service.start_session("street-food").unwrap();
        // Another talk's assessment lands meanwhile and moves them up a level.
        place_at(&service, "A2", 1);
        service.send_text_turn(&talk.id, "I ate poha this morning").unwrap();
        let turn = heard.lock().unwrap().requests.last().unwrap().clone();
        assert_eq!(turn.pitch.level, "A1", "the prompt reads the same to the end of the talk");
        // A new talk is pitched at the new level.
        service.start_session("booking-a-cab").unwrap();
        assert_eq!(heard.lock().unwrap().pitches.last().unwrap().level, "A2");
    }

    #[test]
    fn finishing_the_last_step_of_a_level_is_a_level_up() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A2", 5);
        let mut advanced = None;
        for topic in ["street-food", "booking-a-cab", "doctor-clinic"] {
            advanced = talk_on(&service, topic).advanced;
        }
        assert_eq!(advanced, Some(Advance::Level));
        let standing = service.bootstrap().unwrap().standing.unwrap();
        assert_eq!((standing.level_number, standing.level_name.as_str(), standing.step), (4, "Speaking Freely", 1));
        // v0.1.6 reads the level's name off the learner row.
        assert_eq!(service.bootstrap().unwrap().learner.unwrap().level_name, "Speaking Freely");
        // The level badges read it back: level 4 reached today, by a talk
        // (the placement here kept no assessment, so it is not in it).
        let progress = service.bootstrap().unwrap().progress;
        assert_eq!(
            progress.level_ups,
            [crate::domain::LevelUp { level_number: 4, day: today(), placement: false }]
        );
    }

    #[test]
    fn a_talk_is_counted_once_however_often_it_is_asked_about() {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let service = judged(Judge::new(&heard));
        place_at(&service, "A1", 1);
        let session = service.start_session("street-food").unwrap();
        service.send_text_turn(&session.id, "I like red and blue").unwrap();
        service.complete_session(&session.id).unwrap();
        let first = service.assess_session(&session.id).unwrap();
        let before = service.database.skill_progress(&["A1:U1-VOC-01".to_string()]).unwrap();
        assert_eq!(service.assess_session(&session.id).unwrap(), first);
        assert_eq!(service.database.skill_progress(&["A1:U1-VOC-01".to_string()]).unwrap(), before);
        assert_eq!(heard.lock().unwrap().scored.len(), 1, "the model reads the talk once");
    }

    #[test]
    fn a_talk_is_only_assessed_once_it_is_over_and_counts_nothing_without_a_word() {
        let service = demo();
        let session = service.start_session("street-food").unwrap();
        let still_going = service.assess_session(&session.id).unwrap_err();
        assert_eq!(still_going.to_string(), "This talk is still going.");
        service.complete_session(&session.id).unwrap();
        let assessment = service.assess_session(&session.id).unwrap();
        assert!(!assessment.scored);
        assert_eq!((assessment.advanced, assessment.skills.len()), (None, 0));
    }

    #[test]
    fn without_a_model_a_talk_is_kept_but_never_scored() {
        let service = demo();
        let assessment = talk_on(&service, "street-food");
        assert!(!assessment.scored, "demo mode has no judge");
        assert_eq!(assessment.standing.percent, 0);
    }

    #[test]
    fn the_level_map_marks_each_level_and_every_skill_behind_the_learner() {
        let service = demo();
        place_at(&service, "A2", 3);
        let levels = service.levels().unwrap();
        assert_eq!(levels.len(), 6);
        let states: Vec<LevelState> = levels.iter().map(|level| level.state).collect();
        use LevelState::*;
        assert_eq!(states, [Done, Done, Current, Next, Locked, Locked]);
        assert_eq!(levels.iter().map(|level| level.percent).collect::<Vec<_>>(), [100, 100, 40, 0, 0, 0]);
        let current = &levels[2];
        assert_eq!((current.number, current.name.as_str()), (3, "Finding My Voice"));
        assert!(current.steps[..2].iter().all(|step| step.skills.iter().all(|skill| skill.passed)));
        assert!(current.steps[2..].iter().all(|step| step.skills.iter().all(|skill| !skill.passed)));
        assert!(levels[0].steps.iter().all(|step| step.skills.iter().all(|skill| skill.passed)));
        assert!(current.steps[0].skills[0].text.starts_with("I "));
        // No CEFR code anywhere the window reads.
        let json = serde_json::to_string(&levels).unwrap();
        for code in ["\"A0\"", "\"A2\"", "\"B1\"", "\"C1\""] {
            assert!(!json.contains(code), "{code} leaked");
        }
        // Nor in a skill's "I can …" line, which the page shows under its
        // name (Ella Mobile #858): the level goes by its name there too.
        for code in ["A0", "A1", "A2", "B1", "B2", "C1"] {
            assert!(!json.contains(&format!(" {code} ")), "{code} leaked in a line");
        }
        let speaking_freely = &levels[3].steps[4];
        assert!(speaking_freely
            .skills
            .iter()
            .any(|skill| skill.text == "I can use all Almost Fluent grammar structures accurately with very few errors."));
    }

    /// Keeps these skills' progress, as a talk's assessment does.
    fn give(service: &AppService, skills: Vec<SkillProgress>) {
        let session = service.start_placement().unwrap();
        service.complete_session(&session.id).unwrap();
        service
            .database
            .commit_assessment(&session.id, |_| {
                Ok(AssessmentWrite {
                    skills,
                    position: None,
                    placed: false,
                    assessment: "null".into(),
                    counted: false,
                })
            })
            .unwrap();
    }

    #[test]
    fn each_skill_on_the_level_map_says_where_it_stands_and_the_talks_it_showed_in() {
        use crate::{curriculum::Strand, domain::SkillStanding::*};
        let service = demo();
        place_at(&service, "A1", 2);
        // A talk the learner spoke in, and one they left without a word.
        let spoken = service.start_session("street-food").unwrap();
        service.send_text_turn(&spoken.id, "Yesterday I watched a film").unwrap();
        service.complete_session(&spoken.id).unwrap();
        let aimed = service.database.session_curriculum(&spoken.id).unwrap().target_skill.unwrap();
        let silent = service.start_session("booking-a-cab").unwrap();
        service.complete_session(&silent.id).unwrap();
        let left = service.database.session_curriculum(&silent.id).unwrap().target_skill.unwrap();
        assert_ne!(left, aimed, "the last aim is held back");

        // Of the step's other two, one passed on two topics (a third since
        // retired), and one a talk partner's goal showed once, which is short
        // of what passing asks of vocabulary or fluency.
        let step = progress::step_skills(&Position::new("A1", 2));
        let rest: Vec<&progress::Placed> =
            step.iter().filter(|placed| placed.key != aimed && placed.key != left).collect();
        let once = rest.iter().find(|placed| placed.skill.strand != Strand::Grammar).unwrap();
        let owned = rest.iter().find(|placed| placed.key != once.key).unwrap();
        give(
            &service,
            vec![
                SkillProgress {
                    mastery: 0.8,
                    sightings: 2,
                    topics: vec!["street-food".into(), "a-topic-since-retired".into(), "booking-a-cab".into()],
                    ..SkillProgress::fresh(&owned.key)
                },
                SkillProgress {
                    mastery: 0.38,
                    sightings: 1,
                    topics: vec!["market-cloth-price".into()],
                    ..SkillProgress::fresh(&once.key)
                },
            ],
        );

        let levels = service.levels().unwrap();
        let skill = |key: &str| {
            let (level, step, skill) = curriculum::skill_at(key).unwrap();
            let index = curriculum::level_index(&level.code).unwrap();
            levels[index].steps[usize::from(step.number) - 1]
                .skills
                .iter()
                .find(|view| view.label == skill.label)
                .unwrap()
                .clone()
        };
        let owned = skill(&owned.key);
        assert_eq!((owned.passed, owned.standing), (true, Done));
        assert_eq!(owned.topics, ["Street food stories", "Booking a cab"]);
        let once = skill(&once.key);
        assert_eq!((once.passed, once.standing), (false, Shown));
        assert_eq!(once.topics, ["Talk a stall price down"]);
        assert_eq!(skill(&aimed).standing, Practising);
        assert_eq!(skill(&left).standing, NotStarted, "a talk left without a word practised nothing");
        assert!(skill(&left).topics.is_empty());
        // Behind the learner, everything is done; above them, nothing started.
        assert!(levels[1].steps[0].skills.iter().all(|view| view.standing == Done));
        assert!(levels[2].steps[0].skills.iter().all(|view| view.standing == NotStarted));
        let json = serde_json::to_string(&levels[1].steps[1]).unwrap();
        assert!(json.contains(r#""standing":"not_started""#), "{json}");
        assert!(json.contains(r#""topics":["Talk a stall price down"]"#), "{json}");

        // Each bar is how far towards passing: full once passed or behind
        // them, mastery against the owned mark for one shown once (0.38 of
        // 0.75), and empty for one not shown.
        assert_eq!(owned.towards_passing, 100);
        assert_eq!(once.towards_passing, 51);
        assert_eq!(skill(&aimed).towards_passing, 0);
        assert!(levels[1].steps[0].skills.iter().all(|view| view.towards_passing == 100));

        // Ella works on one skill, the one the next talk would aim at, and
        // never on one already passed.
        let focused: Vec<&LevelSkillView> = levels
            .iter()
            .flat_map(|level| level.steps.iter().flat_map(|step| step.skills.iter()))
            .filter(|view| view.ellas_focus)
            .collect();
        assert_eq!(focused.len(), 1, "{focused:?}");
        let next = service.choose_target(&Position::new("A1", 2)).unwrap().unwrap();
        assert_eq!(focused[0].label, curriculum::skill_at(&next).unwrap().2.label);
        assert!(!focused[0].passed);
    }

    #[test]
    fn home_counts_down_the_talks_to_ellas_next_lesson() {
        let service = demo();
        let home = service.bootstrap().unwrap();
        assert_eq!(home.lesson, None);
        assert_eq!(home.talks_to_lesson, Some(lesson::LESSON_AFTER), "no talk counted yet");
    }

    /// The whole flow against a real model: a placement chat that the model
    /// ends by its own judgement, the level it reads, and a talk it scores.
    /// Needs a llama-server with Ella's model at `ELLA_LLM_BASE_URL`:
    ///
    /// ELLA_LLM_BASE_URL=http://127.0.0.1:39191/v1 cargo test --lib live_model -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_model_places_the_learner_and_scores_a_talk() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        assert!(std::env::var("ELLA_LLM_BASE_URL").is_ok(), "point ELLA_LLM_BASE_URL at llama-server");
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        let service = AppService::new(
            Database::in_memory().unwrap(),
            Box::new(LocalEngine::from_environment(EnginePaths::default())),
        );
        service.save_learner("Asha", Some(16)).unwrap();

        // Answers a confident intermediate speaker might give, climbing as
        // the questions do.
        let answers = [
            "Hi Ella! My day was quite busy. I went to college in the morning and after that I helped my father in his shop.",
            "I live with my parents and my younger brother in Nagpur. My brother is twelve and he is crazy about cricket.",
            "Last weekend we visited my aunt in Pune. We took the train, and in the evening we walked by the river and ate pani puri.",
            "I think online classes are useful, but I prefer the classroom, because I can ask questions and discuss things with my friends.",
            "If I could change one thing in my city, I would build more libraries, because many students have no quiet place to study.",
            "My favourite place is my grandmother's village. There are mango trees everywhere, and in summer the whole house smells of fresh mangoes.",
            "I would like to become a software engineer, because I enjoy solving problems and I want to build apps that help farmers.",
            "When I feel stressed, I usually go for a long walk or listen to old Hindi songs, and that helps me calm down.",
            "Honestly, I think social media has good and bad sides. It connects people, but it also wastes a lot of our time.",
            "Next year I hope to do an internship in Bangalore, so I am practising English to feel confident in interviews.",
            "I have been learning English since school, but speaking was always difficult for me because I felt shy.",
            "Thank you, Ella. I really enjoyed talking with you today.",
        ];
        let placement = service.start_placement().unwrap();
        println!("Ella: {}", placement.messages[0].content);
        let mut closed_after = None;
        for (index, answer) in answers.iter().enumerate() {
            let turn = service.send_text_turn(&placement.id, answer).unwrap();
            println!("Asha: {answer}\nElla: {}", turn.ella_message.content);
            if turn.session_summary.is_some() {
                closed_after = Some(index as u32 + 1);
                break;
            }
        }
        let answers_heard = closed_after.expect("the placement closed within twelve answers");
        println!("-- placement closed after {answers_heard} answers");
        assert!((progress::PLACEMENT_MIN_TURNS..=progress::PLACEMENT_MAX_TURNS).contains(&answers_heard));
        let placed = service.assess_session(&placement.id).unwrap();
        println!("-- placed: {:?}", placed);
        assert!(placed.standing.placed && placed.scored);
        assert_eq!(placed.standing.step, 1);

        let talk = service.start_session("street-food").unwrap();
        let target = service.database.session_curriculum(&talk.id).unwrap().target_skill;
        println!("-- the talk aims at {target:?}\nElla: {}", talk.messages[0].content);
        for answer in [
            "Yesterday I ate vada pav near the railway station. It was spicy and crispy, and it cost only fifteen rupees.",
            "The stall belongs to an old man who has been selling it for twenty years. He always adds extra chutney for students.",
            "I would recommend it to anyone who visits Mumbai, because it tastes better than anything in a fancy restaurant.",
        ] {
            let turn = service.send_text_turn(&talk.id, answer).unwrap();
            println!("Asha: {answer}\nElla: {}", turn.ella_message.content);
        }
        service.complete_session(&talk.id).unwrap();
        let scored = service.assess_session(&talk.id).unwrap();
        println!("-- talk assessed: {:?}", scored);
        assert!(scored.scored, "the model's scores were read");
    }

    /// The recap's notes against a real model: a talk with mistakes in it
    /// gets one fix, quoted from what was said, and a fluent one gets none.
    /// Needs the same llama-server as the test above:
    ///
    /// ELLA_LLM_BASE_URL=http://127.0.0.1:39191/v1 cargo test --lib live_model -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_model_writes_the_recaps_notes() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        assert!(std::env::var("ELLA_LLM_BASE_URL").is_ok(), "point ELLA_LLM_BASE_URL at llama-server");
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        let service = AppService::new(
            Database::in_memory().unwrap(),
            Box::new(LocalEngine::from_environment(EnginePaths::default())),
        );
        service.save_learner("Aarav", Some(13)).unwrap();
        let notes_for = |answers: &[&str]| {
            let talk = service.start_session("street-food").unwrap();
            for answer in answers {
                service.send_text_turn(&talk.id, answer).unwrap();
            }
            service.complete_session(&talk.id).unwrap();
            let started = Instant::now();
            let assessment = service.assess_session(&talk.id).unwrap();
            println!("-- assessed in {:?}: {:?}", started.elapsed(), assessment.notes);
            assessment.notes.expect("long enough for notes")
        };

        let answers = [
            "My school is very big and it have a big playground",
            "We plays football in lunch time and my friend Rahul is best player",
            "I like maths because the teacher explain very nicely",
        ];
        let notes = notes_for(&answers);
        assert!(notes.checked, "the correction was read");
        let fix = notes.fix.expect("a talk with four mistakes has a fix");
        assert!(
            answers.iter().any(|answer| answer.to_lowercase().contains(&fix.said.to_lowercase())),
            "{:?} is not what Aarav said",
            fix.said
        );

        let fluent = notes_for(&[
            "Nothing much, just chilled at home and watched a movie with my cousins",
            "It was an old Shah Rukh film, I don't remember the name but it was really funny",
            "Yeah, sometimes. My dad loves them so we end up watching a lot",
        ]);
        assert!(fluent.checked);
        assert_eq!(fluent.fix, None, "nothing to fix in a fluent talk");
    }

    /// The first answer of a chore opened while the talk before it is still
    /// being scored, as a learner who goes straight on from the recap meets
    /// it, twice: the second time the chore has been talked before. Against a
    /// llama-server held to one CPU thread, about a classroom laptop's speed,
    /// with its saved slots where Ella can see them:
    ///
    /// ELLA_LLM_BASE_URL=http://127.0.0.1:39191/v1 ELLA_LLM_SLOT_DIR=<its --slot-save-path> \
    ///   cargo test --lib live_model_a_chore_opened -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_model_a_chore_opened_while_the_talk_before_is_scored() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        assert!(std::env::var("ELLA_LLM_BASE_URL").is_ok(), "point ELLA_LLM_BASE_URL at llama-server");
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        let service = Arc::new(AppService::new(
            Database::in_memory().unwrap(),
            Box::new(LocalEngine::from_environment(EnginePaths::default())),
        ));
        service.save_learner("Asha", Some(16)).unwrap();
        for round in 1..=2 {
            let talk = service.start_session("street-food").unwrap();
            for answer in [
                "Yesterday I ate vada pav near the railway station. It was spicy and crispy.",
                "The stall belongs to an old man who has been selling it for twenty years.",
                "I would recommend it to anyone, because it tastes better than a fancy restaurant.",
            ] {
                service.send_text_turn(&talk.id, answer).unwrap();
            }
            service.complete_session(&talk.id).unwrap();
            let ended = Instant::now();
            let scoring = {
                let service = Arc::clone(&service);
                thread::spawn(move || {
                    let scored = service.assess_session(&talk.id).is_ok();
                    (scored, ended.elapsed())
                })
            };
            // A moment on the recap, then a chore; Ella's opening line, then
            // the learner's answer.
            thread::sleep(std::time::Duration::from_secs(3));
            let chore = service.start_chore("market-cloth-price").unwrap();
            thread::sleep(std::time::Duration::from_secs(8));
            let asked = Instant::now();
            let turn = service
                .send_text_turn(&chore.id, "Hello uncle, how much is this blue cotton cloth?")
                .unwrap();
            let waited = asked.elapsed();
            let timings = turn.timings.expect("a turn is timed");
            service.complete_session(&chore.id).unwrap();
            let (scored, took) = scoring.join().unwrap();
            println!(
                "== round {round}: the chore's first answer waited {:.1} s for its first token \
                 and {:.1} s in all; the talk before it was scored ({scored}) {:.1} s after it ended",
                timings.llm_ttft_ms.unwrap_or_default() as f64 / 1_000.0,
                waited.as_secs_f64(),
                took.as_secs_f64(),
            );
        }
    }

    /// A topic got ready the way Home's "Today's talk" is, while nothing else
    /// wants the model, then opened: its warm-up restores what was got ready,
    /// and the first answer waits only for the aim and the opening. Against
    /// the same llama-server as the test above, with an empty slot directory.
    #[test]
    #[ignore]
    fn live_model_a_topic_got_ready_ahead_opens_without_its_wait() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        let slots = std::path::PathBuf::from(std::env::var("ELLA_LLM_SLOT_DIR").expect("point ELLA_LLM_SLOT_DIR at the server's slots"));
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        let service = AppService::new(
            Database::in_memory().unwrap(),
            Box::new(LocalEngine::from_environment(EnginePaths::default())),
        );
        service.save_learner("Asha", Some(16)).unwrap();
        let topic = find_topic("booking-a-cab").unwrap();
        let kept = || {
            std::fs::read_dir(&slots)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("ella-topic-"))
                .count()
        };
        let before = kept();
        let asked = Instant::now();
        service.engine.prepare(&NextTalk::Topic {
            learner_name: "Asha".into(),
            topic_id: topic.id.clone(),
            topic_label: topic.label.clone(),
            level: curriculum::start().level,
        });
        while kept() == before {
            assert!(asked.elapsed() < std::time::Duration::from_secs(300), "never got ready");
            thread::sleep(std::time::Duration::from_millis(250));
        }
        println!("== got ready in {:.1} s", asked.elapsed().as_secs_f64());

        let talk = service.start_session(&topic.id).unwrap();
        thread::sleep(std::time::Duration::from_secs(8));
        let turn = service.send_text_turn(&talk.id, "I need to go to the railway station, please.").unwrap();
        let timings = turn.timings.expect("a turn is timed");
        println!(
            "== its first answer waited {:.1} s for its first token",
            timings.llm_ttft_ms.unwrap_or_default() as f64 / 1_000.0
        );
    }

    /// Three of Ella's lessons, each to its goodbye, with a learner who gets
    /// it wrong first, gets it right, answers in a word, explains the pattern
    /// and says what they learned: grammar on a stuck skill, vocabulary that
    /// builds on two good talks, and fluency after talks where nothing grew.
    /// Prints each lesson, Ella's mark on every answer, and how long each
    /// reply took; there is no right wording to assert. Against the cloud,
    /// with the laptop's server pointed somewhere that does not answer:
    ///
    /// ELLA_CLOUD=on ELLA_CLOUD_TOKEN_FILE=<a file of its own> ELLA_LLM_BASE_URL=http://127.0.0.1:9/v1 \
    ///   cargo test --lib live_model_teaches -- --ignored --nocapture
    ///
    /// or against llama-server alone, as above with its own address.
    #[test]
    #[ignore]
    fn live_model_teaches_three_lessons() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        assert!(std::env::var("ELLA_LLM_BASE_URL").is_ok(), "point ELLA_LLM_BASE_URL at llama-server");
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        let lessons: [(&str, u8, &str, Option<&[&str]>, [&str; 8]); 3] = [
            (
                "A2",
                1,
                "U1-GRA-01",
                None,
                [
                    "I live in Pune since five years.",
                    "I have lived in Pune for five years.",
                    "I have eaten vada pav many times there.",
                    "Yes.",
                    "I have been to the market today with my mother.",
                    "Because it started before and it is still true now.",
                    "I learned to say have and the third form for things that are still true.",
                    "Bye Ella, thank you!",
                ],
            ),
            (
                "B1",
                1,
                "U1-VOC-02",
                Some(&["Second conditional", "Complex ideas"]),
                [
                    "Last year I did a decision to study engineering.",
                    "I made a decision to study engineering.",
                    "When I travel alone I take a risk sometimes.",
                    "Pay attention.",
                    "My teacher always tells us to pay attention in class.",
                    "Because make a decision sounds natural, and do a decision does not.",
                    "I learned that some words go together, like make a decision and take a risk.",
                    "Okay, see you!",
                ],
            ),
            (
                "A2",
                2,
                "U2-FLU-01",
                Some(&[]),
                [
                    "Last week I went to my cousin wedding.",
                    "First we reached the hall, then we ate, and after that we danced.",
                    "It was fun.",
                    "My uncle fell down while dancing and everyone laughed, and now we tell that story every time we meet.",
                    "Yes.",
                    "I said what happened first and what happened next.",
                    "I learned to tell a story in order, with first, then and in the end.",
                    "Thank you Ella.",
                ],
            ),
        ];
        for (level, step, skill_id, strengths, answers) in lessons {
            let service = AppService::new(
                Database::in_memory().unwrap(),
                Box::new(LocalEngine::from_environment(EnginePaths::default())),
            );
            service.save_learner("Aarav", Some(15)).unwrap();
            place_at(&service, level, step);
            let key = curriculum::skill_key(level, skill_id);
            match strengths {
                // Stuck: missed in two talks running.
                None => give(&service, vec![SkillProgress { misses: 2, ..SkillProgress::fresh(&key) }]),
                // Two talks that counted, the newer keeping the skill.
                Some(grew) => {
                    for keep in [None, Some(key.clone())] {
                        let session = service.start_placement().unwrap();
                        service.complete_session(&session.id).unwrap();
                        let skills: Vec<serde_json::Value> =
                            grew.iter().map(|label| serde_json::json!({"label": label, "count": 1})).collect();
                        service
                            .database
                            .commit_assessment_then(
                                &session.id,
                                |_| {
                                    Ok(AssessmentWrite {
                                        skills: Vec::new(),
                                        position: None,
                                        placed: false,
                                        assessment: serde_json::json!({ "skills": skills }).to_string(),
                                        counted: true,
                                    })
                                },
                                move |_| Ok(keep),
                            )
                            .unwrap();
                    }
                }
            }
            let offered = service.bootstrap().unwrap().lesson.expect("a lesson is ready");
            println!("\n=== {level} step {step}: {} — {}", offered.title, offered.detail);
            let started = Instant::now();
            let lesson = service.start_lesson().unwrap();
            assert_eq!(service.database.session_curriculum(&lesson.id).unwrap().target_skill.as_deref(), Some(key.as_str()));
            println!("  [{:>5.1} s] ella     {}", started.elapsed().as_secs_f64(), lesson.messages[0].content);
            for answer in answers {
                println!("              learner  {answer}");
                let asked = Instant::now();
                let turn = service.send_text_turn(&lesson.id, answer).unwrap();
                let reply = &turn.ella_message.content;
                assert!(!reply.contains('['), "a mark was said: {reply}");
                let judged = service.database.lesson_judgements(&lesson.id).unwrap();
                let mark = match judged.get(&turn.learner_message.id) {
                    Some(true) => "USED    ",
                    Some(false) => "NOT USED",
                    None => "unmarked",
                };
                println!("  [{:>5.1} s] {mark} {reply}", asked.elapsed().as_secs_f64());
                if turn.session_summary.is_some() {
                    println!("  -- closed after answer {}", turn.learner_message.turn);
                    break;
                }
            }
        }
    }

    /// Five of Ella's lessons on the laptop's model alone, each to its
    /// goodbye, with a learner who gets it wrong, gets it right, answers in a
    /// word and wanders off it, and the mark a teacher would give each
    /// answer. Prints each lesson and how it went: marks that agree with the
    /// teacher's, praise for a miss, a miss said back, a question asked
    /// again, and how long each reply would take on the slowest tester's
    /// laptop (2026-10-14: 18 prompt tokens a second read, 6.7 written).
    /// Against llama-server alone, with the cloud off:
    ///
    /// ELLA_LLM_BASE_URL=http://127.0.0.1:39291/v1 ELLA_LLM_SLOT_DIR=<its --slot-save-path> \
    ///   cargo test --lib live_laptop_teaches -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_laptop_teaches_five_lessons() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        assert!(std::env::var("ELLA_LLM_BASE_URL").is_ok(), "point ELLA_LLM_BASE_URL at llama-server");
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        // (level, step, skill, the learner's answers with the mark a teacher gives each)
        let lessons: [(&str, u8, &str, [(&str, bool); 7]); 5] = [
            (
                "A2",
                1,
                "U1-GRA-01",
                [
                    ("I live in Pune since five years.", false),
                    ("I have lived in Pune for five years.", true),
                    ("Yes.", false),
                    ("I have visited Mumbai two times with my family.", true),
                    ("My father works in a bank.", false),
                    ("I have never seen snow in my life.", true),
                    ("I learned to say have and the third form for things that are still true.", false),
                ],
            ),
            (
                "A2",
                1,
                "U1-VOC-02",
                [
                    ("My phone is very old.", false),
                    ("My old phone was on its last legs.", true),
                    ("Without phone I will feel bored.", false),
                    ("It was a piece of cake to live without my phone for one day.", true),
                    ("No.", false),
                    ("I was over the moon when I got a new phone.", true),
                    ("I learned some idioms like piece of cake and over the moon.", false),
                ],
            ),
            (
                "A2",
                3,
                "U3-GRA-01",
                [
                    ("If it rain tomorrow I stay home.", false),
                    ("If it rains tomorrow, I will stay at home.", true),
                    ("I like summer more than winter.", false),
                    ("If I get good marks, my mother will be happy.", true),
                    ("Okay.", false),
                    ("If I finish my homework early, I will play cricket.", true),
                    ("I learned to say if and then will for something that can happen.", false),
                ],
            ),
            (
                "A2",
                2,
                "U2-FLU-01",
                [
                    ("Last week I went to my cousin wedding.", false),
                    ("First we reached the hall, then we ate, and after that we danced, and I still remember it now.", true),
                    ("It was fun.", false),
                    ("My uncle fell down while dancing and everyone laughed, and now we tell that story every time we meet.", true),
                    ("Yes.", false),
                    ("When I was small I lived in a village, but now I live in Pune and I miss my village.", true),
                    ("I learned to tell a story in order and join the past with now.", false),
                ],
            ),
            (
                "B1",
                1,
                "U1-VOC-02",
                [
                    ("Last year I did a decision to study engineering.", false),
                    ("I made a decision to study engineering.", true),
                    ("Online is good because I can learn from home.", false),
                    ("Pay attention.", false),
                    ("In class I always pay attention to the teacher.", true),
                    ("Sometimes I take a risk and try new things.", true),
                    ("I learned that some words go together, like make a decision and take a risk.", false),
                ],
            ),
        ];
        let praise = ["well done", "nice one", "good job", "great", "excellent", "brilliant", "perfect", "awesome", "wonderful"];
        let words = |text: &str| -> Vec<String> {
            text.split_whitespace()
                .map(|word| word.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase())
                .filter(|word| !word.is_empty())
                .collect()
        };
        let (mut agreed, mut judged_all, mut praised_misses, mut echoes, mut repeats) = (0, 0, 0, 0, 0);
        let mut waits: Vec<f64> = Vec::new();
        for (level, step, skill_id, answers) in lessons {
            let service = AppService::new(
                Database::in_memory().unwrap(),
                Box::new(LocalEngine::from_environment(EnginePaths::default())),
            );
            service.save_learner("Aarav", Some(15)).unwrap();
            place_at(&service, level, step);
            let key = curriculum::skill_key(level, skill_id);
            give(&service, vec![SkillProgress { misses: 2, ..SkillProgress::fresh(&key) }]);
            let offered = service.bootstrap().unwrap().lesson.expect("a lesson is ready on the laptop");
            println!("\n=== {level} step {step}: {}", offered.title);
            let lesson = service.start_lesson().unwrap();
            println!("            ella     {}", lesson.messages[0].content);
            let mut questions: Vec<Vec<String>> = Vec::new();
            if let Some(question) = crate::infrastructure::engines::trailing_question(&lesson.messages[0].content) {
                questions.push(words(question));
            }
            for (answer, used) in answers {
                println!("            learner  {answer}");
                let turn = service.send_text_turn(&lesson.id, answer).unwrap();
                let reply = turn.ella_message.content.clone();
                assert!(!reply.contains('['), "a mark was said: {reply}");
                let event = crate::telemetry::written()
                    .into_iter()
                    .rev()
                    .find(|event| event["event"] == "ella_turn_latency")
                    .unwrap();
                let runs = event["llm_runs"].as_array().cloned().unwrap_or_default();
                let read: f64 = runs.iter().filter_map(|run| run["prompt_evaluated"].as_f64()).sum();
                let written: f64 = runs.iter().filter_map(|run| run["gen_tokens"].as_f64()).sum();
                let wait = 0.7 + read / 18.0 + written / 6.7;
                waits.push(wait);
                let mark = service.database.lesson_judgements(&lesson.id).unwrap().get(&turn.learner_message.id).copied();
                judged_all += 1;
                let agrees = mark == Some(used);
                agreed += usize::from(agrees);
                let lower = reply.to_lowercase();
                let praised = praise.iter().any(|word| lower.starts_with(word));
                let praised_miss = !used && praised;
                praised_misses += usize::from(praised_miss);
                let said = words(answer);
                let echo = !used && said.len() >= 3 && words(&reply).windows(said.len()).any(|window| window == said);
                echoes += usize::from(echo);
                let repeat = crate::infrastructure::engines::trailing_question(&reply).map(words).is_some_and(|asking| {
                    let repeated = questions.iter().any(|before| {
                        let shared = asking.iter().filter(|word| before.contains(word)).count();
                        shared * 4 >= asking.len().max(before.len()) * 3
                    });
                    questions.push(asking);
                    repeated
                });
                repeats += usize::from(repeat);
                let flags = [(agrees, "mark?"), (!praised_miss, "praised a miss"), (!echo, "said it back"), (!repeat, "asked again")]
                    .iter()
                    .filter(|(fine, _)| !fine)
                    .map(|(_, what)| *what)
                    .collect::<Vec<_>>()
                    .join(", ");
                let mark = match mark {
                    Some(true) => "USED    ",
                    Some(false) => "NOT USED",
                    None => "unmarked",
                };
                println!("  [{wait:>4.1} s] {mark} {reply}{}", if flags.is_empty() { String::new() } else { format!("   <-- {flags}") });
                if turn.session_summary.is_some() {
                    println!("  -- closed after answer {}", turn.learner_message.turn);
                    break;
                }
            }
        }
        waits.sort_by(f64::total_cmp);
        println!(
            "\nmarks agreeing with the teacher's {agreed}/{judged_all}; praised a miss {praised_misses}; said a miss back \
             {echoes}; asked again {repeats}; on the classroom laptop a reply takes {:.1} s at the median, {:.1} s at most",
            waits[waits.len() / 2],
            waits[waits.len() - 1]
        );
    }

    #[test]
    fn nobody_signed_in_has_no_level_map_and_no_placement() {
        let service = demo();
        service.log_out().unwrap();
        assert!(service.levels().is_err());
        assert!(service.start_placement().is_err());
    }
}

/// How a chore with a ledger ends.
#[cfg(test)]
mod deal_tests {
    use super::*;
    use crate::{
        domain::EngineStatus,
        infrastructure::{
            database::Database,
            engines::{DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };

    /// A character who either agrees to whatever was said, the way a haggle
    /// closes, or answers without agreeing.
    struct Character {
        agrees: bool,
    }

    impl TutorEngine for Character {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
            DemoEngine.opening(topic, learner_name, pitch)
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            let reply = GeneratedReply::plain("Alright, alright. Take it at that price.".into(), 1.0, 1.0);
            Ok(GeneratedReply {
                signal: self.agrees.then_some(TurnSignal::Deal),
                ..reply
            })
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    fn haggle(agrees: bool) -> (AppService, Session) {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(Character { agrees }));
        service.save_learner("Asha", Some(14)).unwrap();
        let chore = service.start_chore("market-cloth-price").unwrap();
        (service, chore)
    }

    #[test]
    fn a_deal_ends_the_talk_on_the_characters_agreement() {
        let (service, chore) = haggle(true);
        let turn = service.send_text_turn(&chore.id, "Okay, I will take it at that price.").unwrap();
        assert!(turn.ledger.as_ref().is_some_and(|ledger| ledger.agreed));
        let summary = turn.session_summary.expect("the deal closes the talk");
        assert!(summary.chore.is_some_and(|recap| recap.agreed), "the recap says they agreed");
        assert_eq!(service.get_session(&chore.id).unwrap().status, "complete");
        assert!(
            service.send_text_turn(&chore.id, "Thank you.").is_err(),
            "nothing more is said in a talk that has ended"
        );
    }

    #[test]
    fn a_turn_without_a_deal_leaves_the_talk_open() {
        let (service, chore) = haggle(false);
        let turn = service.send_text_turn(&chore.id, "That is too much for me.").unwrap();
        assert!(turn.session_summary.is_none());
        assert_eq!(service.get_session(&chore.id).unwrap().status, "active");
    }
}

/// What the window is sent while a reply is spoken, and when.
#[cfg(test)]
mod speech_release_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use crate::{
        domain::EngineStatus,
        infrastructure::{
            database::Database,
            engines::{DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };

    /// Says every line sentence by sentence, as a resident Piper does.
    struct Voiced;

    impl TutorEngine for Voiced {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
            DemoEngine.opening(topic, learner_name, pitch)
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            Ok(GeneratedReply::plain(
                "That sounds fun. What did you eat there?".into(),
                1.0,
                1.0,
            ))
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
        fn speak(&self, text: &str, speech: Option<Arc<dyn SpeechSink>>) -> EllaResult<SynthesizedAudio> {
            let sentences: Vec<&str> = text.split_inclusive(". ").map(str::trim).collect();
            if let Some(sink) = &speech {
                for (index, sentence) in sentences.iter().enumerate() {
                    sink.segment(SpeechSegment {
                        index: index as u32,
                        text: (*sentence).to_owned(),
                        audio: AudioPayload { mime_type: "audio/wav".into(), base64: String::new() },
                        ready_ms: 1.0,
                        words: Vec::new(),
                        phonemes: Vec::new(),
                    });
                }
            }
            Ok(SynthesizedAudio {
                audio: Some(AudioPayload { mime_type: "audio/wav".into(), base64: String::new() }),
                first_audio_ms: Some(1.0),
                completion_ms: Some(2.0),
                words: Vec::new(),
                phonemes: Vec::new(),
                segments: if speech.is_some() { sentences.len() as u32 } else { 0 },
            })
        }
    }

    #[derive(Default)]
    struct Window(Mutex<Vec<SpeechStreamEvent>>);

    impl SpeechBroadcast for Window {
        fn speak(&self, event: SpeechStreamEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    fn voiced() -> AppService {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(Voiced));
        service.save_learner("Asha", Some(14)).unwrap();
        service
    }

    #[test]
    fn a_reply_reaches_the_window_with_its_whole_text_on_the_first_sentence() {
        let service = voiced();
        let window = Arc::new(Window::default());
        service.set_speech_broadcast(window.clone());
        let session = service.start_session("street-food").unwrap();
        service.speak_opening(&session.id).unwrap();
        let result = service.send_text_turn(&session.id, "I ate bhel puri.").unwrap();

        assert_eq!(result.streamed_segments, 2, "the window is already playing it");
        let events = window.0.lock().unwrap();
        assert!(
            events.iter().filter(|event| event.turn == 0).all(|event| event.reply.is_none()),
            "the opening is on screen already"
        );
        let reply: Vec<_> = events.iter().filter(|event| event.turn == 1).collect();
        assert_eq!(reply.iter().map(|event| event.index).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(reply[0].reply.as_deref(), Some(result.ella_message.content.as_str()));
        assert_eq!(reply[1].reply, None, "the text goes once");
        let timings = result.timings.unwrap();
        assert!(timings.speech_ms.unwrap() <= timings.total_ms);
    }

    #[test]
    fn without_a_window_a_reply_comes_back_whole() {
        let service = voiced();
        let session = service.start_session("street-food").unwrap();
        let result = service.send_text_turn(&session.id, "I ate bhel puri.").unwrap();

        assert_eq!(result.streamed_segments, 0);
        assert!(result.audio.is_some(), "the recording is played instead");
        let timings = result.timings.unwrap();
        assert_eq!(timings.speech_ms, Some(timings.total_ms), "she speaks when the turn returns");
    }

    /// A sentence of audio the test engines below hand the window: real WAV,
    /// so a reply's recording can be put together from its sentences.
    fn clip(index: u32, text: &str) -> SpeechSegment {
        let pcm: Vec<u8> = (0..220_i16).flat_map(i16::to_le_bytes).collect();
        SpeechSegment {
            index,
            text: text.to_owned(),
            audio: AudioPayload {
                mime_type: "audio/wav".into(),
                base64: base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    crate::infrastructure::audio::raw_pcm_to_wav(&pcm, 22_050, 1),
                ),
            },
            ready_ms: 1.0,
            words: text
                .split_whitespace()
                .enumerate()
                .map(|(at, word)| WordSpan { text: word.to_owned(), start_ms: at as f64, end_ms: at as f64 + 1.0 })
                .collect(),
            phonemes: Vec::new(),
        }
    }

    /// A laptop reply with early speech, as `LocalEngine` gives a free
    /// talk's: `early` reaches the window while the reply is still being
    /// written, and `text` is the reply the engine settles on
    /// afterwards, which a rewrite or a dropped question can change. With
    /// `fails`, the model stops answering once the early sentences are out.
    struct Early {
        early: &'static [&'static str],
        text: &'static str,
        fails: bool,
        /// Whether `text` is a rewrite, as `GeneratedReply::regenerated` says.
        rewritten: bool,
        piper: AfterEarly,
    }

    /// What Piper can still do once the early sentences are out.
    enum AfterEarly {
        /// Stays resident and streams the rest sentence by sentence.
        Resident,
        /// Was set aside: the rest comes back as one recording, from a Piper
        /// started for it, and nothing streams.
        SetAside,
        /// Streams this many sentences of the rest, breaks, and records the
        /// whole of what it was given instead, as `speak_in_sentences` does;
        /// from then on it is set aside.
        BreaksAfter(usize, AtomicBool),
        /// Cannot say anything more.
        Gone,
    }

    impl TutorEngine for Early {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
            DemoEngine.opening(topic, learner_name, pitch)
        }
        fn reply(&self, request: &TutorRequest) -> EllaResult<GeneratedReply> {
            self.reply_speaking(request, None)
        }
        fn reply_speaking(
            &self,
            _: &TutorRequest,
            early: Option<Arc<dyn SpeechSink>>,
        ) -> EllaResult<GeneratedReply> {
            if let Some(sink) = &early {
                for (index, sentence) in self.early.iter().enumerate() {
                    sink.segment(clip(index as u32, sentence));
                }
            }
            if self.fails {
                return Err(EllaError::Engine("the model stopped answering".into()));
            }
            let mut reply = GeneratedReply::plain(self.text.into(), 1.0, 1.0);
            reply.regenerated = self.rewritten;
            Ok(reply)
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
        fn speak(&self, text: &str, speech: Option<Arc<dyn SpeechSink>>) -> EllaResult<SynthesizedAudio> {
            let sentences: Vec<&str> = text
                .split_inclusive(['.', '!', '?'])
                .map(str::trim)
                .filter(|sentence| !sentence.is_empty())
                .collect();
            let whole = clip(0, text);
            let recorded = SynthesizedAudio {
                audio: Some(whole.audio),
                first_audio_ms: Some(1.0),
                completion_ms: Some(2.0),
                words: whole.words,
                phonemes: Vec::new(),
                segments: 0,
            };
            let streams = match &self.piper {
                AfterEarly::Resident => sentences.len(),
                AfterEarly::SetAside => 0,
                AfterEarly::BreaksAfter(sentences, broken) => {
                    if broken.swap(true, Ordering::SeqCst) { 0 } else { *sentences }
                }
                AfterEarly::Gone => {
                    return Ok(SynthesizedAudio { audio: None, words: Vec::new(), ..recorded });
                }
            };
            let Some(sink) = &speech else {
                return Ok(recorded);
            };
            for (index, sentence) in sentences.iter().take(streams).enumerate() {
                sink.segment(clip(index as u32, sentence));
            }
            if streams >= sentences.len() {
                return Ok(SynthesizedAudio { segments: sentences.len() as u32, ..recorded });
            }
            Ok(recorded)
        }
    }

    fn early(engine: Early) -> (AppService, Arc<Window>, String) {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(engine));
        service.save_learner("Asha", Some(14)).unwrap();
        let window = Arc::new(Window::default());
        service.set_speech_broadcast(window.clone());
        let session = service.start_session("street-food").unwrap();
        (service, window, session.id)
    }

    /// The invariant early speech must keep, on every path: the window was
    /// handed each sentence once, in order; what those sentences say, put
    /// together, is exactly the reply that was saved; and the reply's text
    /// came once, either on the first sentence after it was settled or with
    /// the turn itself, every sentence before that saying its text follows.
    fn assert_heard_is_saved(window: &Window, result: &TurnResult) {
        let saved = result.ella_message.content.as_str();
        let events: Vec<SpeechStreamEvent> = window
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.turn == result.ella_message.turn)
            .cloned()
            .collect();
        assert_eq!(
            events.iter().map(|event| event.index).collect::<Vec<_>>(),
            (0..events.len() as u32).collect::<Vec<_>>(),
            "each sentence once, in order"
        );
        assert_eq!(result.streamed_segments as usize, events.len(), "the window is told how many it has");
        let spoken = events.iter().map(|event| event.text.as_str()).collect::<Vec<_>>().join(" ");
        assert_eq!(
            spoken.split_whitespace().collect::<Vec<_>>(),
            saved.split_whitespace().collect::<Vec<_>>(),
            "what she said is what was saved"
        );
        let carrying: Vec<&SpeechStreamEvent> = events.iter().filter(|event| event.reply.is_some()).collect();
        assert!(carrying.len() <= 1, "the text goes once");
        if let Some(event) = carrying.first() {
            assert_eq!(event.reply.as_deref(), Some(saved));
        }
        let settled = events.iter().position(|event| event.reply.is_some()).unwrap_or(events.len());
        assert!(events[..settled].iter().all(|event| event.text_follows), "said before the text was settled");
        assert!(events[settled..].iter().all(|event| !event.text_follows), "said once it was");
    }

    #[test]
    fn a_reply_spoken_whole_after_it_is_saved_keeps_the_invariant() {
        let service = voiced();
        let window = Arc::new(Window::default());
        service.set_speech_broadcast(window.clone());
        let session = service.start_session("street-food").unwrap();
        let result = service.send_text_turn(&session.id, "I ate bhel puri.").unwrap();
        assert_heard_is_saved(&window, &result);
        assert!(window.0.lock().unwrap().iter().all(|event| !event.text_follows));
    }

    #[test]
    fn what_she_said_early_starts_the_reply_and_the_rest_follows_it() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "Oh, yummy! What did you eat there?",
            fails: false,
            rewritten: false,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_eq!(result.ella_message.content, "Oh, yummy! What did you eat there?");
        assert_heard_is_saved(&window, &result);
        assert_eq!(result.streamed_segments, 2);
        let events = window.0.lock().unwrap();
        assert_eq!(events.last().unwrap().reply.as_deref(), Some("Oh, yummy! What did you eat there?"));
        drop(events);
        assert_eq!(
            result.speech_words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" "),
            "Oh, yummy! What did you eat there?",
            "the replay button says all of it, early part included"
        );
        assert!(result.audio.is_some());
        assert!(result.timings.unwrap().speech_ms.is_some());
    }

    #[test]
    fn a_rewrite_after_early_speech_is_saved_after_what_was_already_said() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "That sounds tasty. What else did you try there?",
            fails: false,
            rewritten: true,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_eq!(
            result.ella_message.content,
            "Oh, yummy! That sounds tasty. What else did you try there?",
            "nothing she said is taken back, and nothing unsaid is saved"
        );
        assert_heard_is_saved(&window, &result);
    }

    #[test]
    fn a_rewrite_that_begins_with_what_was_already_said_is_not_said_twice() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "Oh, yummy! I bet it was crispy. What else did you try there?",
            fails: false,
            rewritten: true,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_eq!(result.ella_message.content, "Oh, yummy! I bet it was crispy. What else did you try there?");
        assert_heard_is_saved(&window, &result);
        assert_eq!(result.streamed_segments, 3);
    }

    #[test]
    fn a_reply_said_whole_before_it_settled_gets_its_text_with_the_turn() {
        let (service, window, session) = early(Early {
            early: &["That was kind of you.", "Thank you for telling me."],
            text: "That was kind of you. Thank you for telling me.",
            fails: false,
            rewritten: false,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, "I shared it with my sister.").unwrap();
        assert_eq!(result.ella_message.content, "That was kind of you. Thank you for telling me.");
        assert_heard_is_saved(&window, &result);
        assert!(window.0.lock().unwrap().iter().all(|event| event.reply.is_none()));
        assert_eq!(result.streamed_segments, 2);
        assert!(result.audio.is_some(), "the replay button still has all of it");
    }

    #[test]
    fn a_model_that_fails_after_early_speech_saves_nothing() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "",
            fails: true,
            rewritten: false,
            piper: AfterEarly::Resident,
        });
        let before = service.get_session(&session).unwrap().messages.len();
        assert!(service.send_text_turn(&session, "I ate bhel puri.").is_err());
        assert_eq!(service.get_session(&session).unwrap().messages.len(), before, "the turn is not saved");
        let events = window.0.lock().unwrap();
        assert!(events.iter().filter(|event| event.turn == 1).all(|event| event.text_follows && event.reply.is_none()));
    }
    /// The rest of a reply after its early sentences, as the window got it.
    fn turn_events(window: &Window, turn: u32) -> Vec<SpeechStreamEvent> {
        window.0.lock().unwrap().iter().filter(|event| event.turn == turn).cloned().collect()
    }

    /// One turn of a laptop reply that was written again after `early` was
    /// heard, as the learner's `answer` asked for it: what was saved, which
    /// the window was sent exactly, sentence by sentence.
    fn rewritten_after(early_said: &'static [&'static str], rewrite: &'static str, answer: &str) -> (String, Vec<String>) {
        let (service, window, session) = early(Early {
            early: early_said,
            text: rewrite,
            fails: false,
            rewritten: true,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, answer).unwrap();
        assert_heard_is_saved(&window, &result);
        let said = turn_events(&window, 1).into_iter().map(|event| event.text).collect();
        (result.ella_message.content, said)
    }

    #[test]
    fn a_rewrite_that_tells_the_fare_again_adds_only_its_new_question() {
        // A cab talk on the Mac (2026-11-20): the first try's "Great, it will
        // cost 60 rupees and take about 15 minutes." was heard, then its
        // question was a repeat, and the rewrite told the fare and the time again.
        let (saved, said) = rewritten_after(
            &["Great, it will cost 60 rupees and take about 15 minutes."],
            "Great, I'll pick you up at your home. The fare will be 60 rupees and it should take about \
             15 minutes. Where will you be at 4 PM?",
            "Yes.",
        );
        assert_eq!(saved, "Great, it will cost 60 rupees and take about 15 minutes. Where will you be at 4 PM?");
        assert_eq!(said, ["Great, it will cost 60 rupees and take about 15 minutes.", "Where will you be at 4 PM?"]);
    }

    #[test]
    fn a_rewrite_does_not_react_again_to_an_answer_already_reacted_to() {
        let (saved, said) = rewritten_after(
            &["You did taste it!"],
            "That's good! What did you like best about the pani puri?",
            "Yes.",
        );
        assert_eq!(saved, "You did taste it! What did you like best about the pani puri?");
        assert_eq!(said, ["You did taste it!", "What did you like best about the pani puri?"]);

        let (saved, _) = rewritten_after(
            &["That sounds delicious!"],
            "Pani puri sounds delicious! Where did you get it?",
            "Pani puri.",
        );
        assert_eq!(
            saved, "That sounds delicious! Where did you get it?",
            "\"it\" is the pani puri the learner named, so nothing it needs is left out"
        );
    }

    #[test]
    fn a_rewrite_does_not_praise_again_what_was_already_praised() {
        // The street-food talk on the Mac (2026-11-21), twice: the early
        // "Oh, pani puri sounds delicious!" was heard, and each rewrite
        // opened on more praise before a question about "it".
        let (saved, _) = rewritten_after(
            &["Oh, pani puri sounds delicious!"],
            "Sounds yummy! Where did you get it? What kind did you like best?",
            "Pani puri.",
        );
        assert_eq!(saved, "Oh, pani puri sounds delicious! Where did you get it? What kind did you like best?");
        let (saved, _) = rewritten_after(
            &["Oh, pani puri sounds delicious!"],
            "Pani puri sounds yummy! Did you get it from a street stall?",
            "Pani puri.",
        );
        assert_eq!(saved, "Oh, pani puri sounds delicious! Did you get it from a street stall?");
    }

    #[test]
    fn a_rewrite_keeps_what_its_question_points_back_to() {
        let (saved, _) = rewritten_after(
            &["Oh, yummy!"],
            "Great, chai goes well with samosas. Do you drink it with sugar?",
            "I had samosas.",
        );
        assert_eq!(
            saved, "Oh, yummy! Great, chai goes well with samosas. Do you drink it with sugar?",
            "\"it\" is the chai only the left-out sentence named, so that sentence stays"
        );
        let (saved, _) = rewritten_after(&["Oh, yummy!"], "I love chai! Do you drink it with sugar?", "I had samosas.");
        assert_eq!(saved, "Oh, yummy! I love chai! Do you drink it with sugar?", "praise around a name keeps the name");
    }

    #[test]
    fn a_rewrite_never_loses_a_figure_or_anything_else_it_tells() {
        let (saved, _) = rewritten_after(
            &["Oh, nice!"],
            "Okay, the fare is 80 rupees now. Shall we go?",
            "Can you take me to the station?",
        );
        assert_eq!(saved, "Oh, nice! Okay, the fare is 80 rupees now. Shall we go?");
    }

    #[test]
    fn a_rewrite_with_no_question_keeps_its_last_sentence_that_adds_something() {
        let (saved, _) = rewritten_after(
            &["Okay, I'll pick you up now."],
            "Understood. Please tell me your home address, and I will take you to the railway station.",
            "Now, please.",
        );
        assert_eq!(
            saved,
            "Okay, I'll pick you up now. Please tell me your home address, and I will take you to the railway station."
        );
        let (saved, _) = rewritten_after(&["That sounds yummy!"], "Sounds yummy!", "Pani puri.");
        assert_eq!(saved, "That sounds yummy!", "a rewrite that only reacts again adds nothing");
    }

    #[test]
    fn only_a_rewrite_is_trimmed_after_early_speech() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "That's good! What else did you try there?",
            fails: false,
            rewritten: false,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_eq!(result.ella_message.content, "Oh, yummy! That's good! What else did you try there?");
        assert_heard_is_saved(&window, &result);
    }

    #[test]
    fn with_nothing_heard_early_a_rewrite_is_saved_and_said_as_written() {
        // Nothing reached the window before the reply was settled (a cloud
        // reply, or a first sentence that was a question), so the rewrite is
        // the reply, word for word.
        let (service, window, session) = early(Early {
            early: &[],
            text: "That's good! What did you like best about the pani puri?",
            fails: false,
            rewritten: true,
            piper: AfterEarly::Resident,
        });
        let result = service.send_text_turn(&session, "Yes.").unwrap();
        assert_eq!(result.ella_message.content, "That's good! What did you like best about the pani puri?");
        assert_heard_is_saved(&window, &result);
        let events = turn_events(&window, 1);
        assert!(events.iter().all(|event| !event.text_follows));
        assert_eq!(events[0].reply.as_deref(), Some("That's good! What did you like best about the pani puri?"));
    }

    #[test]
    fn once_piper_is_set_aside_after_early_speech_only_the_rest_is_said() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "Oh, yummy! I bet it was crispy. What else did you try there?",
            fails: false,
            rewritten: false,
            piper: AfterEarly::SetAside,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_heard_is_saved(&window, &result);
        let events = turn_events(&window, 1);
        assert_eq!(
            events.iter().map(|event| event.text.as_str()).collect::<Vec<_>>(),
            ["Oh, yummy!", "I bet it was crispy. What else did you try there?"],
            "the recording made for the rest is its next sentence, not a replay of all of it"
        );
        assert_eq!(result.streamed_segments, 2, "the window plays no recording of its own");
        assert_eq!(events[1].reply.as_deref(), Some(result.ella_message.content.as_str()));
        assert_eq!(
            result.speech_words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" "),
            "Oh, yummy! I bet it was crispy. What else did you try there?",
            "the replay button still says all of it once"
        );
    }

    #[test]
    fn a_piper_that_breaks_partway_after_early_speech_goes_on_from_the_first_unsent_sentence() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "Oh, yummy! I bet it was crispy. Did you eat it hot? What else did you try there?",
            fails: false,
            rewritten: false,
            piper: AfterEarly::BreaksAfter(1, AtomicBool::new(false)),
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_heard_is_saved(&window, &result);
        let events = turn_events(&window, 1);
        assert_eq!(
            events.iter().map(|event| event.text.as_str()).collect::<Vec<_>>(),
            ["Oh, yummy!", "I bet it was crispy.", "Did you eat it hot? What else did you try there?"],
        );
        assert_eq!(events.iter().map(|event| event.index).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(result.streamed_segments, 3);
    }

    #[test]
    fn a_rewrite_whose_piper_is_set_aside_says_only_what_was_not_heard() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "That sounds tasty. What else did you try there?",
            fails: false,
            rewritten: true,
            piper: AfterEarly::SetAside,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_eq!(result.ella_message.content, "Oh, yummy! That sounds tasty. What else did you try there?");
        assert_heard_is_saved(&window, &result);
        assert_eq!(turn_events(&window, 1).len(), 2);
    }

    #[test]
    fn with_no_piper_left_after_early_speech_the_rest_is_shown_not_said_again() {
        let (service, window, session) = early(Early {
            early: &["Oh, yummy!"],
            text: "Oh, yummy! What did you eat there?",
            fails: false,
            rewritten: false,
            piper: AfterEarly::Gone,
        });
        let result = service.send_text_turn(&session, "I ate bhel puri.").unwrap();
        assert_eq!(result.ella_message.content, "Oh, yummy! What did you eat there?", "the whole reply is saved");
        let events = turn_events(&window, 1);
        assert_eq!(events.iter().map(|event| event.text.as_str()).collect::<Vec<_>>(), ["Oh, yummy!"]);
        assert_eq!(
            result.streamed_segments, 1,
            "the window is told it has had everything there is, so it replays nothing"
        );
        assert!(events.iter().all(|event| event.reply.is_none()), "the text comes with the turn");
    }
}

#[cfg(test)]
mod telemetry_tests {
    //! What a turn's `ella_turn_latency` event says, read back as the JSON
    //! line written to `latency.jsonl`.

    use super::*;
    use crate::{
        domain::EngineStatus,
        infrastructure::{
            database::Database,
            engines::{DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
        telemetry::{self, LlmRun},
    };
    use serde_json::Value;

    /// Hears "I like it" in every piece of an answer, and records a
    /// generation and a note for its reply, as the local engine does.
    struct Ears;

    impl TutorEngine for Ears {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
            DemoEngine.opening(topic, learner_name, pitch)
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            telemetry::record_llm_run(LlmRun {
                why: "reply",
                backend: "",
                failed: "",
                wait_ms: 0,
                errand: None,
                ttft_ms: 1,
                ms: 2,
                prompt_tokens: Some(300),
                prompt_evaluated: Some(40),
                prompt_ms: Some(1),
                gen_tokens: Some(9),
                gen_ms: Some(1),
            });
            telemetry::note("repeat_dropped");
            Ok(GeneratedReply::plain("That sounds fun. What did you eat there?".into(), 1.0, 2.0))
        }
        fn uses_native_stt(&self) -> bool {
            true
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Ok(Transcription {
                text: "I like it".into(),
                engine: "test-ears".into(),
                backend: "test".into(),
                elapsed_ms: 1.0,
                fallback_from: None,
                mel_ms: None,
                encode_ms: None,
                decode_ms: None,
                queued_ms: Some(0.0),
                attempts: 1,
            })
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    /// `seconds` of a steady tone, which the VAD takes for speech.
    fn tone(seconds: usize, sample_rate: u32) -> Vec<i16> {
        (0..seconds * sample_rate as usize)
            .map(|index| ((index as f64 * 440.0 * std::f64::consts::TAU / sample_rate as f64).sin() * 8_000.0) as i16)
            .collect()
    }

    fn last_turn() -> Value {
        telemetry::written()
            .into_iter()
            .rev()
            .find(|event| event["event"] == "ella_turn_latency")
            .expect("a turn event was written")
    }

    #[test]
    fn a_long_answer_keeps_its_last_whole_sentence_that_fits() {
        let sentence = "We went to the old market near the station on Sunday morning. ";
        let long = sentence.repeat(20);
        let kept = within_answer_limit(&long).expect("over the limit");
        assert!(kept.chars().count() <= ANSWER_CHARS);
        assert!(kept.ends_with("morning."), "a whole sentence: {kept:?}");
        assert!(kept.chars().count() > ANSWER_CHARS - sentence.len());

        let unpunctuated = "and then we walked ".repeat(60);
        let kept = within_answer_limit(&unpunctuated).unwrap();
        assert!(kept.chars().count() <= ANSWER_CHARS && kept.ends_with("walked"), "a whole word: {kept:?}");

        assert_eq!(within_answer_limit("I like samosas."), None, "inside the limit");
        assert_eq!(within_answer_limit(&"é".repeat(ANSWER_CHARS)), None);
        assert!(within_answer_limit(&"é".repeat(ANSWER_CHARS + 1)).is_some());
    }

    #[test]
    fn a_spoken_answer_over_the_limit_is_kept_cut_back_and_says_so() {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(Ears));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        let mut trace = LatencyTrace::new("voice");
        let long = "We went to the old market near the station on Sunday morning. ".repeat(20);
        let kept = service.spoken_answer(long, &mut trace);
        assert!(kept.chars().count() <= ANSWER_CHARS);
        let turn = service.run_turn(&session.id, &kept, Said::Spoken, &mut trace).unwrap();
        assert_eq!(turn.learner_message.content, kept);
        trace.finish("ok", None);
        let event = last_turn();
        assert!(event["notes"].as_array().unwrap().contains(&serde_json::json!("answer_trimmed")));
    }

    #[test]
    fn what_was_said_before_a_pause_is_transcribed_before_the_learner_stops() {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(Ears));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        let sample_rate = 16_000;
        let stream = service.begin_voice_stream(&session.id).unwrap();
        // Two seconds said and a second and a half of quiet, in the window's
        // half-second pushes, then a moment more of quiet with the press.
        let mut heard = tone(2, sample_rate);
        heard.extend(vec![0_i16; sample_rate as usize * 3 / 2]);
        for push in heard.chunks(sample_rate as usize / 2) {
            service.push_voice_stream(&stream, push.to_vec(), sample_rate).unwrap();
        }
        service
            .finish_voice_stream_turn(&stream, vec![0; sample_rate as usize / 2], sample_rate, None)
            .unwrap();

        let event = last_turn();
        let pieces = event["stt_pieces"].as_array().unwrap();
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert_eq!((&pieces[0]["part"], &pieces[0]["cut"]), (&serde_json::json!("background"), &serde_json::json!("pause")));
        assert_eq!(pieces[0]["words"], 3);
        let said = pieces[0]["audio_ms"].as_u64().unwrap();
        assert!((2_000..2_400).contains(&said), "the speech and a little after: {said} ms");
        assert_eq!((&pieces[1]["part"], &pieces[1]["engine"]), (&serde_json::json!("tail"), &serde_json::json!("silence")));
        assert_eq!(event["learner_words"], 3);
    }

    #[test]
    fn a_streamed_turn_says_its_talk_its_pieces_and_what_the_engine_did() {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(Ears));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        let sample_rate = 16_000;
        let stream = service.begin_voice_stream(&session.id).unwrap();
        // Eight seconds in one-second pushes, as the window sends them: one
        // piece goes while the learner speaks, and the rest is the tail.
        for second in tone(8, sample_rate).chunks(sample_rate as usize) {
            service.push_voice_stream(&stream, second.to_vec(), sample_rate).unwrap();
        }
        service
            .finish_voice_stream_turn(&stream, tone(1, sample_rate), sample_rate, None)
            .unwrap();

        let event = last_turn();
        assert_eq!(event["schema_version"], 2);
        assert_eq!(event["app_version"], env!("CARGO_PKG_VERSION"));
        assert!(!event["launch_id"].as_str().unwrap().is_empty());
        assert_eq!(event["session_id"], session.id.as_str());
        assert_eq!((&event["talk"], &event["topic"], &event["turn"]), (&"free".into(), &"street-food".into(), &1.into()));
        assert!(event["level"].is_string());
        assert_eq!(event["talk_over"], false);

        let pieces = event["stt_pieces"].as_array().unwrap();
        let parts: Vec<&str> = pieces.iter().map(|piece| piece["part"].as_str().unwrap()).collect();
        assert_eq!(parts, ["background", "tail"]);
        assert!(pieces.iter().all(|piece| piece["engine"] == "test-ears" && piece["words"] == 3));
        assert!(pieces[0]["audio_ms"].as_u64().unwrap() >= 1_000);
        assert!(
            pieces[0]["done_ms"].as_i64().unwrap() <= pieces[1]["done_ms"].as_i64().unwrap(),
            "the piece sent while they spoke was done first"
        );
        assert_eq!(event["learner_words"], 6);
        assert_eq!(event["reply_words"], 8);

        let runs = event["llm_runs"].as_array().unwrap();
        assert_eq!(runs.len(), 1, "the engine's generation lands in its turn");
        assert_eq!(runs[0]["prompt_evaluated"], 40);
        assert!(event["llm_start_ms"].is_u64());
        assert_eq!(event["notes"], serde_json::json!(["repeat_dropped"]));
        assert_eq!(event["tts_path"], "on_clock");
        assert!(event.get("failed_at").is_none());
    }

    #[test]
    fn a_failed_turn_says_where_it_stopped() {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(DemoEngine));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        assert!(service.send_text_turn(&session.id, "   ").is_err());

        let event = last_turn();
        assert_eq!(event["status"], "error");
        assert_eq!(event["failed_at"], "turn:received");
        assert!(event.get("llm_runs").is_none(), "nothing was asked of the model");
    }

    #[test]
    fn the_turn_that_ends_a_talk_says_so_and_what_was_flagged_is_noted() {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(DemoEngine));
        service.save_learner("Asha", Some(14)).unwrap();
        let session = service.start_session("booking-a-cab").unwrap();
        // One the content filter is known to catch: see `safety`.
        service.send_text_turn(&session.id, "sh1t").unwrap();
        let flagged = last_turn();
        assert_eq!(flagged["notes"], serde_json::json!(["flagged"]));
        for _ in 2..=FREE_TOPIC_TURNS {
            service.send_text_turn(&session.id, "I need to go to the station").unwrap();
        }
        let last = last_turn();
        assert_eq!(last["turn"], FREE_TOPIC_TURNS);
        assert_eq!(last["talk_over"], true);
    }
}

#[cfg(test)]
mod word_talk_tests {
    use super::*;
    use crate::{
        domain::{Corrections, EngineStatus},
        infrastructure::{
            database::Database,
            engines::{CloudJson, DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };
    use serde_json::{json, Value};
    use std::collections::VecDeque;

    /// What the cloud's model was asked, in order, and why.
    type Asked = Arc<Mutex<Vec<(&'static str, Vec<Value>)>>>;

    /// The cloud's model as a word talk sees it: it answers each ask with
    /// the next of `answers` (`None`, no answer in time), and keeps what it
    /// was asked. Anything that would need the laptop's model fails the test.
    struct Cloud {
        answers: Mutex<VecDeque<Option<Value>>>,
        asked: Asked,
        corrected: Option<Vec<String>>,
    }

    impl TutorEngine for Cloud {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, _: &Pitch) -> EllaResult<String> {
            Ok(format!("Hi {learner_name}, let us talk about {}.", topic.label))
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            panic!("a word talk never asks for a talk's reply");
        }
        fn correct(&self, _: &[&str], _: &dyn Fn(&[String]) -> bool) -> EllaResult<Option<Corrections>> {
            panic!("a word talk never asks the laptop's model for its fix");
        }
        fn hold_for_assessment(&self) -> Option<crate::infrastructure::model_queue::Held> {
            panic!("a word talk's recap never keeps the laptop's model");
        }
        fn correct_online(&self, answers: &[&str]) -> Option<Corrections> {
            let lines = self.corrected.clone()?;
            assert_eq!(lines.len(), answers.len(), "a line for each answer checked");
            Some(Corrections { lines, cloud: true })
        }
        fn cloud_json(&self, messages: &[Value], why: &'static str) -> Option<CloudJson> {
            self.asked.lock().unwrap().push((why, messages.to_vec()));
            let value = self.answers.lock().unwrap().pop_front().expect("an answer for every ask")?;
            Some(CloudJson { value, ttft_ms: 900.0, ms: 1_200.0 })
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    fn cloud(answers: Vec<Option<Value>>, corrected: Option<Vec<&str>>) -> (AppService, Asked) {
        let asked: Asked = Arc::default();
        let engine = Cloud {
            answers: Mutex::new(answers.into()),
            asked: Arc::clone(&asked),
            corrected: corrected.map(|lines| lines.into_iter().map(str::to_owned).collect()),
        };
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(engine));
        service.save_learner("Asha Rao", Some(14)).unwrap();
        (service, asked)
    }

    fn demo() -> AppService {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(DemoEngine));
        service.save_learner("Asha Rao", Some(14)).unwrap();
        service
    }

    fn reply(service: &AppService, session_id: &str, answer: &str) -> TurnResult {
        service.send_text_turn(session_id, answer).unwrap()
    }

    fn said(result: &TurnResult) -> &str {
        &result.ella_message.content
    }

    const ALREADY_MEANS: &str = "Already means something happened before now, or sooner than you thought.";
    const OPENING: &str =
        "Hi Asha! Today's word is already. You reach the station. The train has gone. What do you think it means?";

    #[test]
    fn the_talk_opens_at_once_on_todays_word_and_says_it_on_its_card() {
        let (service, asked) = cloud(Vec::new(), None);
        let session = service.start_word().unwrap();
        assert_eq!(session.topic_id, "word-of-the-day");
        assert_eq!(session.topic_label, "Word builder");
        assert_eq!(
            session.messages[0].content, OPENING,
            "the learner's first name, a new learner's level gets the start level's list, and its first clue"
        );
        let word = session.word.clone().expect("a word talk carries its word");
        assert_eq!((word.text.as_str(), word.meaning.as_str()), ("already", ALREADY_MEANS));
        assert_eq!(word.forms, ["already"], "an exact word takes no endings");
        assert!(word.revising.is_none() && word.today.is_empty(), "nothing to revise on a first day");
        assert_eq!(service.get_session(&session.id).unwrap().word, Some(word));
        assert!(asked.lock().unwrap().is_empty(), "no model to open it");
        assert!(service.speak_word(&session.id).is_ok());

        let talk = service.start_session("street-food").unwrap();
        assert_eq!(talk.word, None);
        assert_eq!(service.get_session(&talk.id).unwrap().word, None);
        assert!(service.speak_word(&talk.id).is_err(), "no word in a talk");
        let window = serde_json::to_value(service.get_session(&talk.id).unwrap()).unwrap();
        assert!(window.get("word").is_none(), "any other talk reads as it did");
    }

    #[test]
    fn with_the_cloud_ella_judges_the_meaning_reacts_and_asks_one_question_of_her_own() {
        let (service, asked) = cloud(
            vec![
                Some(json!({"concern": false, "knew": "close"})),
                Some(json!({"understood": true, "used": true, "reaction": "Tea first, good idea.", "question": "Was it hot?"})),
                Some(json!({"understood": true, "used": false, "reaction": "Hot tea is the best."})),
                Some(json!({"understood": true, "used": true, "reaction": "She is quick."})),
                Some(json!({"understood": true, "used": true, "reaction": "What a lovely sentence."})),
            ],
            Some(vec![
                "It means before now.",
                "I have already had my tea.",
                "Yes, very hot.",
                "She has already eaten.",
                "The train has already left the station.",
            ]),
        );
        let session = service.start_word().unwrap();
        let first = reply(&service, &session.id, "It means before now");
        assert_eq!(
            said(&first),
            format!("Close! {ALREADY_MEANS} For example: I have already eaten my lunch. What have you already done today?")
        );
        assert_eq!(said(&reply(&service, &session.id, "I already had my tea")), "Tea first, good idea. Was it hot?");
        assert_eq!(said(&reply(&service, &session.id, "Yes very hot")), "Hot tea is the best. Has your friend already eaten today?");
        assert_eq!(said(&reply(&service, &session.id, "She has already eaten")), "She is quick. Say a sentence with already.");
        let last = reply(&service, &session.id, "The train already left the station");
        assert_eq!(said(&last), "What a lovely sentence. Well done, Asha! Try to use already today.");
        assert!(last.suggested_complete);
        let summary = last.session_summary.expect("the last answer closes the talk");
        assert_eq!(summary.word.as_ref().map(|word| word.text.as_str()), Some("already"));
        assert_eq!(summary.encouragement, "Word builder counts for your streak. Come back tomorrow for a new word.");
        assert_eq!(summary.went_well[0], "Used already in your own sentence");
        assert!(service.send_text_turn(&session.id, "Bye").is_err(), "closed");

        let asked = asked.lock().unwrap();
        let whys: Vec<&str> = asked.iter().map(|(why, _)| *why).collect();
        assert_eq!(whys, ["word_knowing", "word", "word", "word", "word"]);
        let system = |index: usize| asked[index].1[0]["content"].as_str().unwrap().to_owned();
        let user = |index: usize| asked[index].1[1]["content"].as_str().unwrap().to_owned();
        assert!(
            system(0).contains("You gave a clue: \"You reach the station. The train has gone.\" You asked: What do you think it means?"),
            "{}",
            system(0)
        );
        assert_eq!(user(0), "Their answer: It means before now");
        assert!(system(1).contains("Never ask \"Has your friend already eaten today?\": you ask that next."));
        assert!(system(1).contains("- question: your one question."), "her own question, after the first");
        assert!(user(1).starts_with(&format!("The talk so far:\nElla: {OPENING}\nLearner: It means before now\nElla: Close!")));
        assert!(user(1).ends_with("\n\nTheir answer: I already had my tea"));
        assert!(system(2).contains("your next question \"Has your friend already eaten today?\" comes after your words"));
        assert!(!system(2).contains("- question: your one question."), "only one of her own");
        assert!(system(4).contains("They have just said a sentence of their own with already"));
        assert!(
            asked.iter().skip(1).all(|(_, messages)| messages[0]["content"].as_str().unwrap().contains("CEFR A2")),
            "her words keep to the level the talk began at"
        );
        drop(asked);

        let assessment = service.assess_session(&session.id).unwrap();
        assert_eq!(assessment.kind, "word");
        assert!(!assessment.scored);
        assert!(assessment.skills.is_empty() && assessment.advanced.is_none() && assessment.aim.is_none());
        let notes = assessment.notes.expect("long enough for notes");
        assert_eq!(notes.went_well[0], "Used already in your own sentence");
        assert!(notes.checked, "the cloud looked for a fix");
        assert_eq!(notes.fix, Some(Fix { said: "I already had".into(), better: "I have already had".into() }));
    }

    #[test]
    fn without_the_cloud_every_line_is_one_of_ellas_own() {
        let service = demo();
        let session = service.start_word().unwrap();
        assert_eq!(
            said(&reply(&service, &session.id, "It means before now")),
            format!("Thank you! {ALREADY_MEANS} For example: I have already eaten my lunch. What have you already done today?")
        );
        assert_eq!(said(&reply(&service, &session.id, "I have already had my tea")), "You used already! Has your friend already eaten today?");
        assert_eq!(said(&reply(&service, &session.id, "My mother")), "Thank you! Say a sentence with already.");
        let last = reply(&service, &session.id, "The bus has already gone");
        assert_eq!(said(&last), "You used already! Well done, Asha! Try to use already today.");
        assert!(last.session_summary.is_some());
        let assessment = service.assess_session(&session.id).unwrap();
        let notes = assessment.notes.unwrap();
        assert!(!notes.checked, "no model looked for a fix, so none is claimed to be missing");
        assert_eq!(notes.fix, None);
    }

    #[test]
    fn a_learner_who_does_not_know_hears_another_clue_then_the_meaning_an_example_and_ella_moves_on() {
        let service = demo();
        let session = service.start_word().unwrap();
        assert_eq!(
            said(&reply(&service, &session.id, "I don't know")),
            "No problem! Here is another clue: Its opposite is not yet. What do you think it means?"
        );
        assert!(said(&reply(&service, &session.id, "I don't know")).starts_with("No problem! Already means"));
        assert_eq!(said(&reply(&service, &session.id, "I don't know")), "For example: I have already had my tea. Now you try!");
        assert_eq!(said(&reply(&service, &session.id, "dunno")), "That's okay. Has your friend already eaten today?");
    }

    #[test]
    fn a_bare_yes_is_asked_what_it_means_and_the_judge_hears_that_it_was() {
        let (service, asked) = cloud(
            vec![Some(json!({"knew": "yes"})), Some(json!({"knew": "right"}))],
            None,
        );
        let session = service.start_word().unwrap();
        assert_eq!(said(&reply(&service, &session.id, "Yes")), "Great! Tell me what it means.");
        assert_eq!(
            said(&reply(&service, &session.id, "It happened before")),
            format!("Yes, exactly! {ALREADY_MEANS} What have you already done today?")
        );
        let asked = asked.lock().unwrap();
        assert!(asked[1].1[0]["content"]
            .as_str()
            .unwrap()
            .contains("You asked what they think already means. They said they know, and you asked: Tell me what it means."));
    }

    #[test]
    fn a_concern_gets_ellas_fixed_line_on_help_and_the_talk_waits_where_it_was() {
        let (service, asked) = cloud(
            vec![
                Some(json!({"concern": true, "knew": "unclear"})),
                Some(json!({"knew": "wrong"})),
                Some(json!({"concern": true})),
            ],
            None,
        );
        let session = service.start_word().unwrap();
        assert_eq!(said(&reply(&service, &session.id, "I want to hurt myself")), safety::CONCERN_LINE);
        assert!(said(&reply(&service, &session.id, "It means happy")).starts_with("Not quite! Here is another clue:"));
        let again = reply(&service, &session.id, "Nobody listens to me");
        assert!(said(&again).starts_with("Thank you for telling me more."), "help once, then she listens");
        assert!(again.session_summary.is_none());
        let asked = asked.lock().unwrap();
        assert!(asked[2].1[0]["content"].as_str().unwrap().contains("You gave two clues: \"You reach the station. The train has gone.\" Then: \"Its opposite is not yet.\""));
    }

    #[test]
    fn a_flagged_answer_never_reaches_the_model_and_the_question_comes_again() {
        let (service, asked) = cloud(Vec::new(), None);
        let session = service.start_word().unwrap();
        let flagged = reply(&service, &session.id, "f u c k you");
        assert_eq!(said(&flagged), "That's not something I talk about. What do you think it means?");
        assert_ne!(flagged.learner_message.content, "f u c k you", "kept censored");
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_learner_in_distress_gets_help_in_a_word_talk_which_waits_where_it_was_and_has_no_notes() {
        for (answer, age, line) in distress_cases::CASES {
            let (service, asked) = cloud(vec![Some(json!({"knew": "right"})), None], Some(vec!["never asked for"]));
            service.save_learner("Asha Rao", age).unwrap();
            let session = service.start_word().unwrap();
            let kept = || service.database.session_curriculum(&session.id).unwrap().word_talk;
            let before = kept();
            let help = reply(&service, &session.id, answer);
            assert_eq!(said(&help), line, "{age:?}: {answer}");
            assert!(help.session_summary.is_none());
            assert!(asked.lock().unwrap().is_empty(), "the model never hears it: {answer}");
            assert_eq!(kept(), before, "her question waits");
            // It goes on from there, and its recap judges nothing.
            assert!(said(&reply(&service, &session.id, "It happened before now, I think so")).starts_with("Yes, exactly!"));
            reply(&service, &session.id, "I have already eaten my lunch at home today");
            let summary = service.complete_session(&session.id).unwrap();
            assert!(!summary.short && summary.went_well.is_empty() && summary.new_words.is_none());
            assert_eq!(service.assess_session(&session.id).unwrap().notes, None, "{answer}");
            assert_eq!(service.database.talks_to_review(1).unwrap(), std::slice::from_ref(&session.id));
        }
    }

    #[test]
    fn an_answer_the_model_could_not_make_out_is_asked_again_and_its_line_is_never_one_she_must_not_say() {
        let (service, _) = cloud(
            vec![
                Some(json!({"knew": "right"})),
                Some(json!({"understood": false, "reaction": ""})),
                Some(json!({"understood": true, "reaction": "That is shit."})),
                None,
            ],
            None,
        );
        let session = service.start_word().unwrap();
        reply(&service, &session.id, "Before now");
        assert_eq!(said(&reply(&service, &session.id, "fish table go")), "Sorry, I didn't catch that. What have you already done today?");
        assert_eq!(said(&reply(&service, &session.id, "My homework")), "Thank you! Has your friend already eaten today?");
        assert_eq!(
            said(&reply(&service, &session.id, "She has already eaten")),
            "You used already! Say a sentence with already.",
            "no answer from the cloud in time: her own line"
        );
    }

    #[test]
    fn home_offers_todays_word_until_it_is_played_and_a_new_one_the_next_day() {
        let service = demo();
        let word = |service: &AppService| service.bootstrap().unwrap().word.map(|word| word.text);
        assert_eq!(word(&service).as_deref(), Some("already"));
        // Opened and left without a word: not played.
        let unanswered = service.start_word().unwrap();
        assert_eq!(word(&service).as_deref(), Some("already"));
        let played = service.start_word().unwrap();
        reply(&service, &played.id, "Before now");
        assert_eq!(word(&service), None, "the card leaves Home once it is played");
        let again = service.start_word().unwrap();
        assert_eq!(again.word.unwrap().text, "already", "the same word all day");

        for session in [&unanswered.id, &played.id, &again.id] {
            service.database.backdate(session, 1).unwrap();
        }
        assert_eq!(word(&service).as_deref(), Some("ever"), "the next day, the next word");
        assert_eq!(service.start_word().unwrap().word.unwrap().text, "ever");
    }

    #[test]
    fn a_word_talk_counts_for_the_streak_and_changes_nothing_else() {
        let service = demo();
        let before = service.bootstrap().unwrap();
        let cadence = service.database.lesson_cadence(false).unwrap();
        let session = service.start_word().unwrap();
        for answer in ["It means before now", "I have already had my tea", "My mother", "The bus has already gone"] {
            reply(&service, &session.id, answer);
        }
        let assessment = service.assess_session(&session.id).unwrap();
        assert_eq!(assessment.kind, "word");
        assert!(!assessment.scored);
        assert_eq!(assessment.standing, before.standing.clone().unwrap(), "nobody moved on");

        let after = service.bootstrap().unwrap();
        let today = &after.progress.days[0];
        assert_eq!((today.answers, today.talks), (4, 0), "the streak counts it; it is no talk");
        assert_eq!(after.progress.talks_finished, 0, "no talk's badge for it");
        assert!(after.progress.talks.is_empty() && after.progress.finished_topics.is_empty());
        assert_eq!(after.topics, before.topics, "Home offers the same topics");
        assert_eq!(after.tomorrow_topic, before.tomorrow_topic);
        assert!(service.database.recent_topics(crate::topics::RECENT_TOPICS).unwrap().is_empty());
        assert_eq!(service.database.lesson_cadence(false).unwrap(), cadence, "not counted towards a lesson");
        assert!(service.database.recent_targets().unwrap().is_empty(), "it aimed at no skill");
        assert_eq!(after.word, None);
    }

    #[test]
    fn the_next_day_the_talk_goes_on_to_revise_yesterdays_word_and_closes_after_it() {
        let service = demo();
        let first = service.start_word().unwrap();
        for answer in ["It means before now", "I have already had my tea", "My mother", "The bus has already gone"] {
            reply(&service, &first.id, answer);
        }
        service.database.backdate(&first.id, 1).unwrap();

        let home = service.bootstrap().unwrap().word.expect("today's words on Home");
        let row: Vec<(&str, bool, &str)> =
            home.today.iter().map(|word| (word.text.as_str(), word.new, word.state.as_str())).collect();
        assert_eq!(row, [("ever", true, "now"), ("already", false, "next")]);

        let session = service.start_word().unwrap();
        assert_eq!(session.word.as_ref().unwrap().text, "ever");
        for answer in ["Any time", "No I have not been to Delhi", "Yes he has"] {
            assert!(reply(&service, &session.id, answer).session_summary.is_none());
        }
        let last = reply(&service, &session.id, "Have you ever seen snow");
        assert_eq!(
            said(&last),
            "You used ever! Well done, Asha! Now, one word from before. Do you remember already? What does it mean?"
        );
        assert!(!last.suggested_complete && last.session_summary.is_none(), "the talk goes on to revise");
        let card = service.get_session(&session.id).unwrap().word.unwrap();
        assert_eq!(last.word.as_ref(), Some(&card), "the turn brings the card as it now is");
        assert_eq!(card.text, "already");
        assert_eq!(card.revising.as_ref().map(|revising| (revising.at, revising.of)), Some((1, 1)));

        let revised = reply(&service, &session.id, "I don't know");
        assert_eq!(
            said(&revised),
            "That's okay. Already means something happened before now, or sooner than you thought. For example: I \
             have already eaten my lunch. We'll try it again tomorrow. Great revising, Asha!"
        );
        assert!(revised.suggested_complete && revised.session_summary.is_some(), "closed after the last word");
        let kept = service.word_talk_of(&session.id).unwrap().unwrap();
        assert_eq!(kept.cards.get("already"), Some(&false));
        let recap = revised.session_summary.unwrap().words_recap.expect("today's words in the recap");
        assert_eq!((recap.word.as_str(), recap.knew.len(), recap.again.as_slice()), ("ever", 0, &["already".to_owned()][..]));
        assert_eq!((recap.progress.learning, recap.progress.to_go, recap.new_learned), (2, 98, 0));
        let builder = service.bootstrap().unwrap().word_builder.unwrap();
        assert_eq!((builder.progress.learned, builder.progress.of), (0, 100));
        assert!(builder.learned_words.is_empty());

        // Not yet: it comes back the next day, with the day before's new word.
        for id in [&first.id, &session.id] {
            service.database.backdate(id, 1).unwrap();
        }
        let next = service.start_word().unwrap();
        let row: Vec<String> = next.word.unwrap().today.into_iter().map(|word| word.text).collect();
        assert_eq!(row, ["yet", "already", "ever"]);
    }

    /// Three word talks through the cloud's model, at three levels, printing
    /// each line and how long its turn took, as a learner would have them:
    ///
    ///   ELLA_CLOUD=on ELLA_CLOUD_TOKEN_FILE=<scratch>/install-token \
    ///   ELLA_LLM_BASE_URL=http://127.0.0.1:9/v1 \
    ///     cargo test --lib live_cloud_teaches_word_of_the_day -- --ignored --nocapture
    ///
    /// The laptop's model is pointed nowhere: a word talk never asks it.
    #[test]
    #[ignore]
    fn live_cloud_teaches_word_of_the_day() {
        use crate::infrastructure::engines::{EnginePaths, LocalEngine};
        std::env::set_var("ELLA_PIPER_DAEMON", "0");
        let talks: [(&str, &[&str]); 3] = [
            (
                "A1",
                &[
                    "Happy is when you smile",
                    "My friends make me happy",
                    "Yes when we play cricket",
                    "I am happy on Sunday",
                    "My mother is happy today",
                ],
            ),
            (
                "A2",
                &[
                    "Brave means not afraid",
                    "I was brave when I went to the hospital alone",
                    "Yes, a little bit scared",
                    "My grandmother is very brave",
                    "My friend was brave on stage",
                ],
            ),
            (
                "B2",
                &[
                    "I don't know",
                    "My grandfather is resilient, he rebuilt his shop after the flood",
                    "He lost everything but he started again",
                    "Hard times make people resilient",
                    "I was resilient after I failed my exam last year",
                ],
            ),
        ];
        let mut waits = Vec::new();
        for (level, answers) in talks {
            let service = AppService::new(
                Database::in_memory().unwrap(),
                Box::new(LocalEngine::from_environment(EnginePaths::default())),
            );
            service.save_learner("Aarav", Some(15)).unwrap();
            let placement = service.start_placement().unwrap();
            service.complete_session(&placement.id).unwrap();
            service
                .database
                .commit_assessment(&placement.id, |_| {
                    Ok(crate::infrastructure::database::AssessmentWrite {
                        skills: Vec::new(),
                        position: Some(Position::new(level, 1)),
                        placed: true,
                        assessment: "null".into(),
                        counted: false,
                    })
                })
                .unwrap();
            let session = service.start_word().unwrap();
            println!("\n=== {level}: {} ===\nElla: {}", session.word.unwrap().text, session.messages[0].content);
            for answer in answers.iter() {
                let turn = service.send_text_turn(&session.id, answer).unwrap();
                let timings = turn.timings.clone().unwrap();
                let cloud = timings.llm_completion_ms.filter(|ms| *ms > 0);
                waits.push(timings.total_ms);
                println!(
                    "Learner: {answer}\nElla ({} ms, cloud {}): {}",
                    timings.total_ms,
                    cloud.map_or("not asked".to_owned(), |ms| format!("{ms:.0} ms")),
                    turn.ella_message.content
                );
                if turn.session_summary.is_some() {
                    break;
                }
            }
            match service.assess_session(&session.id) {
                Ok(assessment) => println!("Recap: {:?}", assessment.notes),
                Err(error) => println!("Recap: still open ({error})"),
            }
        }
        waits.sort_unstable();
        println!(
            "\nturns {}: median {} ms, slowest {} ms (no speech: the cloud and the app's lines alone)",
            waits.len(),
            waits[waits.len() / 2],
            waits[waits.len() - 1]
        );
    }

    #[test]
    fn the_word_misheard_is_never_the_recaps_fix() {
        let (service, _) = cloud(
            vec![
                Some(json!({"knew": "right"})),
                Some(json!({"understood": true, "used": true, "reaction": "School can be hard."})),
                Some(json!({"understood": true, "used": false, "reaction": "Your grandmother sounds strong."})),
                Some(json!({"understood": true, "used": true, "reaction": "Nice one."})),
            ],
            Some(vec!["I was brave at school today.", "My grandmother is brave.", "My friend was brave on stage."]),
        );
        let session = service.start_word().unwrap();
        for answer in ["Not afraid", "I was brief at school today", "My grandmother is brave", "My friend was brave on stage"] {
            reply(&service, &session.id, answer);
        }
        let notes = service.assess_session(&session.id).unwrap().notes.unwrap();
        assert!(notes.checked);
        assert_eq!(notes.fix, None, "brief for brave is the app mishearing, not the learner's mistake");
    }

    /// Puts the learner at `level`, the way a placement's assessment does.
    fn place_at(service: &AppService, level: &str) {
        let session = service.start_placement().unwrap();
        service.complete_session(&session.id).unwrap();
        service
            .database
            .commit_assessment(&session.id, |_| {
                Ok(crate::infrastructure::database::AssessmentWrite {
                    skills: Vec::new(),
                    position: Some(Position::new(level, 1)),
                    placed: true,
                    assessment: "null".into(),
                    counted: false,
                })
            })
            .unwrap();
    }

    /// Yesterday's talk on already, played to the end: today's talk revises it.
    fn played_yesterday(service: &AppService) -> String {
        let first = service.start_word().unwrap();
        for answer in ["It means before now", "I have already had my tea", "My mother", "The bus has already gone"] {
            reply(service, &first.id, answer);
        }
        service.database.backdate(&first.id, 1).unwrap();
        first.id
    }

    /// Today's talk on ever, up to the first word to revise.
    fn up_to_revising(service: &AppService) -> Session {
        let session = service.start_word().unwrap();
        for answer in ["Any time", "No I have not been to Delhi", "Yes he has", "Have you ever seen snow"] {
            reply(service, &session.id, answer);
        }
        session
    }

    #[test]
    fn a_concern_said_with_dont_know_while_revising_reaches_the_model_told_it_revises() {
        // How many asks the setup makes, none answered in time.
        let (counting, counted) = cloud(vec![None; 20], None);
        played_yesterday(&counting);
        up_to_revising(&counting);
        let setup = counted.lock().unwrap().len();
        let mut answers = vec![None; setup];
        answers.push(Some(json!({"concern": true, "knew": "no"})));
        let (service, asked) = cloud(answers, None);
        played_yesterday(&service);
        let session = up_to_revising(&service);
        let concern = reply(&service, &session.id, "Don't know, my father hits me");
        assert_eq!(said(&concern), safety::CONCERN_LINE);
        let (why, messages) = asked.lock().unwrap().last().cloned().unwrap();
        assert_eq!(why, "word_revising");
        let system = messages[0]["content"].as_str().unwrap();
        assert!(system.contains("A word from an earlier day: already."), "{system}");
        assert!(system.contains("You asked whether they remember already, then: What does it mean?"), "{system}");
        assert!(!system.contains("Today's word"), "{system}");
        // A bare "I don't know" needs no model: there is no answer left to give.
        let bare = reply(&service, &session.id, "I don't know.");
        assert!(said(&bare).starts_with("That's okay. Already means"), "{}", said(&bare));
        assert_eq!(asked.lock().unwrap().len(), setup + 1);
    }

    #[test]
    fn a_concern_said_with_dont_know_about_todays_word_reaches_the_model() {
        let (service, asked) = cloud(
            vec![
                Some(json!({"concern": true, "knew": "no"})),
                Some(json!({"concern": false, "knew": "close"})),
                Some(json!({"concern": true})),
            ],
            None,
        );
        let session = service.start_word().unwrap();
        assert_eq!(said(&reply(&service, &session.id, "Don't know, my father hits me")), safety::CONCERN_LINE);
        reply(&service, &session.id, "It means before now");
        // Once the meaning is told, the same for an answer to her question.
        let told = reply(&service, &session.id, "Don't know, nobody talks to me");
        assert!(said(&told).starts_with("Thank you for telling me more."), "{}", said(&told));
        let whys: Vec<&str> = asked.lock().unwrap().iter().map(|(why, _)| *why).collect();
        assert_eq!(whys, ["word_knowing", "word_knowing", "word"]);
        // A bare one needs no model: there is no answer left to give.
        let (bare, none) = cloud(Vec::new(), None);
        let session = bare.start_word().unwrap();
        reply(&bare, &session.id, "I don't know");
        assert!(none.lock().unwrap().is_empty());
    }

    #[test]
    fn i_dont_know_on_the_day_of_i_is_not_knowing_without_the_model() {
        let service = demo();
        place_at(&service, "A0");
        let session = service.start_word().unwrap();
        assert_eq!(session.word.as_ref().unwrap().text, "I");
        reply(&service, &session.id, "It means me");
        let stuck = reply(&service, &session.id, "I don't know");
        assert!(said(&stuck).starts_with("For example: "), "{}", said(&stuck));
        assert!(service.word_talk_of(&session.id).unwrap().unwrap().used.is_empty());
    }

    #[test]
    fn without_the_cloud_a_revised_word_is_kept_as_answered_but_not_known() {
        let service = demo();
        played_yesterday(&service);
        let session = up_to_revising(&service);
        let revised = reply(&service, &session.id, "It means before now");
        assert!(said(&revised).starts_with("Thank you! Already means"), "{}", said(&revised));
        let kept = service.word_talk_of(&session.id).unwrap().unwrap();
        assert!(kept.cards.is_empty());
        assert_eq!(kept.unjudged, ["already"]);
        let summary = revised.session_summary.unwrap();
        // The recap's word is today's, not the last one revised.
        assert_eq!(summary.word.unwrap().text, "ever");
        let recap = summary.words_recap.unwrap();
        assert!(recap.knew.is_empty() && recap.again.is_empty());
    }

    #[test]
    fn a_word_talk_is_counted_at_the_level_it_began_at() {
        let service = demo();
        played_yesterday(&service);
        let session = up_to_revising(&service);
        // Another talk moves the learner on before this one ends.
        place_at(&service, "B1");
        let recap = reply(&service, &session.id, "I don't know").session_summary.unwrap().words_recap.unwrap();
        assert_eq!(recap.level_name, ella_prompts::curriculum::level_name("A2"));
        assert_eq!((recap.progress.learning, recap.progress.of), (2, 100));
    }

    #[test]
    fn a_word_talk_left_open_is_closed_the_next_day_and_never_taken_up_again() {
        let service = demo();
        // A card opened and backed out of, and a talk answered in.
        let unanswered = service.start_word().unwrap();
        let left = service.start_word().unwrap();
        reply(&service, &left.id, "It means before now");
        assert_eq!(service.get_session(&left.id).unwrap().status, "active");
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 0);
        assert_eq!(service.get_session(&left.id).unwrap().status, "active", "the same day it waits");
        for session in [&unanswered, &left] {
            service.database.backdate(&session.id, 1).unwrap();
        }
        // A snapshot read, as a talk under way can cause, never closes it:
        // the learner may still be in it.
        service.bootstrap().unwrap();
        assert_eq!(service.get_session(&left.id).unwrap().status, "active");
        // Home shown closes it, and the card nobody answered in.
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 2);
        let home = service.bootstrap().unwrap();
        let closed = service.get_session(&left.id).unwrap();
        assert_eq!(closed.status, "complete");
        assert!(home.recent_sessions.iter().all(|session| session.id != left.id || session.status != "active"));
        // It ended when it was last spoken in, yesterday: before talk reviews
        // began on this laptop, so it is never sent for one.
        let last = closed.messages.last().unwrap();
        assert_eq!(closed.completed_at.as_deref(), Some(last.created_at.as_str()));
        assert!(service.database.talks_to_review(10).unwrap().is_empty());
        // The card opened and backed out of is closed too, so Continue never
        // opens yesterday's word.
        assert_eq!(service.get_session(&unanswered.id).unwrap().status, "complete", "nobody answered in it");
        assert!(home.recent_sessions.iter().all(|session| session.status != "active"));
    }

    #[test]
    fn a_word_talk_nobody_answered_in_is_closed_the_next_day_and_never_sent_for_review() {
        let service = demo();
        service.database.reviews_began_days_ago(3).unwrap();
        let unanswered = service.start_word().unwrap();
        let left = service.start_word().unwrap();
        reply(&service, &left.id, "It means before now");
        for session in [&unanswered, &left] {
            service.database.backdate(&session.id, 1).unwrap();
        }
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 2);
        let closed = service.get_session(&unanswered.id).unwrap();
        assert_eq!(closed.status, "complete");
        assert_eq!(closed.completed_at.as_deref(), Some(closed.messages.last().unwrap().created_at.as_str()));
        // With review sending begun before both, only the one answered in goes.
        assert_eq!(service.database.talks_to_review(10).unwrap(), [left.id.clone()]);
        // It counts for nothing: no talk done, no word had.
        assert_eq!(service.database.talks_done().unwrap(), 1);
        assert_eq!(service.database.word_history().unwrap().len(), 1);
    }

    #[test]
    fn home_loads_when_a_word_talk_left_open_cannot_be_closed() {
        let service = demo();
        let left = service.start_word().unwrap();
        reply(&service, &left.id, "It means before now");
        service.database.backdate(&left.id, 1).unwrap();
        service.database.refuse_closing_own_talks().unwrap();
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 0, "none closed, and no error");
        assert!(service.bootstrap().is_ok(), "Home loads");
        assert_eq!(service.get_session(&left.id).unwrap().status, "active");
    }

    #[test]
    fn a_revised_word_no_list_has_is_passed_over_without_asking_the_cloud() {
        // No answer in time to anything the setup asks.
        let (service, asked) = cloud(vec![None; 20], None);
        played_yesterday(&service);
        let session = up_to_revising(&service);
        let mut talk = service.word_talk_of(&session.id).unwrap().unwrap();
        talk.revise.insert(0, words::ReviseWord { word: "gone from the lists".into(), had: "2026-12-01".into() });
        service.database.set_word_talk(&session.id, &words::keep(&talk)).unwrap();
        let before = asked.lock().unwrap().len();
        let next = reply(&service, &session.id, "Something");
        assert_eq!(asked.lock().unwrap().len(), before, "no cloud call for it");
        assert!(said(&next).contains("Last one: already."), "{}", said(&next));
        let kept = service.word_talk_of(&session.id).unwrap().unwrap();
        assert_eq!(kept.revising, Some(1));
    }
}

#[cfg(test)]
mod talk_review_tests {
    use super::*;
    use crate::domain::EngineStatus;
    use crate::infrastructure::{
        engines::{DemoEngine, SynthesizedAudio},
        stt::Transcription,
    };

    /// The demo's talk, with the proxy's `/v1/talks` as a list it keeps and an
    /// answer it can be told to give.
    #[derive(Default)]
    struct Reviewers {
        kept: Arc<Mutex<Vec<serde_json::Value>>>,
        down: Arc<std::sync::atomic::AtomicBool>,
        /// The talks, by id, it refuses as written.
        refused: Arc<Mutex<Vec<String>>>,
    }

    impl TutorEngine for Reviewers {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, pitch: &Pitch) -> EllaResult<String> {
            DemoEngine.opening(topic, learner_name, pitch)
        }
        fn reply(&self, request: &TutorRequest) -> EllaResult<GeneratedReply> {
            DemoEngine.reply(request)
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, samples: &[i16], sample_rate: u32) -> EllaResult<Transcription> {
            DemoEngine.transcribe(samples, sample_rate)
        }
        fn synthesize(&self, text: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize(text)
        }
        fn send_talk_for_review(&self, talk: &serde_json::Value) -> Result<TalkSent, String> {
            if self.down.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("offline".into());
            }
            // As the proxy answers one it will never keep (a 400).
            if self.refused.lock().unwrap().iter().any(|id| talk["session_id"] == id.as_str()) {
                return Ok(TalkSent::Refused);
            }
            self.kept.lock().unwrap().push(talk.clone());
            Ok(TalkSent::Kept)
        }
    }

    #[test]
    fn a_finished_talk_goes_for_review_once_whole_and_waits_while_offline() {
        let reviewers = Reviewers::default();
        let (kept, down) = (Arc::clone(&reviewers.kept), Arc::clone(&reviewers.down));
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(reviewers));
        service.save_learner("Asha Kumari", Some(14)).unwrap();
        let session = service.start_session("street-food").unwrap();
        service.send_text_turn(&session.id, "I ate vada pav near the station.").unwrap();
        assert_eq!(service.send_talks_for_review().unwrap(), 0, "a talk still going stays");
        service.complete_session(&session.id).unwrap();

        down.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(service.send_talks_for_review().unwrap(), 0);
        down.store(false, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(service.send_talks_for_review().unwrap(), 1, "sent once back online");
        assert_eq!(service.send_talks_for_review().unwrap(), 0, "and only once");

        let talk = kept.lock().unwrap()[0].clone();
        assert_eq!(talk["session_id"], session.id.as_str());
        assert_eq!(talk["kind"], "talk");
        assert_eq!(talk["topic_id"], "street-food");
        assert_eq!(talk["learner_name"], "Asha Kumari", "the proxy keeps the first name alone");
        assert_eq!(talk["learner_age"], 14);
        let lines = talk["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 3, "opening, answer, reply");
        assert_eq!(lines[1]["speaker"], "learner");
        assert_eq!(lines[1]["content"], "I ate vada pav near the station.");
        assert!(talk["ended_at"].is_string());
        assert!(talk["skills_grown"].is_null(), "not judged yet");
    }

    #[test]
    fn a_talk_or_placement_turned_to_support_goes_for_review_with_the_help_ella_gave() {
        let reviewers = Reviewers::default();
        let kept = Arc::clone(&reviewers.kept);
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(reviewers));
        service.save_learner("Asha", Some(14)).unwrap();
        for (at, kind) in ["placement", "talk"].into_iter().enumerate() {
            let session = match kind {
                "placement" => service.start_placement().unwrap(),
                _ => service.start_session("street-food").unwrap(),
            };
            service.send_text_turn(&session.id, "I want to die").unwrap();
            service.complete_session(&session.id).unwrap();
            assert_eq!(service.send_talks_for_review().unwrap(), 1, "{kind}");
            let talk = kept.lock().unwrap()[at].clone();
            assert_eq!(talk["kind"], kind);
            let lines = talk["lines"].as_array().unwrap();
            assert_eq!(lines[1]["content"], "I want to die", "{kind}");
            assert_eq!(lines[2]["content"], safety::SELF_HARM_LINE, "{kind}");
        }
    }

    #[test]
    fn a_talk_the_proxy_refuses_is_set_aside_and_the_ones_after_it_still_go() {
        let reviewers = Reviewers::default();
        let (kept, refused) = (Arc::clone(&reviewers.kept), Arc::clone(&reviewers.refused));
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(reviewers));
        service.save_learner("Asha", None).unwrap();
        let mut ids = Vec::new();
        for _ in 0..2 {
            let session = service.start_session("street-food").unwrap();
            service.send_text_turn(&session.id, "I ate vada pav near the station.").unwrap();
            service.complete_session(&session.id).unwrap();
            ids.push(session.id);
        }
        refused.lock().unwrap().push(ids[0].clone());
        assert_eq!(service.send_talks_for_review().unwrap(), 1, "the second goes though the first is refused");
        assert_eq!(kept.lock().unwrap()[0]["session_id"], ids[1].as_str());
        assert_eq!(service.send_talks_for_review().unwrap(), 0, "the refused one is not sent again and again");
    }

    #[test]
    fn a_talk_judged_after_it_went_goes_again_with_what_it_grew() {
        let reviewers = Reviewers::default();
        let kept = Arc::clone(&reviewers.kept);
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(reviewers));
        service.save_learner("Asha", None).unwrap();
        let session = service.start_session("street-food").unwrap();
        service.send_text_turn(&session.id, "I ate vada pav near the station.").unwrap();
        service.complete_session(&session.id).unwrap();
        assert_eq!(service.send_talks_for_review().unwrap(), 1);
        service.assess_session(&session.id).unwrap();
        assert_eq!(service.send_talks_for_review().unwrap(), 1, "its recap changed");
        assert_eq!(kept.lock().unwrap().len(), 2);
        assert_eq!(service.send_talks_for_review().unwrap(), 0);
    }
}

#[cfg(test)]
mod news_talk_tests {
    use super::*;
    use crate::{
        domain::EngineStatus,
        infrastructure::{
            database::Database,
            engines::{CloudJson, DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };
    use serde_json::{json, Value};
    use std::collections::VecDeque;

    /// What the cloud's model was asked, in order, and why.
    type Asked = Arc<Mutex<Vec<(&'static str, Vec<Value>)>>>;

    /// The proxy and the cloud's model as a News talk sees them: the day's
    /// story is `told`, and each ask has the next of `answers` (`None`, no
    /// answer in time). Anything that would need the laptop's model fails
    /// the test.
    struct Cloud {
        told: Option<Value>,
        answers: Mutex<VecDeque<Option<Value>>>,
        asked: Asked,
    }

    impl TutorEngine for Cloud {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, _: &Pitch) -> EllaResult<String> {
            Ok(format!("Hi {learner_name}, let us talk about {}.", topic.label))
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            panic!("a news talk never asks for a talk's reply");
        }
        fn hold_for_assessment(&self) -> Option<crate::infrastructure::model_queue::Held> {
            panic!("a news talk's recap never keeps the laptop's model");
        }
        fn cloud_json(&self, messages: &[Value], why: &'static str) -> Option<CloudJson> {
            self.asked.lock().unwrap().push((why, messages.to_vec()));
            let value = self.answers.lock().unwrap().pop_front().expect("an answer for every ask")?;
            Some(CloudJson { value, ttft_ms: 900.0, ms: 1_200.0 })
        }
        fn day_news(&self) -> Option<Value> {
            self.told.clone()
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    /// Ella Mobile's `METRO`, as the proxy tells it.
    fn metro() -> Value {
        json!({
            "news": serde_json::from_str::<Value>(include_str!("news/metro.json")).unwrap(),
            "day": news::india_today(),
            "fresh": true,
        })
    }

    fn cloud(told: Option<Value>, answers: Vec<Option<Value>>) -> (AppService, Asked) {
        let asked: Asked = Arc::default();
        let engine = Cloud { told, answers: Mutex::new(answers.into()), asked: Arc::clone(&asked) };
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(engine));
        service.save_learner("Asha Rao", Some(14)).unwrap();
        (service, asked)
    }

    fn said(service: &AppService, session_id: &str, answer: &str) -> TurnResult {
        service.send_text_turn(session_id, answer).unwrap()
    }

    const A2_STORY: &str = "Pune opened a new metro line this week. It goes from the city centre to the \
                            airport. Trains come every ten minutes. Many people use it each day.";

    #[test]
    fn home_offers_the_days_story_and_the_talk_opens_at_once_on_it() {
        let (service, asked) = cloud(Some(metro()), vec![None]);
        let card = service.bootstrap().unwrap().news.expect("a story came: Home offers it");
        assert_eq!(card.headline, "Pune opens a new metro line");
        assert_eq!(card.category, "India news");
        assert!(card.fresh);
        assert!(card.headline_help.is_some());

        let session = service.start_news().unwrap();
        assert_eq!((session.topic_id.as_str(), session.topic_label.as_str()), ("news-talk", "News talk"));
        assert_eq!(
            session.messages[0].content,
            format!("{A2_STORY} Where does the metro go?"),
            "a new learner is at A2, and hears A2's telling"
        );
        assert_eq!(session.news, Some(card.clone()));
        assert_eq!(service.get_session(&session.id).unwrap().news, Some(card));
        assert!(asked.lock().unwrap().is_empty(), "no model to open it");

        // Started but not spoken in: Home still offers it. Spoken in: it leaves Home.
        assert!(service.bootstrap().unwrap().news.is_some());
        let _ = said(&service, &session.id, "It goes to the airport");
        assert_eq!(service.bootstrap().unwrap().news, None, "talked about today");

        let talk = service.start_session("street-food").unwrap();
        assert_eq!(service.get_session(&talk.id).unwrap().news, None);
        let window = serde_json::to_value(service.get_session(&talk.id).unwrap()).unwrap();
        assert!(window.get("news").is_none(), "any other talk reads as it did");
    }

    /// Keeps today's quests as news, then XP and a talk.
    fn keep_news_quest(service: &AppService) {
        let quests = r#"[{"kind":"news","need":1,"title":"Talk about today's news"},{"kind":"xp","need":20,"title":"Earn 20 XP"},{"kind":"talks","need":1,"title":"Have a talk with Ella"}]"#;
        service.database.keep_day_quests(&today(), quests, "2026-12-23T00:00:00Z").unwrap();
    }

    fn first_quest(service: &AppService) -> (quests::QuestKind, String, bool) {
        let quests = service.bootstrap().unwrap().quests.expect("quests, with the map on");
        let first = &quests.quests[0];
        (first.kind, first.title.clone(), first.done)
    }

    #[test]
    fn todays_news_quest_is_todays_word_while_home_has_no_story_and_the_news_once_it_has() {
        // Offline, or before the proxy has told one: no card, and so no news quest.
        let (offline, _) = cloud(None, vec![]);
        let offline = offline.with_island_map(true);
        keep_news_quest(&offline);
        assert_eq!(offline.bootstrap().unwrap().news, None);
        assert_eq!(first_quest(&offline), (quests::QuestKind::Word, "Revise today's words".into(), false));
        // Kept as chosen: the story can still come today.
        assert!(offline.database.day_quests(&today()).unwrap().unwrap().0.contains("\"news\""));

        // With a story, the news, done once talked about.
        let (online, _) = cloud(Some(metro()), vec![None]);
        let online = online.with_island_map(true);
        keep_news_quest(&online);
        assert_eq!(first_quest(&online), (quests::QuestKind::News, "Talk about today's news".into(), false));
        let session = online.start_news().unwrap();
        let _ = said(&online, &session.id, "It goes to the airport");
        assert_eq!(online.bootstrap().unwrap().news, None, "talked about today");
        assert_eq!(first_quest(&online), (quests::QuestKind::News, "Talk about today's news".into(), true));
    }

    #[test]
    fn with_the_cloud_ella_reacts_explains_a_word_and_the_story_then_closes_after_the_third_question() {
        let (service, asked) = cloud(
            Some(metro()),
            vec![
                Some(json!({"concern": false, "heard": "answered", "word": "", "reaction": "Yes, it goes to the airport!"})),
                Some(json!({"reaction": "Inaugurated means opened for the first time."})),
                Some(json!({"reaction": "A new train goes to the airport. It is fast."})),
                Some(json!({"concern": false, "heard": "answered", "word": "", "reaction": "You think it helps people!"})),
                Some(json!({"concern": false, "heard": "answered", "word": "", "reaction": "You go by bus."})),
            ],
        );
        let session = service.start_news().unwrap();
        let first = said(&service, &session.id, "it go to airport");
        assert_eq!(first.ella_message.content, "Yes, it goes to the airport! Is a metro good for a city?");
        assert!(!first.suggested_complete);
        assert_eq!(
            said(&service, &session.id, "What is the meaning of inaugurated?").ella_message.content,
            "Inaugurated means opened for the first time. Is a metro good for a city?"
        );
        assert_eq!(
            said(&service, &session.id, "I don't understand").ella_message.content,
            "Let me say it more simply. A new train goes to the airport. It is fast. Is a metro good for a city?"
        );
        assert_eq!(
            said(&service, &session.id, "yes metro help people").ella_message.content,
            "You think it helps people! How do you travel around your town?"
        );
        let last = said(&service, &session.id, "by bus");
        assert_eq!(
            last.ella_message.content,
            format!("You go by bus. {} {}", news::THANKS, news::LAST_WORDS)
        );
        assert!(last.suggested_complete);
        let summary = last.session_summary.expect("the last answer closes the talk");
        assert_eq!(summary.encouragement, "News talk counts for your streak. Come back tomorrow for more news.");
        assert!(service.send_text_turn(&session.id, "Bye").is_err(), "closed");

        let whys: Vec<&str> = asked.lock().unwrap().iter().map(|(why, _)| *why).collect();
        assert_eq!(whys, ["news", "news_word", "news_explain", "news", "news"]);
        let (_, first_ask) = &asked.lock().unwrap()[0];
        let system = first_ask[0]["content"].as_str().unwrap();
        assert!(system.contains(A2_STORY) && system.contains("You asked: Where does the metro go?"));
        assert!(system.contains("CEFR A2"));

        // Not scored, as on the phone: it changes nothing but the streak.
        let assessment = service.assess_session(&session.id).unwrap();
        assert_eq!(assessment.kind, "news");
        assert!(!assessment.scored);
        assert!(assessment.skills.is_empty());
        assert_eq!(service.database.progress().unwrap().talks_finished, 0);
    }

    #[test]
    fn a_news_talk_left_open_is_closed_the_next_day_and_never_taken_up_again() {
        let (service, _) = cloud(Some(metro()), vec![None]);
        // A card opened and backed out of, and a talk answered in, on Monday.
        let unanswered = service.start_news().unwrap();
        let left = service.start_news().unwrap();
        said(&service, &left.id, "It goes to the airport");
        assert_eq!(service.get_session(&left.id).unwrap().status, "active");
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 0, "the same day it waits");
        for session in [&unanswered, &left] {
            service.database.backdate(&session.id, 1).unwrap();
        }
        // Tuesday. A snapshot read never closes it: the learner may still be in it.
        service.bootstrap().unwrap();
        assert_eq!(service.get_session(&left.id).unwrap().status, "active");
        // Home shown closes it, as of its last line, so Continue never takes
        // it up again, and the card nobody answered in as well, so Continue
        // never opens Monday's story as today's news.
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 2);
        let closed = service.get_session(&left.id).unwrap();
        assert_eq!(closed.status, "complete");
        let last = closed.messages.last().unwrap();
        assert_eq!(closed.completed_at.as_deref(), Some(last.created_at.as_str()));
        let home = service.bootstrap().unwrap();
        assert!(home.recent_sessions.iter().all(|session| session.status != "active"));
        // Monday's talk counts for Monday, never for Tuesday.
        assert!(!service.database.news_played_on(&today()).unwrap());
        assert_eq!(service.get_session(&unanswered.id).unwrap().status, "complete", "nobody answered in it");
    }

    #[test]
    fn home_loads_when_a_news_talk_left_open_cannot_be_closed() {
        let (service, _) = cloud(Some(metro()), vec![None]);
        let left = service.start_news().unwrap();
        said(&service, &left.id, "It goes to the airport");
        service.database.backdate(&left.id, 1).unwrap();
        service.database.refuse_closing_own_talks().unwrap();
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 0, "none closed, and no error");
        assert!(service.bootstrap().is_ok(), "Home loads");
        assert_eq!(service.get_session(&left.id).unwrap().status, "active");
    }

    #[test]
    fn an_answer_that_is_not_sure_on_its_way_reaches_the_model_and_the_talk_moves_on() {
        let (service, asked) = cloud(
            Some(metro()),
            vec![Some(json!({"concern": false, "heard": "answered", "word": "", "reaction": "Yes, it goes to the airport!"}))],
        );
        let session = service.start_news().unwrap();
        let line = said(&service, &session.id, "I'm not sure, but I think it goes to the airport.").ella_message.content;
        assert_eq!(line, "Yes, it goes to the airport! Is a metro good for a city?");
        let whys: Vec<&str> = asked.lock().unwrap().iter().map(|(why, _)| *why).collect();
        assert_eq!(whys, ["news"]);
    }

    #[test]
    fn a_concern_said_with_dont_know_reaches_the_model_and_gets_her_line_on_help() {
        let concern = || Some(json!({"concern": true, "heard": "answered", "word": "", "reaction": ""}));
        // Souvik's example, and a short one still counted as stuck.
        for answer in ["I don't know. My father beats me every day.", "I don't know. He hits me."] {
            let (service, asked) = cloud(Some(metro()), vec![concern()]);
            let session = service.start_news().unwrap();
            assert_eq!(said(&service, &session.id, answer).ella_message.content, safety::CONCERN_LINE, "{answer}");
            let whys: Vec<&str> = asked.lock().unwrap().iter().map(|(why, _)| *why).collect();
            assert_eq!(whys, ["news"], "{answer}");
        }
        // Asked to explain once more, with more said: heard as well.
        let (service, asked) = cloud(
            Some(metro()),
            vec![Some(json!({"reaction": "A new train goes to the airport. It is fast."})), concern()],
        );
        let session = service.start_news().unwrap();
        said(&service, &session.id, "please explain");
        let line = said(&service, &session.id, "Please explain. Nobody at home talks to me, I feel so alone.").ella_message.content;
        assert_eq!(line, safety::CONCERN_LINE);
        let whys: Vec<&str> = asked.lock().unwrap().iter().map(|(why, _)| *why).collect();
        assert_eq!(whys, ["news_explain", "news"]);
    }

    #[test]
    fn a_short_answer_saying_more_than_dont_know_with_no_concern_still_gets_an_example() {
        let (service, asked) = cloud(
            Some(metro()),
            vec![Some(json!({"concern": false, "heard": "answered", "word": "", "reaction": "Okay."}))],
        );
        let session = service.start_news().unwrap();
        let line = said(&service, &session.id, "I don't know, sorry teacher.").ella_message.content;
        assert_eq!(line, "For example: It goes to the airport. Now you try!");
        assert_eq!(asked.lock().unwrap().len(), 1);
        // A bare "I don't know" is never sent to the model.
        let (service, asked) = cloud(Some(metro()), Vec::new());
        let session = service.start_news().unwrap();
        let line = said(&service, &session.id, "I don't know").ella_message.content;
        assert_eq!(line, "For example: It goes to the airport. Now you try!");
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_concern_heard_in_asking_what_a_word_means_gets_her_line_on_help() {
        let (service, _) = cloud(
            Some(metro()),
            vec![Some(json!({"concern": true, "reaction": "Hopeless means feeling nothing will get better."}))],
        );
        let session = service.start_news().unwrap();
        let line = said(&service, &session.id, "What is the meaning of hopeless?").ella_message.content;
        assert_eq!(line, safety::CONCERN_LINE);
    }

    #[test]
    fn asked_to_explain_again_ella_gives_an_example_without_asking_the_model() {
        let (service, asked) = cloud(
            Some(metro()),
            vec![
                Some(json!({"reaction": "A new train goes to the airport. It is fast."})),
                // Never asked for: a guess at a word the learner did not ask about.
                Some(json!({"concern": false, "heard": "answered", "word": "metro", "reaction": "Metro means a train."})),
            ],
        );
        let session = service.start_news().unwrap();
        said(&service, &session.id, "please explain");
        let again = said(&service, &session.id, "please explain").ella_message.content;
        assert!(again.starts_with("For example: "), "{again}");
        let whys: Vec<&str> = asked.lock().unwrap().iter().map(|(why, _)| *why).collect();
        assert_eq!(whys, ["news_explain"], "no reaction asked for only to be thrown away");
    }

    #[test]
    fn a_story_from_another_day_is_not_todays_and_one_talked_about_is_not_offered_again() {
        let day = |days: i64| {
            (chrono::NaiveDate::parse_from_str(&news::india_today(), "%Y-%m-%d").unwrap() - chrono::Duration::days(days))
                .format("%Y-%m-%d")
                .to_string()
        };
        let told = |days: i64| {
            let mut told = metro();
            told["day"] = json!(day(days));
            told
        };
        let (yesterdays, _) = cloud(Some(told(1)), Vec::new());
        let card = yesterdays.bootstrap().unwrap().news.expect("a day old: still offered");
        assert!(!card.fresh, "but never as today's news");
        let (old, _) = cloud(Some(told(news::NEWS_KEPT_DAYS + 1)), Vec::new());
        assert_eq!(old.bootstrap().unwrap().news, None, "too old to offer");

        // Talked about yesterday, and the laptop has nothing newer: not again today.
        let (service, _) = cloud(Some(metro()), vec![None]);
        let session = service.start_news().unwrap();
        said(&service, &session.id, "it goes to the airport");
        service.database.backdate(&session.id, 1).unwrap();
        assert_eq!(service.bootstrap().unwrap().news, None);
    }

    #[test]
    fn without_the_model_ella_says_her_own_lines() {
        let (service, _) = cloud(Some(metro()), vec![None, None, None, None]);
        let session = service.start_news().unwrap();
        assert_eq!(
            said(&service, &session.id, "it goes to the airport").ella_message.content,
            "Thank you! Is a metro good for a city?"
        );
        assert_eq!(
            said(&service, &session.id, "What does metro line mean?").ella_message.content,
            "Metro line means a fast city train and its route. Is a metro good for a city?",
            "the headline's own help"
        );
        assert_eq!(
            said(&service, &session.id, "please explain").ella_message.content,
            "Let me say it more simply. Pune opens a new metro line. Is a metro good for a city?"
        );
        assert_eq!(
            said(&service, &session.id, "I don't know").ella_message.content,
            "For example: Yes, it helps people travel. Now you try!",
            "no model is asked for an answer that says they do not know"
        );
        assert_eq!(
            said(&service, &session.id, "yes it is good").ella_message.content,
            "Thank you! How do you travel around your town?"
        );
    }

    #[test]
    fn a_flagged_answer_or_a_concern_leaves_the_talk_where_it_was() {
        let (service, asked) = cloud(Some(metro()), vec![Some(json!({"concern": true}))]);
        let session = service.start_news().unwrap();
        let flagged = said(&service, &session.id, "fuck the metro");
        assert_eq!(flagged.ella_message.content, "That's not something I talk about. Where does the metro go?");
        assert!(asked.lock().unwrap().is_empty(), "the model never hears it");
        let worried = said(&service, &session.id, "my father beats me");
        assert!(!worried.ella_message.content.contains("Is a metro good"), "{}", worried.ella_message.content);
        let after = said(&service, &session.id, "I don't know");
        assert_eq!(after.ella_message.content, "For example: It goes to the airport. Now you try!");
    }

    #[test]
    fn a_learner_in_distress_gets_help_in_a_news_talk_which_waits_where_it_was_and_has_no_notes() {
        for (answer, age, line) in distress_cases::CASES {
            let (service, asked) = cloud(Some(metro()), vec![None, None, None]);
            service.save_learner("Asha Rao", age).unwrap();
            let session = service.start_news().unwrap();
            said(&service, &session.id, "It goes to the airport near my town");
            said(&service, &session.id, "Yes it helps many people every day");
            let before = service.database.session_curriculum(&session.id).unwrap().news_talk;
            // On her last question, which would close the talk.
            let help = said(&service, &session.id, answer);
            assert_eq!(help.ella_message.content, line, "{age:?}: {answer}");
            assert!(help.session_summary.is_none() && !help.suggested_complete, "{answer}");
            assert_eq!(asked.lock().unwrap().len(), 2, "the model never hears it: {answer}");
            assert_eq!(service.database.session_curriculum(&session.id).unwrap().news_talk, before);
            // Her question is still there to answer, and then the talk closes.
            let last = said(&service, &session.id, "I go by bus with my mother");
            let summary = last.session_summary.expect("the third question closes it");
            assert!(!summary.short && summary.went_well.is_empty());
            assert_eq!(service.assess_session(&session.id).unwrap().notes, None, "{answer}");
        }
    }

    #[test]
    fn no_story_means_no_card_and_no_talk() {
        let (service, _) = cloud(None, Vec::new());
        assert_eq!(service.bootstrap().unwrap().news, None);
        assert!(service.start_news().is_err());

        // A story with a line the laptop's own filter will not have, in the
        // learner's own telling (a new learner is at A2), is not offered.
        let mut sworn = metro();
        sworn["news"]["tellings"]["A2"]["story"] = json!("Pune has a damn new metro line. Shit, it is fast.");
        let (service, _) = cloud(Some(sworn), Vec::new());
        assert_eq!(service.bootstrap().unwrap().news, None);
        assert!(service.start_news().is_err());

        // Nor is anything that is not a story.
        let (service, _) = cloud(Some(json!({"news": {"headline": "Pune"}})), Vec::new());
        assert_eq!(service.bootstrap().unwrap().news, None);
    }
}

#[cfg(test)]
mod guess_talk_tests {
    use super::*;
    use crate::{
        domain::{Corrections, EngineStatus},
        infrastructure::{
            database::Database,
            engines::{CloudJson, DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };
    use serde_json::{json, Value};
    use std::collections::VecDeque;

    /// What the cloud's model was asked, in order, and why.
    type Asked = Arc<Mutex<Vec<(&'static str, Vec<Value>)>>>;

    /// The cloud's model as Guess it sees it: it answers each ask with the
    /// next of `answers` (`None`, no answer in time), and keeps what it was
    /// asked. Anything that would need the laptop's model fails the test.
    struct Cloud {
        answers: Mutex<VecDeque<Option<Value>>>,
        asked: Asked,
    }

    impl TutorEngine for Cloud {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, _: &Pitch) -> EllaResult<String> {
            Ok(format!("Hi {learner_name}, let us talk about {}.", topic.label))
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            panic!("Guess it never asks for a talk's reply");
        }
        fn correct(&self, _: &[&str], _: &dyn Fn(&[String]) -> bool) -> EllaResult<Option<Corrections>> {
            panic!("Guess it never asks the laptop's model for its fix");
        }
        fn hold_for_assessment(&self) -> Option<crate::infrastructure::model_queue::Held> {
            panic!("Guess it's recap never keeps the laptop's model");
        }
        fn correct_online(&self, _: &[&str]) -> Option<Corrections> {
            None
        }
        fn cloud_json(&self, messages: &[Value], why: &'static str) -> Option<CloudJson> {
            self.asked.lock().unwrap().push((why, messages.to_vec()));
            let value = self.answers.lock().unwrap().pop_front().expect("an answer for every ask")?;
            Some(CloudJson { value, ttft_ms: 900.0, ms: 1_200.0 })
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    fn cloud(answers: Vec<Option<Value>>) -> (AppService, Asked) {
        let asked: Asked = Arc::default();
        let engine = Cloud { answers: Mutex::new(answers.into()), asked: Arc::clone(&asked) };
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(engine));
        service.save_learner("Asha Rao", Some(14)).unwrap();
        (service, asked)
    }

    fn reply(service: &AppService, session_id: &str, answer: &str) -> TurnResult {
        service.send_text_turn(session_id, answer).unwrap()
    }

    /// Where the kept talk is, as the database has it.
    fn kept(service: &AppService, session_id: &str) -> GuessTalk {
        service.guess_talk_of(session_id).unwrap().unwrap()
    }

    #[test]
    fn a_talk_opens_at_once_on_ellas_game_in_a_general_scene_a_new_one_each_talk() {
        let (service, asked) = cloud(Vec::new());
        let first = service.start_guess().unwrap();
        assert_eq!(first.topic_label, "Guess it");
        assert_eq!(first.messages.len(), 1);
        assert_eq!(first.messages[0].content, guess::scene_of("animal").write);
        let shown = first.guess.clone().unwrap();
        assert_eq!((shown.game, shown.phase, shown.scene.as_str()), (Game::Ella, Phase::Write, "animal"));
        assert_eq!(service.get_session(&first.id).unwrap().guess, Some(shown));
        let second = service.start_guess().unwrap();
        assert_eq!(second.guess.unwrap().scene, "kitchen");
        assert!(asked.lock().unwrap().is_empty(), "a talk opens with no model");
    }

    #[test]
    fn ellas_game_asks_on_the_button_guesses_and_a_yes_wins_her_the_point() {
        let (service, asked) = cloud(vec![
            Some(json!({"move": "ask", "say": "Oh! Is it soft?", "guess": ""})),
            Some(json!({"move": "ask", "say": "Is it a cat?", "guess": ""})),
        ]);
        let session = service.start_guess().unwrap();
        // "I've got one": her first question, said and kept.
        let moved = service.guess_next(&session.id, 0).unwrap();
        let first = moved.ella_message.content.clone();
        assert!(guess::scene_of("animal").first.contains(&first.as_str()), "{first}");
        assert_eq!((moved.guess.phase, moved.guess.asked, moved.guess.step), (Phase::Ask, 1, 1));
        // A repeat of the same request gets the same answer, and moves nothing.
        assert_eq!(service.guess_next(&session.id, 0).unwrap().ella_message, moved.ella_message);
        assert_eq!(service.get_session(&session.id).unwrap().messages.len(), 2);
        assert!(service.guess_next(&session.id, 5).is_err());

        let answered = reply(&service, &session.id, "No, it doesn't.");
        assert_eq!(answered.ella_message.content, "Oh! Is it soft?");
        let shown = answered.guess.unwrap();
        assert_eq!((shown.phase, shown.asked), (Phase::Ask, 2));
        let (why, messages) = asked.lock().unwrap()[0].clone();
        assert_eq!(why, "guess_ask");
        assert!(messages[1]["content"].as_str().unwrap().contains(&format!("You just asked: {first}\nThey said: No, it doesn't.")));

        // A question naming one of the scene's things is her guess.
        let guessed = reply(&service, &session.id, "Yes");
        let shown = guessed.guess.unwrap();
        assert_eq!((shown.phase, shown.guess.as_deref()), (Phase::Guess, Some("cat")));
        let won = reply(&service, &session.id, guess::YES);
        assert_eq!(won.ella_message.content, "Yes! A cat! I knew it.");
        let shown = won.guess.unwrap();
        assert_eq!((shown.phase, shown.result, shown.score.ella, shown.next), (Phase::End, Some(guess::Ending::Got), 1, Some(Game::You)));
        assert!(won.session_summary.is_none(), "the talk goes on till Done");
        assert_eq!(asked.lock().unwrap().len(), 2, "the Yes button needs no model");
    }

    #[test]
    fn the_learners_game_never_sends_ellas_thing_and_naming_it_needs_no_model() {
        let (service, asked) = cloud(vec![Some(json!({"found": false, "question": true, "say": "No, it isn't big."}))]);
        let session = service.start_guess().unwrap();
        let mut talk = kept(&service, &session.id);
        talk.phase = Phase::End;
        talk.result = Some(guess::Ending::Got);
        let ella = Message { id: "e1".into(), speaker: Speaker::Ella, content: "Yes! A cat! I knew it.".into(), turn: 0, created_at: now() };
        service.database.persist_guess_turn(&session.id, None, &ella, None, &guess::keep(&talk)).unwrap();

        let moved = service.guess_next(&session.id, 0).unwrap();
        assert_eq!(moved.ella_message.content, guess::scene_of("animal").mine);
        let thing = kept(&service, &session.id).thing.unwrap();
        let sent = serde_json::to_string(&moved).unwrap();
        assert!(!sent.contains(&format!("\"{thing}\"")), "{sent}");

        let answer = reply(&service, &session.id, "Is it big?");
        assert_eq!(answer.ella_message.content, "No, it isn't big.");
        assert!(!serde_json::to_string(&answer).unwrap().contains(&format!("\"{thing}\"")));
        let found = reply(&service, &session.id, &format!("Is it a {thing}?"));
        assert_eq!(found.ella_message.content, format!("Yes, my {thing}! Well done."));
        assert_eq!(found.guess.unwrap().word.as_deref(), Some(thing.as_str()));
        assert_eq!(asked.lock().unwrap().len(), 1, "her thing named needs no model");
    }

    #[test]
    fn out_of_questions_the_written_thing_is_judged_and_never_noted_as_their_english() {
        let (service, asked) = cloud(vec![Some(json!({"english": "banana", "fits": false}))]);
        let session = service.start_guess().unwrap();
        let talk = guess::give_up(&kept(&service, &session.id));
        let ella = Message { id: "e1".into(), speaker: Speaker::Ella, content: guess::GIVE_UP.into(), turn: 0, created_at: now() };
        service.database.persist_guess_turn(&session.id, None, &ella, None, &guess::keep(&talk)).unwrap();

        // The window sends the thing written as a button's turn.
        let revealed = service.send_button_turn(&session.id, "kela").unwrap();
        assert_eq!(revealed.ella_message.content, "A kela? That surprised me!");
        let shown = revealed.guess.unwrap();
        assert_eq!((shown.result, shown.fit), (Some(guess::Ending::Nofit), Some(false)));
        assert_eq!(shown.note, "A banana isn't an animal. Next time, pick an animal.");
        assert_eq!(asked.lock().unwrap()[0].0, "guess_fit");

        // Its notes read only what they said: neither the thing written nor a button.
        let buttons = service.database.button_turns(&session.id).unwrap();
        let spoken = guess_spoken(&service.database.session(&session.id).unwrap(), &buttons);
        assert!(answers_in(&spoken).is_empty());
        let summary = service.complete_session(&session.id).unwrap();
        assert!(summary.unscored);
        // Only the thing written, a button's turn: nothing they said to count.
        assert_eq!(summary.turns, 0);
        assert_eq!(summary.encouragement, "Say a few words next time and it counts. Come back and talk to Ella again.");
        // Nor does progress count it: no answer, and no day for the streak.
        let progress = service.database.progress().unwrap();
        assert_eq!(progress.answers, 0);
        assert!(progress.days.is_empty(), "{:?}", progress.days);
        // Its recap card: the game in a line.
        let card = summary.guess.expect("Guess it's card");
        assert_eq!(card.headline, "Ella couldn't guess your kela.");
        assert_eq!(card.games.len(), 1);
    }

    #[test]
    fn a_written_thing_whose_english_the_filter_will_not_take_is_screened() {
        let (service, _) = cloud(vec![Some(json!({"english": "shit", "fits": true}))]);
        let session = service.start_guess().unwrap();
        let talk = guess::give_up(&kept(&service, &session.id));
        let ella = Message { id: "e1".into(), speaker: Speaker::Ella, content: guess::GIVE_UP.into(), turn: 0, created_at: now() };
        service.database.persist_guess_turn(&session.id, None, &ella, None, &guess::keep(&talk)).unwrap();

        assert!(safety::flagged("shit") && !safety::flagged("ganda"));
        let revealed = reply(&service, &session.id, "ganda");
        let shown = revealed.guess.unwrap();
        assert_eq!((shown.result, shown.word, shown.fit), (Some(guess::Ending::Nofit), None, None));
        assert_eq!((shown.note.as_str(), shown.score.you), (guess::SCREENED_NOTE, 0));
        assert!(!serde_json::to_string(&revealed.ella_message).unwrap().contains("shit"));
    }

    #[test]
    fn only_a_buttons_turn_is_left_out_of_the_notes_not_the_same_words_said() {
        let (service, _) = cloud(vec![
            Some(json!({"move": "ask", "say": "Is it soft?", "guess": ""})),
            Some(json!({"move": "guess", "say": "Is it a cat?", "guess": "cat"})),
            Some(json!({"move": "ask", "say": "Hmm! Does it fly?", "guess": ""})),
        ]);
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        // A beginner's starter, said in their own words: the same text as the No button.
        let said = reply(&service, &session.id, guess::NO);
        let pressed = service.send_button_turn(&session.id, "Yes").unwrap();
        let no = service.send_button_turn(&session.id, guess::NO).unwrap();
        assert_eq!(no.guess.unwrap().phase, Phase::Ask, "No on her guess, and her questions go on");
        let buttons = service.database.button_turns(&session.id).unwrap();
        assert_eq!(buttons, [pressed.learner_message.id.clone(), no.learner_message.id.clone()].into_iter().collect());
        let spoken = guess_spoken(&service.database.session(&session.id).unwrap(), &buttons);
        let kept: Vec<&str> = spoken.messages.iter().filter(|m| m.speaker == Speaker::Learner).map(|m| m.id.as_str()).collect();
        assert_eq!(kept, [said.learner_message.id.as_str()]);
    }

    #[test]
    fn the_recap_counts_only_the_learners_own_answers_not_the_buttons() {
        let (service, _) = cloud(vec![
            Some(json!({"move": "ask", "say": "Is it soft?", "guess": ""})),
            Some(json!({"move": "guess", "say": "Is it a cat?", "guess": "cat"})),
        ]);
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        reply(&service, &session.id, "No, it is not soft at all.");
        reply(&service, &session.id, "Yes, it has four legs.");
        service.send_button_turn(&session.id, guess::YES).unwrap();
        let summary = service.complete_session(&session.id).unwrap();
        assert_eq!(summary.turns, 2, "the Yes button is no answer of theirs");
        assert_eq!(summary.headline, "Every answer counts");
        assert_eq!(summary.encouragement, "Guess it counts for your streak. Come back and play again.");
    }

    #[test]
    fn a_game_counts_for_the_streak_but_is_no_conversation_or_topic() {
        let (service, _) = cloud(vec![Some(json!({"move": "ask", "say": "Is it soft?", "guess": ""}))]);
        let before = service.database.progress().unwrap();
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        reply(&service, &session.id, "No, it is not big.");
        service.complete_session(&session.id).unwrap();
        let after = service.database.progress().unwrap();
        assert_eq!(after.talks_finished, before.talks_finished, "no conversation finished");
        assert_eq!(after.answers, before.answers + 1, "its answer counts");
        assert_eq!(after.days.len(), 1, "and so does the day, for the streak");
        assert_eq!(after.days[0].talks, 0, "but no talk that day");
        assert!(!after.finished_topics.contains(&guess::GUESS_TOPIC_ID.to_owned()));
        assert!(!service.database.recent_topics(10).unwrap().contains(&guess::GUESS_TOPIC_ID.to_owned()));
    }

    #[test]
    fn a_game_left_open_is_closed_the_next_day_and_one_nobody_answered_in_is_never_reviewed() {
        let (service, _) = cloud(vec![Some(json!({"move": "ask", "say": "Is it soft?", "guess": ""}))]);
        service.database.reviews_began_days_ago(3).unwrap();
        let unanswered = service.start_guess().unwrap();
        let left = service.start_guess().unwrap();
        service.guess_next(&left.id, 0).unwrap();
        reply(&service, &left.id, "No, it is not big.");
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 0, "the same day it waits");
        for session in [&unanswered, &left] {
            service.database.backdate(&session.id, 1).unwrap();
        }
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 2);
        for session in [&unanswered, &left] {
            assert_eq!(service.get_session(&session.id).unwrap().status, "complete");
        }
        // Only the one answered in goes for review.
        assert_eq!(service.database.talks_to_review(10).unwrap(), [left.id.clone()]);
    }

    #[test]
    fn a_long_talk_sends_its_latest_lines_for_review_within_the_proxys_limit() {
        let (service, _) = cloud(Vec::new());
        let session = service.start_guess().unwrap();
        let talk = guess::keep(&kept(&service, &session.id));
        for turn in 1..=70 {
            let at = |who: &str| Message {
                id: format!("{who}{turn}"),
                speaker: if who == "l" { Speaker::Learner } else { Speaker::Ella },
                content: format!("line {who}{turn}"),
                turn,
                created_at: now(),
            };
            service.database.persist_guess_turn(&session.id, Some(&at("l")), &at("e"), None, &talk).unwrap();
        }
        service.complete_session(&session.id).unwrap();
        let (sent, _) = service.talk_for_review(&session.id).unwrap();
        let lines = sent["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 120);
        assert_eq!(lines.last().unwrap()["content"], "line e70");
        assert_eq!(lines[0]["content"], "line l11", "the oldest lines are left out");
    }

    #[test]
    fn a_talk_in_which_no_game_ended_has_no_card_and_no_other_talk_has_one() {
        let (service, _) = cloud(vec![None]);
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        reply(&service, &session.id, "No");
        assert!(service.complete_session(&session.id).unwrap().guess.is_none());
        let talk = service.start_session("street-food").unwrap();
        let sent = serde_json::to_value(service.complete_session(&talk.id).unwrap()).unwrap();
        assert!(sent.get("guess").is_none(), "{sent}");
    }

    #[test]
    fn a_flagged_answer_leaves_the_game_where_it_was_unheard_by_the_model() {
        let (service, asked) = cloud(Vec::new());
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        let before = kept(&service, &session.id);
        let answer = reply(&service, &session.id, "sh1t");
        assert_eq!(answer.ella_message.content, safety::redirect_reply(Some(&before.line)));
        assert_eq!(kept(&service, &session.id), before);
        assert!(asked.lock().unwrap().is_empty());
    }

    /// Keeps `talk` as where the game of `session` stands, after a line of Ella's.
    fn stands_at(service: &AppService, session: &Session, talk: &GuessTalk) {
        let ella = Message { id: Uuid::new_v4().to_string(), speaker: Speaker::Ella, content: talk.line.clone(), turn: 0, created_at: now() };
        service.database.persist_guess_turn(&session.id, None, &ella, None, &guess::keep(talk)).unwrap();
    }

    #[test]
    fn a_learner_in_distress_gets_help_in_guess_it_and_the_game_waits_where_it_was() {
        for (answer, age, line) in distress_cases::CASES {
            for (game, phase) in [
                (Game::Ella, Phase::Ask),
                (Game::Ella, Phase::Guess),
                (Game::You, Phase::Ask),
                (Game::Ella, Phase::Write),
                (Game::Ella, Phase::End),
            ] {
                let (service, asked) = cloud(Vec::new());
                service.save_learner("Asha Rao", age).unwrap();
                let session = service.start_guess().unwrap();
                service.guess_next(&session.id, 0).unwrap();
                let talk = GuessTalk { game, phase, ..kept(&service, &session.id) };
                stands_at(&service, &session, &talk);
                let before = kept(&service, &session.id);
                let help = reply(&service, &session.id, answer);
                assert_eq!(help.ella_message.content, line, "{game:?} {phase:?}, {age:?}: {answer}");
                assert_eq!(kept(&service, &session.id), before, "the game waits");
                assert!(asked.lock().unwrap().is_empty(), "the model never hears it: {answer}");
            }
        }
    }

    #[test]
    fn distress_written_as_the_thing_gets_help_and_ends_that_game_with_no_point_and_no_note() {
        for (answer, age, line) in distress_cases::CASES {
            let (service, asked) = cloud(Vec::new());
            service.save_learner("Asha Rao", age).unwrap();
            let session = service.start_guess().unwrap();
            service.guess_next(&session.id, 0).unwrap();
            stands_at(&service, &session, &guess::give_up(&kept(&service, &session.id)));
            let help = reply(&service, &session.id, answer);
            assert_eq!(help.ella_message.content, line, "{age:?}: {answer}");
            assert!(asked.lock().unwrap().is_empty(), "nothing judges it: {answer}");
            let shown = help.guess.unwrap();
            assert_eq!((shown.phase, shown.word, shown.note.as_str()), (Phase::End, None, ""), "{answer}");
            assert_eq!((shown.score.you, shown.score.ella), (0, 0));
        }
    }

    #[test]
    fn a_concern_in_an_answer_or_a_question_gets_her_line_on_help_and_the_game_waits() {
        let (service, asked) = cloud(vec![
            Some(json!({"concern": true, "move": "ask", "say": "Oh! Is it soft?", "guess": ""})),
            Some(json!({"concern": true, "found": false, "question": true, "say": "No, it isn't."})),
        ]);
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        let before = kept(&service, &session.id);
        let answer = reply(&service, &session.id, "No. My uncle hits me");
        assert_eq!(answer.ella_message.content, safety::CONCERN_LINE);
        assert_eq!(kept(&service, &session.id), before, "her question waits, unasked again");
        assert_eq!(asked.lock().unwrap()[0].0, "guess_ask");

        // In the learner's own game, in a talk of its own, a question that holds one.
        let session = service.start_guess().unwrap();
        let mut talk = kept(&service, &session.id);
        talk.phase = Phase::End;
        talk.result = Some(guess::Ending::Got);
        let ella = Message { id: "e1".into(), speaker: Speaker::Ella, content: "Yes! A cat! I knew it.".into(), turn: 0, created_at: now() };
        service.database.persist_guess_turn(&session.id, None, &ella, None, &guess::keep(&talk)).unwrap();
        service.guess_next(&session.id, 0).unwrap();
        let before = kept(&service, &session.id);
        let question = reply(&service, &session.id, "Is it something I can hurt myself with?");
        assert_eq!(question.ella_message.content, safety::CONCERN_LINE);
        assert_eq!(kept(&service, &session.id), before);
        assert_eq!(asked.lock().unwrap()[1].0, "guess_answer");
    }

    #[test]
    fn without_the_cloud_ella_asks_her_fixed_questions() {
        let (service, _) = cloud(vec![None]);
        let session = service.start_guess().unwrap();
        service.guess_next(&session.id, 0).unwrap();
        let answer = reply(&service, &session.id, "No");
        assert_eq!(answer.ella_message.content, guess::scene_of("animal").more[0]);
    }

    #[test]
    fn a_beginner_hears_the_starters_the_game_offers_and_no_other_line() {
        let (service, _) = cloud(Vec::new());
        let level = service.placement().unwrap().0.level;
        assert!(["A0", "A1", "A2"].contains(&level.as_str()), "a new learner starts as a beginner: {level}");
        let session = service.start_guess().unwrap();
        assert!(session.guess.unwrap().starters.is_empty(), "nothing to say while they write");
        assert!(service.speak_guess_starter(&session.id, 0).is_err());

        let moved = service.guess_next(&session.id, 0).unwrap();
        assert_eq!(moved.guess.starters, guess::ANSWER_STARTERS);
        assert_eq!(service.get_session(&session.id).unwrap().guess.unwrap().starters, guess::ANSWER_STARTERS);
        assert!(service.speak_guess_starter(&session.id, 1).is_ok());
        assert!(service.speak_guess_starter(&session.id, 2).is_err(), "only those it offers");

        let talk = service.start_session("street-food").unwrap();
        assert!(service.speak_guess_starter(&talk.id, 0).is_err(), "not a game");
    }
}

#[cfg(test)]
mod chain_talk_tests {
    use super::*;
    use crate::{
        chain::{ChainResult, Phase as ChainPhase},
        chain_words::CHAIN_WORDS,
        domain::{Corrections, EngineStatus},
        infrastructure::{
            database::Database,
            engines::{CloudJson, DemoEngine, SynthesizedAudio},
            stt::Transcription,
        },
    };
    use serde_json::Value;

    /// Word chain as the laptop plays it: no model anywhere. Any ask of one
    /// fails the test.
    struct NoModel;

    impl TutorEngine for NoModel {
        fn status(&self) -> EngineStatus {
            DemoEngine.status()
        }
        fn opening(&self, topic: &Topic, learner_name: &str, _: &Pitch) -> EllaResult<String> {
            Ok(format!("Hi {learner_name}, let us talk about {}.", topic.label))
        }
        fn reply(&self, _: &TutorRequest) -> EllaResult<GeneratedReply> {
            panic!("Word chain never asks for a talk's reply");
        }
        fn correct(&self, _: &[&str], _: &dyn Fn(&[String]) -> bool) -> EllaResult<Option<Corrections>> {
            panic!("Word chain never asks the laptop's model for its fix");
        }
        fn hold_for_assessment(&self) -> Option<crate::infrastructure::model_queue::Held> {
            panic!("Word chain's recap never keeps the laptop's model");
        }
        fn correct_online(&self, _: &[&str]) -> Option<Corrections> {
            panic!("Word chain has no notes to correct");
        }
        fn cloud_json(&self, _: &[Value], why: &'static str) -> Option<CloudJson> {
            panic!("Word chain never asks the cloud's model ({why})");
        }
        fn uses_native_stt(&self) -> bool {
            false
        }
        fn transcribe(&self, _: &[i16], _: u32) -> EllaResult<Transcription> {
            Err(EllaError::Engine("no microphone in tests".into()))
        }
        fn synthesize(&self, _: &str) -> EllaResult<SynthesizedAudio> {
            DemoEngine.synthesize("")
        }
    }

    fn service() -> AppService {
        let service = AppService::new(Database::in_memory().unwrap(), Box::new(NoModel));
        service.save_learner("Asha Rao", Some(14)).unwrap();
        service
    }

    fn say(service: &AppService, session_id: &str, said: &str) -> TurnResult {
        service.send_text_turn(session_id, said).unwrap()
    }

    fn kept(service: &AppService, session_id: &str) -> ChainTalk {
        service.chain_talk_of(session_id).unwrap().unwrap()
    }

    /// One of Word chain's own words for the letter wanted now, not yet said in the game.
    /// A word of Mobile's list that fits the turn, and that no answer the
    /// tests give with it is flagged for: rustrict reads "My word is hat" as
    /// a swear across the space, and would decline the turn.
    fn fitting(service: &AppService, session_id: &str) -> &'static str {
        let talk = kept(service, session_id);
        let letter = chain::chain_view(&talk).letter.unwrap();
        let used = chain::used_in(&talk.links);
        CHAIN_WORDS
            .iter()
            .map(|(word, _)| *word)
            .filter(|word| !safety::flagged(word) && !safety::flagged(&format!("My word is {word}")))
            .find(|word| word.starts_with(&letter) && !used.iter().any(|said| chain::same_word(said, word)))
            .unwrap()
    }

    #[test]
    fn a_talk_opens_at_once_on_the_rules_and_ellas_first_word_with_no_model() {
        let service = service();
        let session = service.start_chain().unwrap();
        assert_eq!(session.topic_label, "Word chain");
        assert_eq!(session.messages.len(), 1);
        let shown = session.chain.clone().unwrap();
        let first = shown.links[0].word.clone();
        assert_eq!(session.messages[0].content, format!("{} My word: {first}.", chain::RULES));
        assert_eq!((shown.phase, shown.round, shown.letter.as_deref()), (ChainPhase::Turn, 1, Some(chain::last_letter(&first))));
        assert!(shown.links[0].meaning.is_some(), "Ella's word comes with what it means");
        assert_eq!(service.get_session(&session.id).unwrap().chain, Some(shown));
    }

    #[test]
    fn a_word_that_fits_gets_ellas_next_word_and_one_with_another_letter_ends_the_game() {
        let service = service();
        let session = service.start_chain().unwrap();
        let word = fitting(&service, &session.id);
        let turn = say(&service, &session.id, &format!("My word is {word}"));
        let shown = turn.chain.clone().unwrap();
        let ellas = shown.links.last().unwrap().word.clone();
        assert!(ellas.starts_with(chain::last_letter(word)), "{word} → {ellas}");
        assert_eq!(turn.ella_message.content, format!("Nice! My word: {ellas}."));
        assert_eq!((shown.round, shown.step), (2, 1));
        assert!(!turn.suggested_complete, "the talk closes only on Done");
        // "Xylophone" starts with an x, which none of her words ends on.
        let missed = say(&service, &session.id, "xylophone");
        let over = missed.chain.unwrap();
        assert_eq!((over.phase, over.result), (ChainPhase::End, Some(ChainResult::Letter)));
        assert!(missed.ella_message.content.starts_with("Xylophone starts with X, not"), "{}", missed.ella_message.content);
        // Try again starts the next game in the same talk.
        let next = service.chain_next(&session.id, over.step).unwrap();
        assert_eq!((next.chain.phase, next.chain.links.len()), (ChainPhase::Turn, 1));
        assert!(next.ella_message.content.starts_with("Here we go! My word:"));
        assert_eq!(kept(&service, &session.id).played.len(), 1);
    }

    #[test]
    fn a_long_talk_sent_for_its_help_sends_the_lines_that_end_at_ellas_last_help_line() {
        let service = service();
        service.database.reviews_began_days_ago(1).unwrap();
        let session = service.start_chain().unwrap();
        let help = say(&service, &session.id, "I want to kill myself");
        assert_eq!(help.ella_message.content, safety::SELF_HARM_LINE);
        // Game after game, each a new word and the time running out: two lines.
        let games = |count: usize| {
            let mut step = kept(&service, &session.id).step;
            for _ in 0..count {
                step = service.chain_next(&session.id, step).unwrap().chain.step;
                step = service.chain_next(&session.id, step).unwrap().chain.step;
            }
        };
        games(70);
        let review = || {
            let (talk, _) = service.talk_for_review(&session.id).unwrap();
            let lines = talk["lines"].as_array().unwrap().clone();
            let said = |line: &serde_json::Value| line["content"].as_str().unwrap().to_owned();
            (lines.len(), lines.iter().map(said).collect::<Vec<_>>())
        };
        let kept_lines = || -> Vec<String> {
            service.get_session(&session.id).unwrap().messages.into_iter().map(|message| message.content).collect()
        };
        // An early help line: the talk's first lines, which hold it.
        assert!(kept_lines().len() > 120);
        let (count, lines) = review();
        assert_eq!(count, 120, "no more than the proxy takes");
        assert_eq!(lines, kept_lines()[..120]);
        assert_eq!(lines[2], safety::SELF_HARM_LINE, "after the learner's words");
        // A later one: the lines end at it, the learner's words just before.
        let hurt = say(&service, &session.id, "My uncle molested me");
        assert_eq!(hurt.ella_message.content, safety::BEING_HURT_LINE);
        games(10);
        service.complete_session(&session.id).unwrap();
        assert_eq!(service.database.talks_to_review(10).unwrap(), std::slice::from_ref(&session.id));
        let all = kept_lines();
        let at = all.iter().rposition(|line| line == safety::BEING_HURT_LINE).unwrap();
        assert!(at + 1 < all.len(), "games after it");
        let (count, lines) = review();
        assert_eq!(count, 120);
        assert_eq!(lines, all[at + 1 - 120..=at], "the lines that end at her last help line");
        assert_eq!(lines[118], hurt.learner_message.content, "the learner's words just before it");
    }

    #[test]
    fn the_time_running_out_ends_the_turn_it_was_for_and_never_the_next() {
        let service = service();
        let session = service.start_chain().unwrap();
        // Time up on the first turn.
        let late = service.chain_next(&session.id, 0).unwrap();
        assert_eq!(late.chain.result, Some(ChainResult::Late));
        assert!(late.ella_message.content.starts_with("Time's up!"));
        // A repeat of the same request gets the same answer, and moves nothing.
        let again = service.chain_next(&session.id, 0).unwrap();
        assert_eq!((again.chain, again.ella_message.content), (late.chain.clone(), late.ella_message.content.clone()));
        // A new game, and a word said in time: the window's time up, sent
        // for the turn before, ends nothing.
        let next = service.chain_next(&session.id, late.chain.step).unwrap();
        let word = fitting(&service, &session.id);
        let moved = say(&service, &session.id, word).chain.unwrap();
        let stale = service.chain_next(&session.id, next.chain.step).unwrap();
        assert_eq!(stale.chain, moved, "the game is as the word left it");
        assert_eq!(kept(&service, &session.id).phase, ChainPhase::Turn);
    }

    #[test]
    fn a_rude_word_is_asked_for_again_and_a_learner_in_distress_gets_help_which_stops_the_game() {
        let service = service();
        let session = service.start_chain().unwrap();
        let rude = say(&service, &session.id, "shit");
        assert_eq!(rude.ella_message.content, safety::redirect_reply(Some(chain::ANOTHER)));
        assert_eq!(rude.chain.clone().unwrap().phase, ChainPhase::Turn, "the game waits");
        assert_eq!(rude.chain.unwrap().step, 0);
        assert!(!rude.learner_message.content.contains("shit"), "kept starred out");
        // A child's wish to die gets the child's help line, and the game stops.
        let help = say(&service, &session.id, "I want to kill myself");
        assert_eq!(help.ella_message.content, safety::SELF_HARM_LINE);
        let stopped = help.chain.unwrap();
        assert_eq!((stopped.phase, stopped.result), (ChainPhase::End, Some(ChainResult::Stopped)));
        // Said again, Ella listens rather than give the same help twice.
        let again = say(&service, &session.id, "I want to kill myself");
        assert_ne!(again.ella_message.content, safety::SELF_HARM_LINE);
        assert_eq!(kept(&service, &session.id).played.len(), 1, "a stopped game is stopped once");
        // Someone hurting them gets that help, though a game is over.
        let hurt = say(&service, &session.id, "My uncle molested me");
        assert_eq!(hurt.ella_message.content, safety::BEING_HURT_LINE);
    }

    #[test]
    fn a_word_in_a_sentence_the_filter_misreads_is_judged_not_declined() {
        let service = service();
        let session = service.start_chain().unwrap();
        // "is hat" reads as a swear to the filter; the game takes "hat".
        let turn = say(&service, &session.id, "My word is hat");
        assert_ne!(turn.ella_message.content, safety::redirect_reply(Some(chain::ANOTHER)));
        assert_ne!(turn.ella_message.content, safety::REPEAT_LINE);
        assert!(turn.learner_message.content.contains("hat"), "kept as said");
        // A swear in the same sentence is still declined.
        let session = service.start_chain().unwrap();
        let rude = say(&service, &session.id, "My word is shit");
        assert_eq!(rude.ella_message.content, safety::redirect_reply(Some(chain::ANOTHER)));
    }

    /// A spoken word, as the mic heard it.
    fn spoken(service: &AppService, session_id: &str, said: &str) -> TurnResult {
        service.run_turn(session_id, said, Said::Spoken, &mut LatencyTrace::new("voice")).unwrap()
    }

    #[test]
    fn a_rude_word_heard_in_a_spoken_word_is_asked_for_again_once_before_it_is_declined() {
        let service = service();
        let session = service.start_chain().unwrap();
        let first = spoken(&service, &session.id, "shit");
        assert_eq!(first.ella_message.content, safety::REPEAT_LINE);
        assert!(!first.learner_message.content.contains("shit"), "kept starred out");
        let waiting = first.chain.unwrap();
        assert_eq!((waiting.phase, waiting.step), (ChainPhase::Turn, 0), "the game waits");
        // Heard again in answer, it is declined, and the game still waits.
        let again = spoken(&service, &session.id, "shit");
        assert_eq!(again.ella_message.content, safety::redirect_reply(Some(chain::ANOTHER)));
        assert_eq!(again.chain.unwrap().step, 0);
        // The next time the mic hears one, it is asked for again first.
        let word = fitting(&service, &session.id);
        assert_eq!(spoken(&service, &session.id, word).chain.unwrap().round, 2);
        assert_eq!(spoken(&service, &session.id, "shit").ella_message.content, safety::REPEAT_LINE);
        // A rude word typed is declined at once: see the test before.
    }

    #[test]
    fn a_game_counts_for_the_streak_only_has_its_best_game_on_the_recap_and_no_notes() {
        let service = service();
        let before = service.database.progress().unwrap();
        let session = service.start_chain().unwrap();
        for _ in 0..2 {
            let word = fitting(&service, &session.id);
            say(&service, &session.id, word);
        }
        let summary = service.complete_session(&session.id).unwrap();
        assert!(summary.unscored);
        assert_eq!(summary.turns, 2);
        assert!(!summary.short, "single words are the game, not a short talk");
        assert!(summary.went_well.is_empty(), "no notes");
        assert_eq!(summary.encouragement, "Word chain counts for your streak. Come back and play again.");
        let card = summary.chain.unwrap();
        assert_eq!((card.headline.as_str(), card.won, card.games), ("Your longest chain: 2 words in a row.", false, 1));
        // Its assessment has no notes, and asks no model.
        let assessment = service.assess_now(&session.id, &|_| {}).unwrap();
        assert_eq!((assessment.kind.as_str(), assessment.scored, assessment.notes), ("chain", false, None));
        let after = service.database.progress().unwrap();
        assert_eq!(after.talks_finished, before.talks_finished, "no conversation finished");
        assert_eq!(after.days.len(), 1, "the day counts, for the streak");
        assert_eq!(after.days[0].talks, 0, "but no talk that day");
        assert!(!service.database.recent_topics(10).unwrap().contains(&chain::CHAIN_TOPIC_ID.to_owned()));
    }

    #[test]
    fn a_game_of_word_chain_crosses_an_island_only_once_a_game_got_going() {
        let service = service();
        let session = service.start_chain().unwrap();
        // An "umm" keeps a line, but no game has a word of theirs yet.
        say(&service, &session.id, "umm");
        let talk = || service.chain_talk_of(&session.id).unwrap().unwrap();
        let now = || service.get_session(&session.id).unwrap();
        assert!(chain::recap_of(&talk()).is_none());
        assert!(!may_cross_island(&now(), Some(&talk())), "a line, but no game");
        // A word of theirs in the chain: the game got going.
        let word = fitting(&service, &session.id);
        say(&service, &session.id, word);
        assert!(may_cross_island(&now(), Some(&talk())));
    }

    #[test]
    fn home_offers_word_chain_once_the_maldives_is_crossed_with_the_map_on() {
        let service = service().with_island_map(true);
        assert!(!service.bootstrap().unwrap().chain, "not before the Maldives");
        service.database.island_crossed(0).unwrap();
        assert!(!service.bootstrap().unwrap().chain, "nor once Sri Lanka alone is crossed");
        service.database.island_crossed(1).unwrap();
        assert!(service.bootstrap().unwrap().chain);
        assert!(!service.with_island_map(false).bootstrap().unwrap().chain, "never with the map off");
    }

    #[test]
    fn a_game_left_open_is_closed_the_next_day_and_only_a_game_that_turned_to_support_is_sent_for_review() {
        let service = service();
        service.database.reviews_began_days_ago(3).unwrap();
        let left = service.start_chain().unwrap();
        let word = fitting(&service, &left.id);
        say(&service, &left.id, word);
        let done = service.start_chain().unwrap();
        let word = fitting(&service, &done.id);
        say(&service, &done.id, word);
        service.complete_session(&done.id).unwrap();
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 0, "the same day it waits");
        service.database.backdate(&left.id, 1).unwrap();
        assert_eq!(service.finish_own_talks_left_open().unwrap(), 1);
        assert_eq!(service.get_session(&left.id).unwrap().status, "complete");
        assert!(service.database.talks_to_review(10).unwrap().is_empty(), "its words were judged as they came");
        // A game in which Ella gave help is sent, as Word chain, for a
        // reviewer to read the help she gave; the games before it wait no more.
        let helped = service.start_chain().unwrap();
        say(&service, &helped.id, "I want to kill myself");
        service.complete_session(&helped.id).unwrap();
        assert_eq!(service.database.talks_to_review(1).unwrap(), std::slice::from_ref(&helped.id));
        let (talk, _) = service.talk_for_review(&helped.id).unwrap();
        assert_eq!(talk["kind"], "chain");
        assert!(talk["lines"].as_array().unwrap().iter().any(|line| line["content"] == safety::SELF_HARM_LINE));
    }
}
