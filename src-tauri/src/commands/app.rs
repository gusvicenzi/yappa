use serde::Serialize;
use tauri::{AppHandle, State};

use crate::db::profiles::{self, Profile};
use crate::engines::EngineIds;
use crate::error::AppResult;
use crate::state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
    db_path: String,
    engines: EngineIds,
    profile: Profile,
}

#[tauri::command]
pub async fn get_app_info(app: AppHandle, state: State<'_, AppState>) -> AppResult<AppInfo> {
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: state.data_dir.display().to_string(),
        db_path: state.db_path.display().to_string(),
        engines: state.engines().ids(),
        profile: profiles::ensure_default(&state.db).await?,
    })
}
