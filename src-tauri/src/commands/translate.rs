//! Translating tutor messages into the learner's native language (M12).
//!
//! Both commands resolve with `None` when a turn started meanwhile: the
//! tutor's reply gets the local model, and the translation is dropped.

use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;
use crate::tutor::translate;

#[tauri::command]
pub async fn translate_message(
    state: State<'_, AppState>,
    message_id: String,
) -> AppResult<Option<String>> {
    let llm = state.engines().llm;
    let request = translate::translate_message(&state.db, llm.as_ref(), &message_id);
    // Rust note: `transpose` turns `Option<Result<T>>` into `Result<Option<T>>`.
    state.analysis.run_first(request).await.transpose()
}

/// The meaning of the word at `start..end` (JS string offsets) in a message.
#[tauri::command]
pub async fn translate_word(
    state: State<'_, AppState>,
    message_id: String,
    start: usize,
    end: usize,
) -> AppResult<Option<String>> {
    let llm = state.engines().llm;
    let request = translate::translate_word(&state.db, llm.as_ref(), &message_id, start, end);
    state.analysis.run_first(request).await.transpose()
}
