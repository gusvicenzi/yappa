use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::audio::capture;
use crate::db::messages::Message;
use crate::error::{AppError, AppResult};
use crate::models;
use crate::state::AppState;
use crate::stt::whisper;
use crate::tutor::orchestrator::{self, TurnEvent};
use crate::tutor::speech::SentenceSink;
use crate::vad::{self, VadEvent, silero::SileroVad};

/// Payload of the global `audio://level` event (mic meter).
#[derive(Clone, Serialize)]
struct Level {
    level: f32,
}

/// Payload of the global `vad://state` event: is the learner speaking?
#[derive(Clone, Serialize)]
struct VadState {
    speaking: bool,
}

/// Start recording. Fails fast if the speech model isn't downloaded yet, so
/// the learner doesn't talk into the void.
///
/// - Push-to-talk (`hands_free = false`): the tutor stops talking and
///   everything is recorded until `stop_recording`.
/// - Hands-free: the mic opens right away but keeps only a short pre-roll
///   until voice detection hears the learner (and it ignores the tutor's own
///   voice while a reply is playing). The UI ends the turn with
///   `stop_recording` when `vad://state` reports `speaking: false`.
#[tauri::command]
pub async fn start_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    hands_free: bool,
) -> AppResult<()> {
    if !hands_free {
        // The learner is talking: the tutor stops (no talking over each other).
        state.speaker.stop();
    }

    let settings = crate::settings::load(&state.db).await?;
    if settings.engines.stt == whisper::ID
        && models::installed_path(&state.db, &state.data_dir, &settings.stt.whisper_model)
            .await?
            .is_none()
    {
        return Err(AppError::Invalid(
            "Download a speech model in Settings to use the microphone.".into(),
        ));
    }

    // Voice detection runs only once its model is downloaded.
    let vad_model =
        models::installed_path(&state.db, &state.data_dir, vad::SILERO_MODEL_ID).await?;
    if hands_free && vad_model.is_none() {
        return Err(AppError::Invalid(
            "Download the voice detection model in Settings to use hands-free mode.".into(),
        ));
    }

    let mut slot = state.recording.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_some() {
        return Err(AppError::Invalid("already recording".into()));
    }
    let (tap, chunks) = std::sync::mpsc::channel();
    // Rust note: `Arc<AtomicBool>` is a thread-safe shared flag; the VAD
    // thread flips it and the audio callback reads it.
    let gate = hands_free.then(|| Arc::new(AtomicBool::new(false)));
    let level_app = app.clone();
    let recording = capture::start(
        Box::new(move |level| {
            let _ = level_app.emit("audio://level", Level { level });
        }),
        vad_model.is_some().then_some(tap),
        gate.clone(),
    )?;
    if let Some(path) = vad_model {
        let speaker_app = app.clone();
        vad::spawn_listener(
            move || Ok(Box::new(SileroVad::load(&path)?) as Box<dyn vad::SpeechModel>),
            recording.sample_rate(),
            settings.vad.clone(),
            chunks,
            // Hands-free must not hear the tutor's reply as the learner.
            move || hands_free && speaker_app.state::<AppState>().speaker.is_speaking(),
            move |event| {
                let speaking = event == VadEvent::SpeechStart;
                if speaking && let Some(gate) = &gate {
                    gate.store(true, Ordering::Relaxed); // keep the utterance
                }
                let _ = app.emit("vad://state", VadState { speaking });
            },
        )?;
    }
    *slot = Some(recording);
    Ok(())
}

/// Stop recording and run the voice turn. Resolves with the tutor reply, or
/// `null` if no speech was recognized.
#[tauri::command]
pub async fn stop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    on_event: Channel<TurnEvent>,
) -> AppResult<Option<Message>> {
    let recording = state
        .recording
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .ok_or_else(|| AppError::Invalid("not recording".into()))?;
    // Joining the audio thread blocks briefly; keep it off the async runtime.
    let audio = tokio::task::spawn_blocking(move || recording.stop())
        .await
        .map_err(|e| AppError::Invalid(format!("recording task failed: {e}")))??;

    let engines = state.engines();
    let settings = crate::settings::load(&state.db).await?;
    let speech = super::speech::begin_reply(&app, &state, &settings);
    let result = orchestrator::voice_turn(
        &state.db,
        engines.llm.as_ref(),
        engines.stt.as_ref(),
        &session_id,
        audio,
        speech.as_ref().map(|s| s as &dyn SentenceSink),
        |event| {
            if let Err(e) = on_event.send(event) {
                tracing::warn!(error = %e, "could not deliver turn event");
            }
        },
    )
    .await;
    // Analyze the transcript now that the reply is done (see chat.rs).
    state.analysis.nudge();
    result
}

/// Stop recording and throw the audio away (e.g. the button was released
/// outside, or the window lost focus).
#[tauri::command]
pub async fn cancel_recording(state: State<'_, AppState>) -> AppResult<()> {
    let recording = state
        .recording
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    if let Some(recording) = recording {
        tokio::task::spawn_blocking(move || recording.stop())
            .await
            .ok();
    }
    Ok(())
}

/// Stop the tutor's voice right away (the Stop button).
#[tauri::command]
pub async fn stop_playback(state: State<'_, AppState>) -> AppResult<()> {
    state.speaker.stop();
    Ok(())
}
