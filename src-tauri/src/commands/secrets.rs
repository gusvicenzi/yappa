//! API keys for cloud providers (M8). The key goes into the OS keychain and
//! never comes back out to the UI: it only learns whether one is stored.

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::secrets;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudKeyStatus {
    provider: &'static str,
    saved: bool,
}

/// Whether each cloud provider has a key in the keychain.
#[tauri::command]
pub async fn cloud_key_status() -> AppResult<Vec<CloudKeyStatus>> {
    // Rust note: keychain calls block, so they run on a blocking thread
    // instead of stalling the async runtime (like moving work off the JS
    // event loop into a worker).
    tokio::task::spawn_blocking(|| {
        secrets::PROVIDERS
            .iter()
            .map(|&provider| {
                Ok(CloudKeyStatus {
                    provider,
                    saved: secrets::get(provider)?.is_some(),
                })
            })
            .collect()
    })
    .await
    .map_err(join_err)?
}

/// Save a provider's key, or remove it with `key: null`.
#[tauri::command]
pub async fn set_cloud_key(provider: String, key: Option<String>) -> AppResult<()> {
    tokio::task::spawn_blocking(move || match key {
        Some(key) => secrets::set(&provider, &key),
        None => secrets::delete(&provider),
    })
    .await
    .map_err(join_err)?
}

fn join_err(e: tokio::task::JoinError) -> AppError {
    AppError::Engine {
        engine: "keychain".into(),
        message: e.to_string(),
    }
}
