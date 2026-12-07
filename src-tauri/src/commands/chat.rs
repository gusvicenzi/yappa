use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::db::messages::Message;
use crate::db::sessions;
use crate::error::AppResult;
use crate::settings;
use crate::state::AppState;
use crate::tutor::orchestrator::{self, TurnEvent};
use crate::tutor::speech::SentenceSink;

/// Send a typed message. Events stream over `on_event` while the reply is
/// generated; the promise resolves with the saved tutor message.
#[tauri::command]
pub async fn send_text_message(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    text: String,
    on_event: Channel<TurnEvent>,
) -> AppResult<Message> {
    // The reply gets the local model first (see `AnalysisWorker::begin_turn`).
    state.analysis.begin_turn();
    let llm = state.engines().llm;
    let settings = settings::load(&state.db).await?;
    // The reply is spoken in the session's language, with that language's voice.
    let session = sessions::get(&state.db, &session_id).await?;
    let speech = super::speech::begin_reply(&app, &state, &settings, &session.target_lang);
    let result = orchestrator::text_turn(
        &state.db,
        llm.as_ref(),
        &session_id,
        &text,
        speech.as_ref().map(|s| s as &dyn SentenceSink),
        |event| {
            // The window may have been closed mid-turn; the turn still completes
            // and is saved, so a failed send is only worth a log line.
            if let Err(e) = on_event.send(event) {
                tracing::warn!(error = %e, "could not deliver turn event");
            }
        },
    )
    .await;
    // The learner's message (saved as pending) is analyzed now that the
    // reply is done, even if the reply itself failed.
    state.analysis.nudge();
    result
}
