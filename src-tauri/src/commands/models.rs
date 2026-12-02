use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::error::{AppError, AppResult};
use crate::models::{self, ModelStatus, ModelsOverview};
use crate::state::AppState;

/// Payload of the global `models://progress` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress<'a> {
    id: &'a str,
    downloaded: u64,
    total: u64,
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
