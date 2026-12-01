use tauri::State;

use crate::db::profiles::{self, Profile};
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub async fn get_profile(state: State<'_, AppState>) -> AppResult<Profile> {
    profiles::ensure_default(&state.db).await
}

#[tauri::command]
pub async fn update_profile(
    state: State<'_, AppState>,
    native_lang: String,
    cefr_level: String,
) -> AppResult<Profile> {
    let profile = profiles::ensure_default(&state.db).await?;
    profiles::update(&state.db, &profile.id, &native_lang, &cefr_level).await
}
