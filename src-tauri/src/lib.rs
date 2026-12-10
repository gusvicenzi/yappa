mod audio;
mod commands;
mod db;
mod engines;
mod error;
mod hardware;
mod llm;
mod locale;
mod menu;
mod models;
mod secrets;
mod settings;
mod state;
mod stt;
mod tts;
mod tutor;
mod vad;

use std::sync::Arc;

use tauri::{Emitter, Manager};

use crate::audio::playback::{Playback, PlaybackState};
use crate::tutor::speech::Speaker;

use crate::engines::Engines;
use crate::error::AppResult;
use crate::state::AppState;

fn init_logging() {
    use tracing_subscriber::EnvFilter;
    // Override with e.g. `RUST_LOG=yappa_lib=trace yarn tauri dev`.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,yappa_lib=debug,whisper_rs=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
    // Route whisper.cpp/ggml's own console output into `tracing` (above).
    whisper_rs::install_logging_hooks();
}

/// Open the DB, load settings, seed the default profile and build engines.
async fn init_state(app: &tauri::AppHandle) -> AppResult<AppState> {
    let data_dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&data_dir)?;
    let db_path = data_dir.join(db::DB_FILE_NAME);
    tracing::info!(db = %db_path.display(), "starting Yappa");

    let db = db::connect(&db_path).await?;
    db::profiles::ensure_default(&db).await?;
    let settings = settings::load(&db).await?;
    let engines = Engines::build(&settings, &data_dir).or_else(|e| {
        // A stored engine id we no longer know shouldn't stop the app.
        tracing::warn!(error = %e, "falling back to default engines");
        Engines::build(&settings::Settings::default(), &data_dir)
    })?;
    tracing::info!(engines = ?engines.ids(), "engines ready");

    // Tell the UI when the tutor starts/stops talking (`tts://state`).
    let handle = app.clone();
    let playback = Playback::new(Arc::new(move |state| {
        let playing = state == PlaybackState::Playing;
        let _ = handle.emit("tts://state", serde_json::json!({ "playing": playing }));
    }));

    Ok(AppState::new(
        data_dir,
        db_path,
        db,
        engines,
        Speaker::new(playback),
    ))
}

/// Run correction analysis and session summaries in the background, and
/// announce results with the global `analysis://ready` and
/// `session://summary` events.
fn start_analysis_worker(app: &tauri::AppHandle, state: &AppState) {
    let engines_app = app.clone();
    let emit_app = app.clone();
    let summary_app = app.clone();
    let worker = state.analysis.run(
        state.db.clone(),
        // Read engines at use time: Settings may swap the provider.
        move || engines_app.state::<AppState>().engines().llm,
        move |ready| {
            if let Err(e) = emit_app.emit("analysis://ready", ready) {
                tracing::warn!(error = %e, "could not emit analysis://ready");
            }
        },
        move |summary| {
            if let Err(e) = summary_app.emit("session://summary", summary) {
                tracing::warn!(error = %e, "could not emit session://summary");
            }
        },
    );
    tauri::async_runtime::spawn(worker);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();

    tauri::Builder::default()
        .setup(|app| {
            // `setup` is synchronous, so we block once at startup to open the
            // DB and run migrations before any command can use it.
            let state = tauri::async_runtime::block_on(init_state(app.handle()))?;
            let ui = tauri::async_runtime::block_on(settings::load(&state.db))
                .map(|s| s.ui.language)
                .unwrap_or_default();
            // Managed before the worker starts: its first batch reads
            // `AppState` right away, and `state()` panics if it isn't there.
            app.manage(state);
            start_analysis_worker(app.handle(), &app.state::<AppState>());
            menu::install(app.handle(), locale::resolve(ui))?;
            Ok(())
        })
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::get_system_language,
            commands::secrets::cloud_key_status,
            commands::secrets::set_cloud_key,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::llm::list_llm_models,
            commands::llm::check_llm,
            commands::languages::list_languages,
            commands::models::list_speech_models_by_lang,
            commands::profile::get_profile,
            commands::profile::update_profile,
            commands::profile::set_active_language,
            commands::profile::update_learner_language,
            commands::profile::list_learner_languages,
            commands::profile::add_learner_language,
            commands::profile::set_up_languages,
            commands::sessions::start_session,
            commands::sessions::end_session,
            commands::sessions::archive_session,
            commands::sessions::delete_session,
            commands::sessions::list_sessions,
            commands::sessions::get_session_messages,
            commands::sessions::get_session_words,
            commands::analysis::get_session_corrections,
            commands::analysis::get_progress_summary,
            commands::voice::start_recording,
            commands::voice::stop_recording,
            commands::voice::cancel_recording,
            commands::voice::stop_playback,
            commands::voice::release_mic,
            commands::voice::list_input_devices,
            commands::speech::get_tts_info,
            commands::speech::preview_voice,
            commands::speech::replay_message,
            commands::chat::send_text_message,
            commands::translate::translate_message,
            commands::translate::translate_word,
            commands::models::list_models,
            commands::models::get_models_overview,
            commands::models::download_model,
            commands::models::delete_model,
            commands::hardware::run_hardware_check,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Free the speech model before the process exits: left loaded, the
            // Metal backend aborts in its exit-time cleanup ("Yappa quit
            // unexpectedly" on every quit).
            if let tauri::RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.engines().stt.unload();
            }
        });
}
