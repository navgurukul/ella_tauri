use std::sync::Arc;

use tauri::{ipc::Channel, AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    analytics::{self, Sent},
    application::AppService,
    desktop_settings::{DesktopSettings, DesktopSettingsStore},
    domain::{
        AppSnapshot, Assessment, ChainMoved, GuessMoved, Learner, LevelView, Session, SessionSummary, SpokenLine,
        TurnResult,
    },
    error::EllaResult,
    lesson_steps::KeptStep,
    setup::{Setup, SetupProgress},
    telemetry::{self, UpdateStep, UPDATE_STEPS},
    tray,
};

pub struct AppState(pub Arc<AppService>);

pub struct SetupState(pub Arc<Setup>);

// Every command hops to a blocking thread: Tauri runs command bodies on the
// main thread, and the STT/LLM/TTS pipeline (and even the 2s engine health
// probes in bootstrap) would otherwise freeze the window and show the macOS
// spinner until the turn finishes.
async fn off_main_thread<T, F>(task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> EllaResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| format!("background task failed: {error}"))?
        .map_err(|error| error.to_string())
}

/// A batch of the window's Google Analytics events (`src/lib/analytics.ts`),
/// sent through the proxy: `sent`, `dropped` (refused as written), `later`
/// (keep it and try again) or `off` (this laptop sends none: keep nothing).
#[tauri::command]
pub async fn send_analytics(
    state: State<'_, AppState>,
    batch: serde_json::Value,
) -> Result<&'static str, String> {
    if !analytics::analytics_enabled() {
        return Ok(Sent::Off.as_str());
    }
    let service = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || analytics::outcome(service.send_analytics(&batch)))
        .await
        .map(Sent::as_str)
        .map_err(|error| format!("background task failed: {error}"))
}

/// Whether this is the Microsoft Store build, which the Store updates: the
/// window then never looks for an update of its own (`install::STORE_BUILD`).
#[tauri::command]
pub fn store_build() -> bool {
    crate::install::STORE_BUILD
}

/// Whether the Store build finds the GitHub copy installed beside it, so
/// Home can warn that the two share the learners
/// (`install::store_beside_github`). Always false outside the Store build.
#[tauri::command]
pub fn store_beside_github() -> bool {
    crate::install::store_beside_github()
}

/// One of the updater's steps, which run in the window, kept in
/// latency.jsonl as an `ella_update` event. A step the updater does not name
/// is dropped rather than written, and its words are kept short.
#[tauri::command]
pub fn record_update(
    step: String,
    version: Option<String>,
    ms: Option<u64>,
    bytes: Option<u64>,
    via: Option<String>,
    error: Option<String>,
) {
    let Some(step) = UPDATE_STEPS.iter().copied().find(|known| *known == step) else {
        eprintln!("[update] not an update step: {step:?}");
        return;
    };
    let via = via
        .as_deref()
        .and_then(|via| ["restart", "close"].into_iter().find(|known| *known == via));
    telemetry::update_step(&UpdateStep {
        step,
        version: version.map(|version| telemetry::brief(&version, 32)),
        ms,
        bytes,
        via,
        error: error.map(|error| telemetry::brief(&error, 160)),
    });
}

#[tauri::command]
pub async fn bootstrap(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let service = state.0.clone();
    off_main_thread(move || service.bootstrap()).await
}

/// Home is shown: the word and news talks left open on an earlier day are closed.
#[tauri::command]
pub async fn finish_own_talks_left_open(state: State<'_, AppState>) -> Result<usize, String> {
    let service = state.0.clone();
    off_main_thread(move || service.finish_own_talks_left_open()).await
}

/// Where setup has got to, for a window that opened, or reloaded, after the
/// event that said so. Only a lock and a clone, so it stays on the main thread.
#[tauri::command]
pub fn setup_state(setup: State<'_, SetupState>) -> SetupProgress {
    setup.0.latest()
}

