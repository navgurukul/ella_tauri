mod analytics;
pub mod application;
mod background;
pub mod chain;
pub mod chain_words;
pub use ella_prompts::curriculum;
mod desktop_settings;
pub mod domain;
pub mod error;
pub mod guess;
pub mod infrastructure;
mod install;
pub mod islands;
pub mod lesson;
pub mod lesson_steps;
mod ipc;
mod machine;
pub mod news;
pub mod onboarding_intro;
pub mod pets;
pub mod pin;
pub mod placement_recheck;
pub mod profiles;
pub mod quests;
pub mod streak_goals;
pub use ella_prompts::notes;
pub use ella_prompts::progress;
mod setup;
pub use ella_prompts::skill_forms;
mod telemetry;
mod telemetry_policy;
mod telemetry_queue;
mod telemetry_switch;
pub mod topics;
mod tray;
pub mod vocab;
pub mod word_cards;
pub mod words;
pub mod xp;
mod window_fit;

use std::{
    sync::{Arc, Weak},
    thread,
    time::Duration,
};

use application::{AppService, SpeechBroadcast};
use desktop_settings::DesktopSettingsStore;
use domain::SpeechStreamEvent;
use infrastructure::{
    database::Database,
    engine_manager::DeferredEngine,
    engines::{engine_from_environment, resolved_mode, EnginePaths},
};
use ipc::{AppState, SetupState};
use profiles::Profiles;
use setup::{Setup, SetupProgress, SetupSink};
use tauri::{AppHandle, Emitter, Manager};

/// The event name the window listens on for mid-turn speech.
pub const SPEECH_STREAM_EVENT: &str = "ella://speech-segment";

/// Setup progress: model downloads on a first run, then the model load. See
/// `setup` for why the window also asks for it.
pub const SETUP_EVENT: &str = "ella://setup";

/// Sends each setup announcement to the window as it happens. The window
/// also asks for the latest one when it opens, so a lost event costs nothing.
struct WindowSetup(AppHandle);

impl SetupSink for WindowSetup {
    fn announce(&self, progress: &SetupProgress) {
        let _ = self.0.emit(SETUP_EVENT, progress);
        tray::setup_changed(&self.0, progress);
    }
}

/// Pushes each synthesized sentence to the window the moment Piper finishes it,
/// so playback starts while the model is still writing the rest of the reply.
struct WindowSpeech(AppHandle);

impl SpeechBroadcast for WindowSpeech {
    fn speak(&self, event: SpeechStreamEvent) {
        if let Err(error) = self.0.emit(SPEECH_STREAM_EVENT, &event) {
            // Losing a segment costs this sentence's early playback, nothing
            // else: the whole reply still arrives with the turn result.
            eprintln!("[LATENCY]     tts> could not push speech segment: {error}");
        }
    }
}

/// Shuts the engine down, and folds the database's log into `ella.sqlite3`,
/// when Tauri clears the app's resource table.
///
/// On Windows the updater runs the installer and then calls `process::exit`
/// itself, which skips `RunEvent::Exit`; the only thing it does first is
/// `cleanup_before_exit`, which drops every entry in this table. Without the
/// guard, llama-server would outlive the app and still hold the files the
/// installer is trying to replace.
struct EngineShutdownGuard(Arc<AppService>);

impl tauri::Resource for EngineShutdownGuard {}

impl Drop for EngineShutdownGuard {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}

/// Managed once Ella's icon is in the tray: only then may closing the window
/// hide it rather than quit.
struct TrayInstalled;

