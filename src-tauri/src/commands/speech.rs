//! Shared helper: start speaking a reply if auto-speak is on.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::settings::Settings;
use crate::state::AppState;
use crate::tts::TtsOptions;
use crate::tutor::speech::SpeechTurn;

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
    let app = app.clone();
    Some(state.speaker.begin_turn(
        tts,
        opts,
        Arc::new(move |e| {
            let _ = app.emit(
                "tts://error",
                TtsError {
                    message: e.to_string(),
                },
            );
        }),
    ))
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
