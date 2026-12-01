use tauri::State;

use crate::error::AppResult;
use crate::llm::ModelInfo;
use crate::state::AppState;

/// Chat-capable models from the active LLM provider (for the model picker).
#[tauri::command]
pub async fn list_llm_models(state: State<'_, AppState>) -> AppResult<Vec<ModelInfo>> {
    let llm = state.engines().llm;
    llm.list_models().await
}