/// What the laptop passes when it starts Ella at sign-in (`tauri-plugin-
/// autostart`): she starts hidden in the tray and loads her model there.
const START_HIDDEN: &str = "--hidden";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // First, so a second launch hands over before anything else starts:
    // it never opens the database or loads a model, and the Ella already
    // running in the tray shows her window instead.
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)));
    // Both plugins exist for one flow: download a signed update, install it,
    // restart into it. A Store build has no updater: the Store updates it
    // (`install::STORE_BUILD`), and the window never asks.
    #[cfg(not(feature = "store"))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .plugin(tauri_plugin_process::init())
        // "Ella is ready", when setup ends behind a hidden window (tray.rs).
        .plugin(tauri_plugin_notification::init())
        // "Start Ella when the laptop starts", in the window's settings.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![START_HIDDEN]),
        ))
        .setup(|app| {
            // The running build's version in the title bar, where a tester can
            // read it off a screenshot. Taken from the bundle rather than
            // written into tauri.conf.json, so it follows an update.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title(&format!(
                    "Ella {} — Speak English every day",
                    app.package_info().version
                ));
                window_fit::zoom_to_window(&window);
            }
            let data_dir = app.path().app_data_dir()?;
            let packaged_engine_root = app
                .path()
                .resource_dir()
                .ok()
                .map(|directory| directory.join("engines"));
            std::fs::create_dir_all(&data_dir)?;
            // Before the tray, whose close button reads it.
            app.manage(DesktopSettingsStore::open(&data_dir));
            // Latency/error events and Canary failure audio outlive the
            // session so improvements can be reviewed over time. The events
            // leave in batches the telemetry policy allows: what runs, and
            // where the batches go, is decided in one place, telemetry_switch
            // (on, and sent, in an installed copy).
            telemetry_switch::start(data_dir.join("telemetry"));
            if std::env::var_os("ELLA_STT_DEBUG_DIR").is_none() {
                std::env::set_var("ELLA_STT_DEBUG_DIR", data_dir.join("stt-failures"));
            }
            // One database file per learner; the one in use last opens now.
            let profiles = Profiles::open(&data_dir);
            let database = Database::open(&profiles.active_path())?;
            // Weights are downloaded rather than bundled, so they live beside
            // the database in app data — the one directory an installed build
            // may write to.
            let models_root = data_dir.join("models");
            let paths = EnginePaths {
                engine_root: packaged_engine_root,
                models_root: Some(models_root.clone()),
            };

            let sink = Box::new(WindowSetup(app.handle().clone()));
            let (service, setup) = if resolved_mode(&paths) == "local" {
                // First run has 2.3 GB to fetch and a 2 GB model to load. The
                // window opens now, on the setup screen, and the engine
                // arrives underneath it.
                let deferred = DeferredEngine::new("Ella is getting set up.");
                let setup = Setup::deferred(sink, deferred.slot(), paths, models_root);
                (Arc::new(AppService::new(database, Box::new(deferred)).with_profiles(profiles)), setup)
            } else {
                (
                    Arc::new(AppService::new(database, engine_from_environment(paths)).with_profiles(profiles)),
                    Setup::ready(sink),
                )
            };
            if let Err(error) = service.sign_out_on_shared_laptop() {
                eprintln!("[profiles] could not sign out on a shared laptop: {error}");
            }
            // Before setup starts, so the icon is there for its first
            // announcement. A missing icon costs the way back to a hidden
            // window, so the window closes for real without one (see
            // `on_window_event`).
            let in_tray = match tray::install(app.handle(), &setup.latest()) {
                Ok(()) => {
                    app.manage(TrayInstalled);
                    true
                }
                Err(error) => {
                    eprintln!("[tray] could not put Ella in the tray: {error}");
                    false
                }
            };
            // Started by the laptop, Ella stays in the tray and gets ready
            // there; without a tray to open her from, she shows as usual.
            if in_tray && std::env::args().any(|arg| arg == START_HIDDEN) {
                tray::start_hidden(app.handle());
            } else if let Some(window) = app.get_webview_window("main") {
                window_fit::show_fitted(&window);
            }
            setup.start();
            app.manage(SetupState(setup));
            service.set_speech_broadcast(Arc::new(WindowSpeech(app.handle().clone())));
            app.manage(AppState(Arc::clone(&service)));
            send_talks_for_review(Arc::downgrade(&service));
            app.resources_table().add(EngineShutdownGuard(service));
            background::start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.app_handle().try_state::<TrayInstalled>().is_some() {
                tray::on_window_event(window, event);
            }
        })
        .invoke_handler(tauri::generate_handler![
            ipc::bootstrap,
            ipc::store_build,
            ipc::store_beside_github,
            ipc::finish_own_talks_left_open,
            ipc::setup_state,
            ipc::retry_setup,
            ipc::save_learner,
            ipc::log_in,
            ipc::set_pin,
            ipc::log_out,
            ipc::save_avatar_color,
            ipc::desktop_settings,
            ipc::save_desktop_settings,
            ipc::update_ready,
            ipc::switch_profile,
            ipc::new_profile,
            ipc::start_session,
            ipc::start_lesson,
            ipc::start_word,
            ipc::start_news,
            ipc::start_guess,
            ipc::guess_next,
            ipc::start_chain,
            ipc::chain_next,
            ipc::keep_lesson_step,
            ipc::speak_lesson_step,
            ipc::speak_intro,
            ipc::keep_onboarding_answer,
            ipc::speak_guess_starter,
            ipc::start_placement,
            ipc::start_chore,
            ipc::speak_opening,
            ipc::speak_retry_prompt,
            ipc::speak_fix,
            ipc::speak_word,
            ipc::get_session,
            ipc::send_text_turn,
            ipc::send_voice_turn,
            ipc::begin_voice_stream,
            ipc::push_voice_stream,
            ipc::cancel_voice_stream,
            ipc::finish_voice_stream_turn,
            ipc::complete_session,
            ipc::assess_session,
            ipc::levels,
            ipc::island_crossing,
            ipc::talk_quests,
            ipc::talk_pet,
            ipc::open_quest_chest,
            ipc::pet_page,
            ipc::choose_pet,
            ipc::buy_for_pet,
            ipc::wear_on_pet,
            ipc::set_streak_goal,
            ipc::fit_page_zoom,
            ipc::record_update,
            ipc::send_analytics,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Ella")
        .run(|app, event| {
            // The Dock icon on macOS, clicked while the window is hidden.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                tray::show_main(app);
            }
            // Tauri exits the process without dropping managed state, so this
            // is the last chance to stop llama-server, free Canary's Metal
            // buffers and fold the database's write-ahead log into
            // ella.sqlite3. See `DeferredEngine::shutdown` and
            // `Database::checkpoint`.
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<AppState>() {
                    state.0.shutdown();
                }
                // A model load cut short by the quit drops its half-built
                // engine on the setup thread; give it the moment that takes.
                if let Some(setup) = app.try_state::<SetupState>() {
                    setup.0.wait_while_loading(std::time::Duration::from_secs(3));
                }
            }
        });
}

