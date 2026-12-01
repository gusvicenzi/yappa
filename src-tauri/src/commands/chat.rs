use tauri::State;
use tauri::ipc::Channel;

use crate::db::messages::Message;
use crate::error::AppResult;
use crate::state::AppState;
use crate::tutor::orchestrator::{self, TurnEvent};

/// Send a typed message. Events stream over `on_event` while the reply is
/// generated; the promise resolves with the saved tutor message.
#[tauri::command]
pub async fn send_text_message(
    state: State<'_, AppState>,
    session_id: String,
    text: String,
    on_event: Channel<TurnEvent>,
) -> AppResult<Message> {
    let llm = state.engines().llm;
    orchestrator::text_turn(&state.db, llm.as_ref(), &session_id, &text, |event| {
        // The window may have been closed mid-turn; the turn still completes
        // and is saved, so a failed send is only worth a log line.
        if let Err(e) = on_event.send(event) {
            tracing::warn!(error = %e, "could not deliver turn event");
        }
    })
    .await
}
