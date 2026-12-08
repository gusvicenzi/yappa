use tauri::State;

use crate::error::AppResult;
use crate::llm::ollama;
use crate::settings::{self, Settings};
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    settings::load(&state.db).await
}

/// Validate (by building the engines first), persist, then swap the engines.
/// If any engine id is unknown or the Ollama address is invalid, nothing is saved.
#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    mut settings: Settings,
) -> AppResult<Settings> {
    settings.llm.ollama_url = ollama::normalize_url(&settings.llm.ollama_url)?;
    let engines = state.engines().rebuild(&settings, &state.data_dir)?;
    settings::save(&state.db, &settings).await?;
    state.set_engines(engines);
    Ok(settings)
}