/// "Try again" on the setup screen. The run starts on its own thread and
/// reports through the setup event; this answers at once with where things
/// stand, which a second press while it runs leaves unchanged.
#[tauri::command]
pub fn retry_setup(setup: State<'_, SetupState>) -> SetupProgress {
    setup.0.retry();
    setup.0.latest()
}

#[tauri::command]
pub async fn save_learner(
    state: State<'_, AppState>,
    name: String,
    age: Option<u8>,
) -> Result<Learner, String> {
    let service = state.0.clone();
    off_main_thread(move || service.save_learner(&name, age)).await
}

/// Sign the learner open now back in, with their PIN if they have one.
#[tauri::command]
pub async fn log_in(state: State<'_, AppState>, pin: Option<String>) -> Result<Learner, String> {
    let service = state.0.clone();
    off_main_thread(move || service.log_in(pin.as_deref())).await
}

/// Choose a PIN, or change it with the one it replaces.
#[tauri::command]
pub async fn set_pin(
    state: State<'_, AppState>,
    pin: String,
    current: Option<String>,
) -> Result<Learner, String> {
    let service = state.0.clone();
    off_main_thread(move || service.set_pin(&pin, current.as_deref())).await
}

#[tauri::command]
pub async fn log_out(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let service = state.0.clone();
    off_main_thread(move || service.log_out()).await
}

/// The learner picker: open this learner and sign them in, with their PIN.
/// How Ella behaves on this laptop while her window is closed. Whether she
/// starts with the laptop is read from the operating system, which keeps it.
/// The Microsoft Store build never starts with the laptop: a packaged app's
/// registry writes are its own, which Windows does not read at start-up.
#[tauri::command]
pub fn desktop_settings(app: AppHandle, settings: State<'_, DesktopSettingsStore>) -> DesktopSettings {
    let mut current = settings.get();
    if crate::install::STORE_BUILD {
        current.start_with_laptop = false;
        return current;
    }
    match app.autolaunch().is_enabled() {
        Ok(on) => current.start_with_laptop = on,
        Err(error) => eprintln!("[settings] could not tell whether Ella starts with the laptop: {error}"),
    }
    current
}

/// Keeps the window's choices, and asks the operating system to start Ella
/// with the laptop, or not, when that changed. Answers with what is now in
/// force.
#[tauri::command]
pub fn save_desktop_settings(
    app: AppHandle,
    settings: State<'_, DesktopSettingsStore>,
    chosen: DesktopSettings,
) -> Result<DesktopSettings, String> {
    // Checked before anything changes, so a bad reminder time leaves the
    // laptop's start-up list alone too.
    let mut chosen = chosen.checked().map_err(|error| error.to_string())?;
    if crate::install::STORE_BUILD {
        chosen.start_with_laptop = false;
        return settings.save(chosen).map_err(|error| error.to_string());
    }
    let autolaunch = app.autolaunch();
    if autolaunch.is_enabled().ok() != Some(chosen.start_with_laptop) {
        let changed = if chosen.start_with_laptop { autolaunch.enable() } else { autolaunch.disable() };
        changed.map_err(|error| format!("Ella could not change whether she starts with the laptop: {error}"))?;
    }
    settings.save(chosen).map_err(|error| error.to_string())
}

/// An update has downloaded: worth a notification only when the window that
/// shows its own message is hidden.
#[tauri::command]
pub fn update_ready(app: AppHandle, version: String) {
    if tray::window_hidden(&app) {
        tray::notify(
            &app,
            "A new version of Ella is ready",
            &format!(
                "Open Ella and choose Restart to update to {}.",
                telemetry::brief(&version, 32)
            ),
        );
    }
}

#[tauri::command]
pub async fn switch_profile(
    state: State<'_, AppState>,
    id: String,
    pin: Option<String>,
) -> Result<Learner, String> {
    let service = state.0.clone();
    off_main_thread(move || service.switch_profile(&id, pin.as_deref())).await
}

/// "Add a learner": sign out, and open an empty learner for onboarding.
#[tauri::command]
pub async fn new_profile(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let service = state.0.clone();
    off_main_thread(move || service.new_profile()).await
}

