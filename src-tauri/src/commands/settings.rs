use tauri::State;

use crate::engines::Engines;
use crate::error::AppResult;
use crate::settings::{self, Settings};
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    settings::load(&state.db).await
}

/// Validate (by building the engines first), persist, then swap the engines.
/// If any engine id is unknown nothing is saved.
#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> AppResult<Settings> {
    let engines = Engines::build(&settings, &state.data_dir)?;
    settings::save(&state.db, &settings).await?;
    state.set_engines(engines);
    Ok(settings)
}
