use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::llm::ollama;
use crate::settings::{self, Settings};
use crate::state::AppState;
use crate::{locale, menu};

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    settings::load(&state.db).await
}

/// Validate (by building the engines first), persist, then swap the engines.
/// If any engine id is unknown or the Ollama address is invalid, nothing is saved.
#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> AppResult<Settings> {
    settings.llm.ollama_url = ollama::normalize_url(&settings.llm.ollama_url)?;
    let engines = state.engines().rebuild(&settings, &state.data_dir)?;
    let old_ui = settings::load(&state.db).await?.ui.language;
    settings::save(&state.db, &settings).await?;
    state.set_engines(engines);
    // Relabel the menu when the interface language changes. A failure only
    // leaves the old labels, so it's logged, not returned.
    if settings.ui.language != old_ui
        && let Err(e) = menu::install(&app, locale::resolve(settings.ui.language))
    {
        tracing::warn!(error = %e, "could not relabel the menu");
    }
    Ok(settings)
}