#[tauri::command]
pub async fn save_avatar_color(
    state: State<'_, AppState>,
    color: String,
) -> Result<Learner, String> {
    let service = state.0.clone();
    off_main_thread(move || service.save_avatar_color(&color)).await
}

#[tauri::command]
pub async fn start_session(
    state: State<'_, AppState>,
    topic_id: String,
) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_session(&topic_id)).await
}

/// Ella's lesson, the one she has ready: Home's Today's talk once she has
/// one, and the mentor card's "Start the lesson".
#[tauri::command]
pub async fn start_lesson(state: State<'_, AppState>) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_lesson()).await
}

/// Quick practice: the learner's answers to the written step before Ella's
/// lesson on `skill`, one character a question (the place picked, or `-`).
/// `done` once every question has its answer: the lesson is then theirs.
#[tauri::command]
pub async fn keep_lesson_step(
    state: State<'_, AppState>,
    skill: String,
    answers: String,
) -> Result<KeptStep, String> {
    let service = state.0.clone();
    off_main_thread(move || service.keep_lesson_step(&skill, &answers)).await
}

/// Quick practice: question `index` of the step for `skill` said by Ella,
/// with its right answer in it.
#[tauri::command]
pub async fn speak_lesson_step(
    state: State<'_, AppState>,
    skill: String,
    index: usize,
) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_lesson_step(&skill, index)).await
}

/// Ella's introduction in onboarding: what she says on `page`.
#[tauri::command]
pub async fn speak_intro(state: State<'_, AppState>, page: usize) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_intro(page)).await
}

/// Keeps an answer to a question of Ella's introduction; `None` for one
/// skipped.
#[tauri::command]
pub async fn keep_onboarding_answer(
    state: State<'_, AppState>,
    field: String,
    value: Option<String>,
) -> Result<crate::onboarding_intro::OnboardingAnswers, String> {
    let service = state.0.clone();
    off_main_thread(move || service.keep_onboarding_answer(&field, value.as_deref())).await
}

/// Word of the day: the talk on today's word, from Home's daily card.
#[tauri::command]
pub async fn start_word(state: State<'_, AppState>) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_word()).await
}

/// News talk: the talk on the day's story, from Home's news card.
#[tauri::command]
pub async fn start_news(state: State<'_, AppState>) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_news()).await
}

/// Guess it: a guessing game with Ella.
#[tauri::command]
pub async fn start_guess(state: State<'_, AppState>) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_guess()).await
}

/// Word chain: a word game with Ella.
#[tauri::command]
pub async fn start_chain(state: State<'_, AppState>) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_chain()).await
}

/// A Word chain talk moved on with no word of the learner's: the time ran
/// out, or Try again or Play again. `after` is the step the window last had.
#[tauri::command]
pub async fn chain_next(
    state: State<'_, AppState>,
    session_id: String,
    after: u32,
) -> Result<ChainMoved, String> {
    let service = state.0.clone();
    off_main_thread(move || service.chain_next(&session_id, after)).await
}

/// A Guess it talk moved on by a button: "I've got one", "Now you guess" or
/// "Play again". `after` is the step the window last had.
#[tauri::command]
pub async fn guess_next(
    state: State<'_, AppState>,
    session_id: String,
    after: u32,
) -> Result<GuessMoved, String> {
    let service = state.0.clone();
    off_main_thread(move || service.guess_next(&session_id, after)).await
}

/// The placement chat: onboarding's first talk, or the one the level map
/// offers a learner who never had it.
#[tauri::command]
pub async fn start_placement(state: State<'_, AppState>) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_placement()).await
}

#[tauri::command]
pub async fn start_chore(
    state: State<'_, AppState>,
    chore_id: String,
) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.start_chore(&chore_id)).await
}

#[tauri::command]
pub async fn speak_opening(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_opening(&session_id)).await
}

#[tauri::command]
pub async fn speak_retry_prompt(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_retry_prompt(&session_id)).await
}

