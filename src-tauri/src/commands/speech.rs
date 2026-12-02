//! Shared helper: start speaking a reply if auto-speak is on.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::db::profiles;
use crate::error::{AppError, AppResult};
use crate::settings::Settings;
use crate::state::AppState;
use crate::tts::TtsOptions;
use crate::tutor::speech::{ErrorCallback, SentenceSink, SpeechTurn};
use crate::tutor::{language, replay};

/// Payload of the global `tts://error` event.
#[derive(Clone, Serialize)]
struct TtsError {
    message: String,
}

/// A speech turn for the next reply, or `None` when auto-speak is off.
pub fn begin_reply(app: &AppHandle, state: &AppState, settings: &Settings) -> Option<SpeechTurn> {
    if !settings.tts.auto_speak {
        return None;
    }
    let tts = state.engines().tts;
    let opts = TtsOptions {
        voice: settings.tts.voice.clone(),
        speed: if tts.capabilities().speed {
            settings.tts.speed
        } else {
            1.0
        },
    };
    Some(state.speaker.begin_turn(tts, opts, emit_errors(app)))
}

/// Report speech failures to the UI as the global `tts://error` event.
fn emit_errors(app: &AppHandle) -> ErrorCallback {
    let app = app.clone();
    Arc::new(move |e| {
        let _ = app.emit(
            "tts://error",
            TtsError {
                message: e.to_string(),
            },
        );
    })
}

/// Say a short sample sentence in `voice` (`None` = engine default), so the
/// learner can hear a voice before picking it. Stops anything playing.
#[tauri::command]
pub async fn preview_voice(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    voice: Option<String>,
) -> AppResult<()> {
    let profile = profiles::ensure_default(&state.db).await?;
    let pack = language::pack(&profile.target_lang).ok_or_else(|| {
        AppError::Invalid(format!("unsupported language: {}", profile.target_lang))
    })?;
    let settings = crate::settings::load(&state.db).await?;
    let tts = state.engines().tts;
    // Same speed rule as real replies, so the preview sounds like them.
    let speed = if tts.capabilities().speed {
        settings.tts.speed
    } else {
        1.0
    };
    let opts = TtsOptions { voice, speed };
    let turn = state.speaker.begin_turn(tts, opts, emit_errors(&app));
    turn.say(pack.voice_sample);
    // Dropping `turn` here only closes the queue; the sample still plays.
    Ok(())
}

/// Say a tutor message again, at normal speed or (`slow`) at
/// `replay::SLOW_SPEED`. Stops anything playing. Logic: `tutor::replay`.
#[tauri::command]
pub async fn replay_message(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    message_id: String,
    slow: bool,
) -> AppResult<()> {
    let sentences = replay::sentences(&state.db, &message_id).await?;
    let settings = crate::settings::load(&state.db).await?;
    let tts = state.engines().tts;
    let plan = replay::plan(
        &tts.capabilities(),
        settings.tts.voice.clone(),
        settings.tts.speed,
        slow,
    );
    let turn = state
        .speaker
        .begin_turn_at_tempo(tts, plan.opts, plan.tempo, emit_errors(&app));
    for sentence in &sentences {
        turn.say(sentence);
    }
    Ok(())
}

/// What the voice settings UI needs to know about the active TTS engine.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsInfo {
    engine: &'static str,
    /// Show the speed slider only when true.
    speed: bool,
    voices: Vec<crate::tts::Voice>,
    /// Why voices couldn't be listed (e.g. Phonon not pulled yet).
    error: Option<String>,
}

#[tauri::command]
pub async fn get_tts_info(state: tauri::State<'_, AppState>) -> crate::error::AppResult<TtsInfo> {
    let tts = state.engines().tts;
    let (voices, error) = match tts.voices().await {
        Ok(v) => (v, None),
        Err(e) => (vec![], Some(e.to_string())),
    };
    Ok(TtsInfo {
        engine: tts.id(),
        speed: tts.capabilities().speed,
        voices,
        error,
    })
}
