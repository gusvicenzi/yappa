use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::db::{learner_languages, profiles};
use crate::error::{AppError, AppResult};
use crate::models::{self, ModelStatus, ModelsOverview};
use crate::state::AppState;
use crate::stt::{self, ResolvedModel};
use crate::tutor::language;

/// Payload of the global `models://progress` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress<'a> {
    id: &'a str,
    downloaded: u64,
    total: u64,
}

/// The speech model each of the learner's languages uses (Settings →
/// Speech recognition, Models page).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageSpeechModel {
    target_lang: String,
    #[serde(flatten)]
    model: ResolvedModel,
}

#[tauri::command]
pub async fn list_speech_models_by_lang(
    state: State<'_, AppState>,
) -> AppResult<Vec<LanguageSpeechModel>> {
    let settings = crate::settings::load(&state.db).await?;
    let profile = profiles::ensure_default(&state.db).await?;
    let installed = models::installed_ids(&state.db, &state.data_dir).await?;
    let mut out = Vec::new();
    for l in learner_languages::list(&state.db, &profile.id).await? {
        // A language whose pack was removed can't be practiced; skip it.
        let Some(pack) = language::pack(&l.target_lang) else {
            continue;
        };
        out.push(LanguageSpeechModel {
            model: stt::resolve_model(&settings, &pack, &installed),
            target_lang: l.target_lang,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> AppResult<Vec<ModelStatus>> {
    models::list(&state.db, &state.data_dir).await
}

/// Catalog with install dates, plus disk usage (model manager page).
#[tauri::command]
pub async fn get_models_overview(state: State<'_, AppState>) -> AppResult<ModelsOverview> {
    models::overview(&state.db, &state.data_dir).await
}

/// Download a model after the user accepted its license in the UI.
/// Progress is broadcast as `models://progress` events.
#[tauri::command]
pub async fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    accept_license: bool,
) -> AppResult<()> {
    let _guard = state
        .downloads
        .begin(&id)
        .ok_or_else(|| AppError::Invalid(format!("{id} is already downloading")))?;
    models::install(
        &state.db,
        &state.data_dir,
        &state.http,
        &id,
        accept_license,
        |p| {
            let _ = app.emit(
                "models://progress",
                DownloadProgress {
                    id: &id,
                    downloaded: p.downloaded,
                    total: p.total,
                },
            );
        },
    )
    .await?;
    Ok(())
}

#[tauri::command]
pub async fn delete_model(state: State<'_, AppState>, id: String) -> AppResult<()> {
    if state.downloads.is_active(&id) {
        return Err(AppError::Invalid(format!("{id} is downloading")));
    }
    models::delete(&state.db, &state.data_dir, &id).await
}
