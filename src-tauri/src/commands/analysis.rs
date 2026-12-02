//! Correction analysis results and progress for the UI.

use tauri::State;

use crate::db::analysis::{self, CorrectionRow};
use crate::db::progress::{self, ProgressSummary};
use crate::db::{profiles, sessions};
use crate::error::AppResult;
use crate::state::AppState;

/// Every correction in a session, by message in conversation order. The UI
/// refetches this when `analysis://ready` arrives for the session.
#[tauri::command]
pub async fn get_session_corrections(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<Vec<CorrectionRow>> {
    sessions::get(&state.db, &session_id).await?; // 404 for unknown ids
    analysis::corrections_for_session(&state.db, &session_id).await
}

/// Everything the Progress page shows, for one of the learner's languages.
#[tauri::command]
pub async fn get_progress_summary(
    state: State<'_, AppState>,
    target_lang: String,
) -> AppResult<ProgressSummary> {
    let profile = profiles::ensure_default(&state.db).await?;
    progress::summary(&state.db, &profile.id, &target_lang).await
}
