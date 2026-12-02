use tauri::State;

use crate::db::learner_languages::{self, LearnerLanguage};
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

/// Make `target_lang` the active language (the sidebar section in use).
#[tauri::command]
pub async fn set_active_language(
    state: State<'_, AppState>,
    target_lang: String,
) -> AppResult<Profile> {
    let profile = profiles::ensure_default(&state.db).await?;
    profiles::set_active_language(&state.db, &profile.id, &target_lang).await
}

/// Change the CEFR level of one of the learner's languages.
#[tauri::command]
pub async fn update_learner_language(
    state: State<'_, AppState>,
    target_lang: String,
    cefr_level: String,
) -> AppResult<LearnerLanguage> {
    let profile = profiles::ensure_default(&state.db).await?;
    learner_languages::update_level(&state.db, &profile.id, &target_lang, &cefr_level).await
}
