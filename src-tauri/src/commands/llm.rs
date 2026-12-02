use tauri::State;

use crate::error::AppResult;
use crate::llm::{self, LlmStatus, ModelInfo};
use crate::state::AppState;

/// Chat-capable models from the active LLM provider (for the model picker).
#[tauri::command]
pub async fn list_llm_models(state: State<'_, AppState>) -> AppResult<Vec<ModelInfo>> {
    let llm = state.engines().llm;
    llm.list_models().await
}

/// Is the active LLM provider answering? Drives the "Ollama isn't running"
/// banner (M5.6). Never fails: being unreachable is part of the result.
#[tauri::command]
pub async fn check_llm(state: State<'_, AppState>) -> AppResult<LlmStatus> {
    let llm = state.engines().llm;
    Ok(llm::check_status(&*llm).await)
}
