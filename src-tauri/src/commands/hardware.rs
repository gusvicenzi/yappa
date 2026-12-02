use tauri::State;

use crate::error::{AppError, AppResult};
use crate::hardware::{self, HardwareCheck};
use crate::state::AppState;

/// Hardware, recommended preset, and the best installed tutor model per
/// preset (first-run wizard, M5.4). Ollama being down is reported in the
/// result, not as an error, so the wizard can still show the hardware.
#[tauri::command]
pub async fn run_hardware_check(state: State<'_, AppState>) -> AppResult<HardwareCheck> {
    let hw = tauri::async_runtime::spawn_blocking(hardware::detect)
        .await
        .map_err(|e| AppError::Engine {
            engine: "sysinfo".into(),
            message: e.to_string(),
        })??;
    let models = state.engines().llm.list_models().await;
    Ok(hardware::check(hw, models))
}