/// How long after launch, and then between rounds, finished talks are sent
/// for review.
const TALK_REVIEW_EVERY: Duration = Duration::from_secs(180);

/// Sends finished talks for reviewers in the background
/// (`AppService::send_talks_for_review`), a round every few minutes, until
/// the app closes. `ELLA_TRANSCRIPTS_SEND=0` keeps every talk on the laptop.
fn send_talks_for_review(service: Weak<AppService>) {
    if !talks_sent_for_review(std::env::var("ELLA_TRANSCRIPTS_SEND").ok().as_deref()) {
        return;
    }
    let _ = thread::Builder::new().name("talk-reviews".into()).spawn(move || loop {
        thread::sleep(TALK_REVIEW_EVERY);
        let Some(service) = service.upgrade() else { return };
        if let Err(error) = service.send_talks_for_review() {
            eprintln!("[reviews] could not look for talks to send: {error}");
        }
    });
}

/// Whether finished talks go for review: unless `ELLA_TRANSCRIPTS_SEND` says
/// 0, off, false or no.
fn talks_sent_for_review(switch: Option<&str>) -> bool {
    !matches!(
        switch.map(|value| value.trim().to_lowercase()).as_deref(),
        Some("0" | "off" | "false" | "no")
    )
}

#[cfg(test)]
mod talk_review_switch_tests {
    use super::talks_sent_for_review;

    #[test]
    fn talks_go_for_review_unless_switched_off() {
        assert!(talks_sent_for_review(None));
        assert!(talks_sent_for_review(Some("1")));
        for off in ["0", "off", " OFF ", "false", "no"] {
            assert!(!talks_sent_for_review(Some(off)), "{off}");
        }
    }
}
