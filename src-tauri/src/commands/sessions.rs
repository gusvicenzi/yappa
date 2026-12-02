use tauri::State;

use crate::db::messages::{self, Message, MessageWord};
use crate::db::profiles;
use crate::db::sessions::{self, NewSession, Session, SessionListItem};
use crate::error::{AppError, AppResult};
use crate::settings;
use crate::state::AppState;

/// Start a new practice session in `target_lang` (one of the learner's
/// languages) with the current LLM settings.
#[tauri::command]
pub async fn start_session(state: State<'_, AppState>, target_lang: String) -> AppResult<Session> {
    let profile = profiles::ensure_default(&state.db).await?;
    let settings = settings::load(&state.db).await?;
    let model = settings
        .llm
        .model
        .ok_or_else(|| AppError::Invalid("Pick a model in Settings first.".into()))?;
    sessions::start(
        &state.db,
        NewSession {
            profile_id: &profile.id,
            target_lang: &target_lang,
            llm_provider: &settings.engines.llm,
            llm_model: &model,
        },
    )
    .await
}

#[tauri::command]
pub async fn end_session(state: State<'_, AppState>, session_id: String) -> AppResult<Session> {
    let session = sessions::end(&state.db, &session_id).await?;
    // The worker writes the summary in the background (after any pending
    // analysis) and emits `session://summary`; ending never waits on the LLM.
    state.analysis.nudge();
    Ok(session)
}

/// Archive (or unarchive) a conversation. Archiving ends it, so its
/// summary is written in the background like any ended session.
#[tauri::command]
pub async fn archive_session(
    state: State<'_, AppState>,
    session_id: String,
    archived: bool,
) -> AppResult<Session> {
    let session = sessions::set_archived(&state.db, &session_id, archived).await?;
    if archived {
        state.analysis.nudge();
    }
    Ok(session)
}

/// Delete a conversation and everything in it. The UI asks first.
#[tauri::command]
pub async fn delete_session(state: State<'_, AppState>, session_id: String) -> AppResult<()> {
    sessions::delete(&state.db, &session_id).await
}

#[tauri::command]
pub async fn list_sessions(state: State<'_, AppState>) -> AppResult<Vec<SessionListItem>> {
    let profile = profiles::ensure_default(&state.db).await?;
    sessions::list(&state.db, &profile.id).await
}

#[tauri::command]
pub async fn get_session_messages(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<Vec<Message>> {
    sessions::get(&state.db, &session_id).await?; // 404 for unknown ids
    messages::list(&state.db, &session_id).await
}

/// STT words for every spoken message in a session (for confidence display).
#[tauri::command]
pub async fn get_session_words(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<Vec<MessageWord>> {
    messages::words_for_session(&state.db, &session_id).await
}
