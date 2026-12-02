use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};

use cpal::traits::DeviceTrait;

use crate::audio::capture;
use crate::audio::devices::{self, InputDevice};
use crate::db::messages::Message;
use crate::db::sessions;
use crate::error::{AppError, AppResult};
use crate::models;
use crate::settings::Settings;
use crate::state::AppState;
use crate::stt::{self, ResolvedModel, whisper};
use crate::tutor::language::{self, LanguagePack};
use crate::tutor::orchestrator::{self, Transcriber, TurnEvent};
use crate::tutor::speech::SentenceSink;
use crate::vad::{self, ListenMode, VadEvent, silero::SileroVad};

/// Payload of the global `audio://level` event (mic meter).
#[derive(Clone, Serialize)]
struct Level {
    level: f32,
}

/// Payload of the global `vad://state` event: is the learner speaking?
/// `barge_in` is set when they started over the tutor, which was stopped.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VadState {
    speaking: bool,
    barge_in: bool,
}

/// Start recording. Fails fast if the speech model isn't downloaded yet, so
/// the learner doesn't talk into the void.
///
/// - Push-to-talk (`hands_free = false`): the tutor stops talking and
///   everything is recorded until `stop_recording`.
/// - Hands-free: the mic opens right away but keeps only a short pre-roll
///   until voice detection hears the learner. While a reply is playing, the
///   learner can barge in (stricter threshold, then the tutor stops), or the
///   mic is ignored if barge-in is off. The UI ends the turn with
///   `stop_recording` when `vad://state` reports `speaking: false`.
#[tauri::command]
pub async fn start_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    hands_free: bool,
) -> AppResult<()> {
    // The model must handle the session's language, not the active one.
    let session = sessions::get(&state.db, &session_id).await?;
    if !hands_free {
        // The learner is talking: the tutor stops (no talking over each other).
        state.speaker.stop();
    }

    let settings = crate::settings::load(&state.db).await?;
    if settings.engines.stt == whisper::ID {
        let (pack, model) = speech_model(&state, &settings, &session.target_lang).await?;
        if !model.installed {
            return Err(AppError::Invalid(format!(
                "To talk in {}, download the speech model \"{}\" in Settings → Speech recognition.",
                pack.name, model.name
            )));
        }
    }

    // Voice detection runs only once its model is downloaded.
    let vad_model =
        models::installed_path(&state.db, &state.data_dir, vad::SILERO_MODEL_ID).await?;
    if hands_free && vad_model.is_none() {
        return Err(AppError::Invalid(
            "Download the voice detection model in Settings to use hands-free mode.".into(),
        ));
    }

    let device = settings.audio.input_device.clone();
    if hands_free {
        // Before the recording opens, so a Bluetooth mic switches profile
        // once now instead of twice per turn.
        hold_mic(&state, device.as_deref());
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
        device,
        Box::new(move |level| {
            let _ = level_app.emit("audio://level", Level { level });
        }),
        vad_model.is_some().then_some(tap),
        gate.clone(),
    )?;
    if let Some(path) = vad_model {
        // Checked per recording, so plugging in headphones takes effect on
        // the next turn.
        let open_speakers = devices::output_is_built_in_speakers();
        if hands_free && open_speakers && settings.vad.barge_in {
            tracing::debug!("built-in speakers: ignoring the mic while the tutor talks");
        }
        let mut listen_mode = ListenMode::new(settings.vad.barge_in, open_speakers);
        let mode_app = app.clone();
        vad::spawn_listener(
            move || Ok(Box::new(SileroVad::load(&path)?) as Box<dyn vad::SpeechModel>),
            recording.sample_rate(),
            settings.vad.clone(),
            chunks,
            // Hands-free keeps the mic open while the tutor talks; its own
            // voice leaks back in, so either use the stricter barge-in rule
            // or ignore the mic until it's done (and its echo has died down).
            move || {
                let tutor = hands_free && mode_app.state::<AppState>().speaker.is_speaking();
                listen_mode.next(tutor, std::time::Instant::now())
            },
            move |event| {
                let speaking = event == VadEvent::SpeechStart;
                let mut barge_in = false;
                if speaking && let Some(gate) = &gate {
                    // Barge-in: the learner talks over the tutor, who stops.
                    let speaker = &app.state::<AppState>().speaker;
                    if speaker.is_speaking() {
                        speaker.stop();
                        barge_in = true;
                        tracing::debug!("barge-in: tutor interrupted");
                    }
                    gate.store(true, Ordering::Relaxed); // keep the utterance
                }
                let _ = app.emit("vad://state", VadState { speaking, barge_in });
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
    let session = sessions::get(&state.db, &session_id).await?;
    let (_, stt_model) = speech_model(&state, &settings, &session.target_lang).await?;
    let speech = super::speech::begin_reply(&app, &state, &settings, &session.target_lang);
    let result = orchestrator::voice_turn(
        &state.db,
        engines.llm.as_ref(),
        Transcriber {
            engine: engines.stt.as_ref(),
            model: stt_model.model_id,
        },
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

/// The speech model for `target_lang` (see `stt::resolve_model`).
pub(crate) async fn speech_model(
    state: &AppState,
    settings: &Settings,
    target_lang: &str,
) -> AppResult<(LanguagePack, ResolvedModel)> {
    let pack = language::require(target_lang)?;
    let installed = models::installed_ids(&state.db, &state.data_dir).await?;
    let model = stt::resolve_model(settings, &pack, &installed);
    Ok((pack, model))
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

/// Hands-free: keep a Bluetooth mic open until `release_mic` (see
/// `capture::MicHold`). Re-checks the device each time, so a changed mic
/// setting or system default is picked up on the next turn. A failure only
/// costs the glitch fix, so it's logged rather than failing the recording.
fn hold_mic(state: &AppState, device: Option<&str>) {
    let mut hold = state.mic_hold.lock().unwrap_or_else(|p| p.into_inner());
    let wanted = devices::resolve_input(device)
        .ok()
        .and_then(|d| d.id().ok())
        .map(|id| id.to_string());
    if hold.is_some() && hold.as_ref().map(|h| &h.device_id) == wanted.as_ref() {
        return; // already holding the right mic
    }
    *hold = None; // release the old one first
    match capture::hold_if_bluetooth(device) {
        Ok(held) => *hold = held,
        Err(e) => tracing::warn!(error = %e, "could not hold the Bluetooth mic open"),
    }
}

/// Hands-free was switched off (or the chat closed): let a held Bluetooth
/// mic go, so the headset returns to high-quality playback.
#[tauri::command]
pub async fn release_mic(state: State<'_, AppState>) -> AppResult<()> {
    let hold = state
        .mic_hold
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    // Dropping it joins nothing: the stream thread sees its channel close.
    drop(hold);
    Ok(())
}

/// Microphones for the Settings picker.
#[tauri::command]
pub async fn list_input_devices() -> AppResult<Vec<InputDevice>> {
    tokio::task::spawn_blocking(devices::list_inputs)
        .await
        .map_err(|e| AppError::Invalid(format!("listing microphones failed: {e}")))?
}

/// Stop the tutor's voice right away (the Stop button).
#[tauri::command]
pub async fn stop_playback(state: State<'_, AppState>) -> AppResult<()> {
    state.speaker.stop();
    Ok(())
}
