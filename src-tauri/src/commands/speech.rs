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
