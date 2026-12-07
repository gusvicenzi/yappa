use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};

use cpal::traits::DeviceTrait;

use crate::audio::capture;
use crate::audio::devices::{self, InputDevice};
use crate::audio::voice_io::{self, VoiceIo};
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
/// - Hands-free on built-in speakers (M7): mic and tutor go through the
///   echo-cancelling unit (`audio::voice_io`), so barge-in works without
///   headphones. If it can't start, the mic is ignored while the tutor
///   talks, as before.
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
    // Checked per recording, so plugging in headphones takes effect on the
    // next turn.
    let open_speakers = devices::output_is_built_in_speakers();
    let echo_cancelled = if hands_free {
        // Before the recording opens, so a Bluetooth mic switches profile
        // once now instead of twice per turn.
        hold_mic(&state, device.as_deref());
        echo_cancel(
            &state,
            voice_io::wanted(
                settings.vad.barge_in,
                open_speakers,
                devices::is_default_input(device.as_deref()),
            ),
        )
    } else {
        // Push-to-talk plays through rodio at full quality.
        echo_cancel(&state, false)
    };

    let mut slot = state.recording.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_some() {
        return Err(AppError::Invalid("already recording".into()));
    }
    let (tap, chunks) = std::sync::mpsc::channel();
    // Rust note: `Arc<AtomicBool>` is a thread-safe shared flag; the VAD
    // thread flips it and the audio callback reads it.
    let gate = hands_free.then(|| Arc::new(AtomicBool::new(false)));
    let level_app = app.clone();
    let on_level: capture::LevelCallback = Box::new(move |level| {
        let _ = level_app.emit("audio://level", Level { level });
    });
    let tap = vad_model.is_some().then_some(tap);
    let echo_cancelled_mic = echo_cancelled
        .then(|| {
            state
                .voice_io
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_ref()
                .map(|io| (io.mic().clone(), io.settling()))
        })
        .flatten();
    let (recording, settling) = match echo_cancelled_mic {
        Some((mic, settling)) => (
            capture::start_on(&mic, voice_io::RATE, on_level, tap, gate.clone())?,
            Some(settling),
        ),
        None => (capture::start(device, on_level, tap, gate.clone())?, None),
    };
    if let Some(path) = vad_model {
        let loud_echo = open_speakers && !echo_cancelled;
        if hands_free && loud_echo && settings.vad.barge_in {
            tracing::debug!("built-in speakers: ignoring the mic while the tutor talks");
        }
        let mut listen_mode = ListenMode::new(settings.vad.barge_in, loud_echo);
        let mode_app = app.clone();
        vad::spawn_listener(
            move || Ok(Box::new(SileroVad::load(&path)?) as Box<dyn vad::SpeechModel>),
            recording.sample_rate(),
            settings.vad.clone(),
            chunks,
            // Hands-free keeps the mic open while the tutor talks; its own
            // voice leaks back in, so either use the stricter barge-in rule
            // or ignore the mic until it's done (and its echo has died down).
            // With echo cancellation, its first moments are muted too, while
            // it adapts (`voice_io::WARMUP`).
            move || {
                let tutor = hands_free && mode_app.state::<AppState>().speaker.is_speaking();
                let settled = settling.as_ref().is_none_or(|s| s.is_settled());
                listen_mode.next_settling(tutor, settled, std::time::Instant::now())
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
    // The reply gets the local model first (see `AnalysisWorker::begin_turn`).
    state.analysis.begin_turn();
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

/// Turn the echo-cancelling unit on or off (`want`), switching the tutor's
/// voice to it or back to rodio. Returns whether it's on. A unit that
/// fails to start is logged and skipped: hands-free then mutes the mic
/// while the tutor talks, as it did before M7.
fn echo_cancel(state: &AppState, want: bool) -> bool {
    let mut current = state.voice_io.lock().unwrap_or_else(|p| p.into_inner());
    if want == current.is_some() {
        return want;
    }
    if !want {
        stop_echo_cancel(state, current.take());
        return false;
    }
    match VoiceIo::start() {
        Ok(io) => {
            state.speaker.set_output(Some(io.output()));
            *current = Some(io);
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, "echo cancellation unavailable, muting the mic over the tutor");
            false
        }
    }
}

/// Send the tutor's voice back to rodio, then stop `io` (if any). In that
/// order, so no clip is left on a unit that's going away.
fn stop_echo_cancel(state: &AppState, io: Option<VoiceIo>) {
    if let Some(io) = io {
        state.speaker.set_output(None);
        drop(io); // joins the engine thread; the unit stops within a block
        tracing::debug!("voice processing (echo cancellation) stopped");
    }
}

/// Hands-free was switched off (or the chat closed): let a held Bluetooth
/// mic go, so the headset returns to high-quality playback, and stop echo
/// cancellation, so the tutor plays through rodio again and other apps'
/// audio is no longer ducked.
#[tauri::command]
pub async fn release_mic(state: State<'_, AppState>) -> AppResult<()> {
    let hold = state
        .mic_hold
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    // Dropping it joins nothing: the stream thread sees its channel close.
    drop(hold);
    let io = state
        .voice_io
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    stop_echo_cancel(&state, io);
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