/// One of the recap's fixes, said right: the `index`-th, the first when the
/// window does not say.
#[tauri::command]
pub async fn speak_fix(
    state: State<'_, AppState>,
    session_id: String,
    index: Option<usize>,
) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_fix(&session_id, index.unwrap_or(0))).await
}

/// A beginner's starter in a Guess it game, said by Ella, by its place.
#[tauri::command]
pub async fn speak_guess_starter(
    state: State<'_, AppState>,
    session_id: String,
    index: usize,
) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_guess_starter(&session_id, index)).await
}

/// Today's word, said by Ella: the speaker on a word talk's card.
#[tauri::command]
pub async fn speak_word(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SpokenLine, String> {
    let service = state.0.clone();
    off_main_thread(move || service.speak_word(&session_id)).await
}

#[tauri::command]
pub async fn get_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Session, String> {
    let service = state.0.clone();
    off_main_thread(move || service.get_session(&session_id)).await
}

#[tauri::command]
pub async fn send_text_turn(
    state: State<'_, AppState>,
    session_id: String,
    text: String,
    button: Option<bool>,
) -> Result<TurnResult, String> {
    let service = state.0.clone();
    // A button's turn (Guess it's Yes and No, and the thing written) is
    // marked so: it is no English of the learner's.
    if button == Some(true) {
        return off_main_thread(move || service.send_button_turn(&session_id, &text)).await;
    }
    off_main_thread(move || service.send_text_turn(&session_id, &text)).await
}

#[tauri::command]
pub async fn send_voice_turn(
    state: State<'_, AppState>,
    session_id: String,
    samples: Vec<i16>,
    sample_rate: u32,
    browser_transcript: Option<String>,
) -> Result<TurnResult, String> {
    let service = state.0.clone();
    off_main_thread(move || {
        service.send_voice_turn(&session_id, samples, sample_rate, browser_transcript)
    })
    .await
}

#[tauri::command]
pub async fn begin_voice_stream(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<String, String> {
    let service = state.0.clone();
    off_main_thread(move || service.begin_voice_stream(&session_id)).await
}

#[tauri::command]
pub async fn push_voice_stream(
    state: State<'_, AppState>,
    stream_id: String,
    samples: Vec<i16>,
    sample_rate: u32,
) -> Result<(), String> {
    let service = state.0.clone();
    off_main_thread(move || service.push_voice_stream(&stream_id, samples, sample_rate)).await
}

#[tauri::command]
pub async fn cancel_voice_stream(
    state: State<'_, AppState>,
    stream_id: String,
) -> Result<(), String> {
    let service = state.0.clone();
    off_main_thread(move || {
        service.cancel_voice_stream(&stream_id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn finish_voice_stream_turn(
    state: State<'_, AppState>,
    stream_id: String,
    tail_samples: Vec<i16>,
    sample_rate: u32,
    browser_transcript: Option<String>,
) -> Result<TurnResult, String> {
    let service = state.0.clone();
    off_main_thread(move || {
        service.finish_voice_stream_turn(&stream_id, tail_samples, sample_rate, browser_transcript)
    })
    .await
}

#[tauri::command]
pub async fn complete_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<SessionSummary, String> {
    let service = state.0.clone();
    off_main_thread(move || service.complete_session(&session_id)).await
}

/// What a finished talk did for the learner. Slow the first time — the model
/// reads the talk — and kept, so asking again is instant and counts nothing
/// twice. `scored` hears the assessment as soon as the talk is scored, before
/// its fixes are in: see `AppService::assess_session_with`.
#[tauri::command]
pub async fn assess_session(
    state: State<'_, AppState>,
    session_id: String,
    scored: Channel<Assessment>,
) -> Result<Assessment, String> {
    let service = state.0.clone();
    off_main_thread(move || {
        service.assess_session_with(&session_id, &|assessment| {
            // Losing it costs the recap its early skills, nothing else: the
            // whole assessment still comes back.
            if let Err(error) = scored.send(assessment.clone()) {
                eprintln!("[recap] could not hand the scores over early: {error}");
            }
        })
    })
    .await
}

/// The island a finished talk crossed, for the recap's card; `None` when it
/// crossed none, and while the island map is switched off. Asked once the
/// talk's assessment is in, which is when the crossing is made.
#[tauri::command]
pub async fn island_crossing(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<crate::islands::Crossing>, String> {
    let service = state.0.clone();
    off_main_thread(move || service.island_crossing(&session_id)).await
}

/// The day's quests as the talk `session_id` left them, and the ones it
/// finished, for its recap (`crate::quests`). `None` while the island map is
/// switched off, for a level check, and for a talk the learner never spoke in.
#[tauri::command]
pub async fn talk_quests(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<crate::quests::QuestsAfterTalk>, String> {
    let service = state.0.clone();
    off_main_thread(move || service.talk_quests(&session_id)).await
}

/// What the talk `session_id` earned in shells and how it grew the pet, for
/// its recap (`crate::pets::TalkPet`). `None` while the island map is
/// switched off.
#[tauri::command]
pub async fn talk_pet(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<crate::pets::TalkPet>, String> {
    let service = state.0.clone();
    off_main_thread(move || service.talk_pet(&session_id)).await
}

/// Opens the chest of `day`'s quests, once all of them are done: the shells
/// it held, all the learner has now, and today's quests after.
#[tauri::command]
pub async fn open_quest_chest(state: State<'_, AppState>, day: String) -> Result<crate::quests::ChestOpened, String> {
    let service = state.0.clone();
    off_main_thread(move || service.open_quest_chest(&day)).await
}

/// The pet's page (`crate::pets`): the learner's shells, their friends,
/// their pet and its story, and the closet. Refused while the island map is
/// switched off.
#[tauri::command]
pub async fn pet_page(state: State<'_, AppState>) -> Result<crate::pets::PetPage, String> {
    let service = state.0.clone();
    off_main_thread(move || service.pet_page()).await
}

/// Makes `animal` the friend with the learner, or with `meet_only` meets it
/// without switching; answers with the pet's page, and how a friend come
/// back to grew while it was away.
#[tauri::command]
pub async fn choose_pet(
    state: State<'_, AppState>,
    animal: String,
    meet_only: Option<bool>,
) -> Result<crate::pets::PetPage, String> {
    let service = state.0.clone();
    off_main_thread(move || service.choose_pet(&animal, meet_only.unwrap_or(false))).await
}

/// Buys `item` in the shop, which the learner's pet then wears; answers with
/// the pet's page.
#[tauri::command]
pub async fn buy_for_pet(state: State<'_, AppState>, item: String) -> Result<crate::pets::PetPage, String> {
    let service = state.0.clone();
    off_main_thread(move || service.buy_for_pet(&item)).await
}

/// Sets the learner's streak goal to `days`, 0 being "Not now"; answers
/// with where they stand with it after.
#[tauri::command]
pub async fn set_streak_goal(state: State<'_, AppState>, days: u32) -> Result<crate::streak_goals::GoalStanding, String> {
    let service = state.0.clone();
    off_main_thread(move || service.set_streak_goal(days)).await
}

/// Puts `item`, a thing of the learner's, on their pet; or, with no item,
/// takes off what is in `slot`. Answers with the pet's page.
#[tauri::command]
pub async fn wear_on_pet(
    state: State<'_, AppState>,
    item: Option<String>,
    slot: Option<String>,
) -> Result<crate::pets::PetPage, String> {
    let service = state.0.clone();
    off_main_thread(move || service.wear_on_pet(item.as_deref(), slot.as_deref())).await
}

/// The level map: every level, lowest first, as it stands for the learner.
#[tauri::command]
pub async fn levels(state: State<'_, AppState>) -> Result<Vec<LevelView>, String> {
    let service = state.0.clone();
    off_main_thread(move || service.levels()).await
}

/// The page's own size in CSS pixels, sent when it loads and on every resize,
/// so the page can be zoomed to the design's room. See `window_fit`.
#[tauri::command]
pub fn fit_page_zoom(window: tauri::WebviewWindow, width: f64, height: f64) {
    crate::window_fit::zoom_to_page(&window, width, height);
}
