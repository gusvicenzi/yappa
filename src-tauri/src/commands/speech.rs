//! Speaking the tutor: live replies, voice previews, replays, and the voice
//! settings. The voice engine is picked per language by `tts::router`.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::error::AppResult;
use crate::settings::Settings;
use crate::state::AppState;
use crate::tts::{Voice, router};
use crate::tutor::language::{self, LanguagePack};
use crate::tutor::replay;
use crate::tutor::speech::{ErrorCallback, SentenceSink, SpeechTurn};

/// Payload of the global `tts://error` event.
#[derive(Clone, Serialize)]
struct TtsError {
    message: String,
}

/// A speech turn for the next reply in `target_lang`, or `None` when
/// auto-speak is off or no engine speaks that language (the learner is told
/// why through `tts://error`; the reply still shows as text).
pub fn begin_reply(
    app: &AppHandle,
    state: &AppState,
    settings: &Settings,
    target_lang: &str,
) -> Option<SpeechTurn> {
    if !settings.tts.auto_speak {
        return None;
    }
    let on_error = emit_errors(app);
    let routed = language::require(target_lang)
        .and_then(|pack| Ok((state.engines().tts.engine_for(&pack)?, pack)));
    match routed {
        Ok((tts, pack)) => {
            let opts = router::options(&settings.tts, &pack, tts.as_ref());
            Some(state.speaker.begin_turn(tts, opts, on_error))
        }
        Err(e) => {
            on_error(e);
            None
        }
    }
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

/// Say `lang`'s sample sentence in `voice` (`None` = engine default), so the
/// learner can hear a voice before picking it. Stops anything playing.
#[tauri::command]
pub async fn preview_voice(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    lang: String,
    voice: Option<String>,
) -> AppResult<()> {
    let pack = language::require(&lang)?;
    let settings = crate::settings::load(&state.db).await?;
    let tts = state.engines().tts.engine_for(&pack)?;
    // Same options as real replies, so the preview sounds like them.
    let opts = crate::tts::TtsOptions {
        voice,
        ..router::options(&settings.tts, &pack, tts.as_ref())
    };
    let turn = state.speaker.begin_turn(tts, opts, emit_errors(&app));
    turn.say(pack.voice_sample);
    // Dropping `turn` here only closes the queue; the sample still plays.
    Ok(())
}

/// Say a tutor message again, at normal speed or (`slow`) at
/// `replay::SLOW_SPEED`, in its session's voice. Stops anything playing.
/// Logic: `tutor::replay`.
#[tauri::command]
pub async fn replay_message(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    message_id: String,
    slow: bool,
) -> AppResult<()> {
    let (pack, sentences) = replay::sentences(&state.db, &message_id).await?;
    let settings = crate::settings::load(&state.db).await?;
    let tts = state.engines().tts.engine_for(&pack)?;
    let base = router::options(&settings.tts, &pack, tts.as_ref());
    let plan = replay::plan(&tts.capabilities(), base, slow);
    let turn = state
        .speaker
        .begin_turn_at_tempo(tts, plan.opts, plan.tempo, emit_errors(&app));
    for sentence in &sentences {
        turn.say(sentence);
    }
    Ok(())
}

/// A voice engine the learner can pick for a language.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsEngineOption {
    id: &'static str,
    name: &'static str,
    /// How it differs for this language, e.g. "European Portuguese accent".
    accent_note: Option<&'static str>,
}

/// What the voice settings UI needs for one language.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsInfo {
    /// The engine this language uses (it may be unavailable, see `error`).
    engine: String,
    /// Engines that can speak this language here.
    engines: Vec<TtsEngineOption>,
    /// Show the speed slider only when true.
    speed: bool,
    voices: Vec<Voice>,
    /// Why there's no voice (no engine for the language, Phonon not pulled).
    error: Option<String>,
}

#[tauri::command]
pub async fn get_tts_info(state: tauri::State<'_, AppState>, lang: String) -> AppResult<TtsInfo> {
    let pack = language::require(&lang)?;
    let router = state.engines().tts;
    Ok(tts_info(&router, &pack).await)
}

async fn tts_info(router: &router::TtsRouter, pack: &LanguagePack) -> TtsInfo {
    let engines = router
        .engines_for(pack)
        .iter()
        .map(|e| TtsEngineOption {
            id: e.id(),
            name: e.name(),
            accent_note: e.accent_note(pack.code),
        })
        .collect();
    let mut info = TtsInfo {
        engine: router.engine_id(pack),
        engines,
        speed: false,
        voices: vec![],
        error: None,
    };
    match router.engine_for(pack) {
        Ok(tts) => {
            info.speed = tts.capabilities().speed;
            match tts.voices(pack.code).await {
                Ok(v) => info.voices = v,
                Err(e) => info.error = Some(e.to_string()),
            }
        }
        Err(e) => info.error = Some(e.to_string()),
    }
    info
}
