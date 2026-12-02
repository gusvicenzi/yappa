use tauri::State;

use crate::db::learner_languages::{self, LearnerLanguage};
use crate::db::profiles::{self, Profile};
use crate::error::AppResult;
use crate::state::AppState;
use crate::tutor::language;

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

/// The learner's languages with their levels, in the order they were added.
#[tauri::command]
pub async fn list_learner_languages(state: State<'_, AppState>) -> AppResult<Vec<LearnerLanguage>> {
    let profile = profiles::ensure_default(&state.db).await?;
    learner_languages::list(&state.db, &profile.id).await
}

/// Start learning a supported language at `cefr_level`. It doesn't become
/// active by itself; the UI calls `set_active_language` next.
#[tauri::command]
pub async fn add_learner_language(
    state: State<'_, AppState>,
    target_lang: String,
    cefr_level: String,
) -> AppResult<LearnerLanguage> {
    language::require(&target_lang)?;
    let profile = profiles::ensure_default(&state.db).await?;
    learner_languages::add(&state.db, &profile.id, &target_lang, &cefr_level).await
}

/// One language picked in the first-run wizard.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageChoice {
    target_lang: String,
    cefr_level: String,
}

/// Save the first-run wizard's language step (M6.12): the native language and
/// the languages to practice, the first one active. Logic:
/// `profiles::set_up_languages`.
#[tauri::command]
pub async fn set_up_languages(
    state: State<'_, AppState>,
    native_lang: String,
    languages: Vec<LanguageChoice>,
) -> AppResult<Profile> {
    for choice in &languages {
        language::require(&choice.target_lang)?;
    }
    let choices: Vec<(String, String)> = languages
        .into_iter()
        .map(|c| (c.target_lang, c.cefr_level))
        .collect();
    let profile = profiles::ensure_default(&state.db).await?;
    profiles::set_up_languages(&state.db, &profile.id, &native_lang, &choices).await
}
