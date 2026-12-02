//! Model catalog and on-demand downloads (license gate, sha256 check).
//!
//! Models live in `<data_dir>/models/<kind>/<file>` and each installed one
//! has a row in `installed_models` that records when its license was
//! accepted.

pub mod download;
pub mod registry;

use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::now;
use crate::error::{AppError, AppResult};
pub use download::Progress;
use registry::CatalogEntry;

/// A catalog entry plus its install state, for the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    #[serde(flatten)]
    pub entry: CatalogEntry,
    pub installed: bool,
}

pub fn model_path(data_dir: &Path, entry: &CatalogEntry) -> PathBuf {
    data_dir
        .join("models")
        .join(entry.kind.as_str())
        .join(entry.file_name)
}

/// Path of an installed model, or `None` if it isn't downloaded (or its
/// file went missing).
pub async fn installed_path(
    db: &SqlitePool,
    data_dir: &Path,
    id: &str,
) -> AppResult<Option<PathBuf>> {
    let Some(entry) = registry::find(id) else {
        return Ok(None);
    };
    let row: Option<String> =
        sqlx::query_scalar("SELECT file_path FROM installed_models WHERE id = ?")
            .bind(id)
            .fetch_optional(db)
            .await?;
    let path = model_path(data_dir, entry);
    Ok(row.filter(|_| path.is_file()).map(|_| path))
}

pub async fn list(db: &SqlitePool, data_dir: &Path) -> AppResult<Vec<ModelStatus>> {
    let mut out = Vec::with_capacity(registry::CATALOG.len());
    for entry in registry::CATALOG {
        let installed = installed_path(db, data_dir, entry.id).await?.is_some();
        out.push(ModelStatus {
            entry: entry.clone(),
            installed,
        });
    }
    Ok(out)
}

/// Download and register a model. Refuses unless the user accepted the
/// license in the UI (`license_accepted`).
pub async fn install(
    db: &SqlitePool,
    data_dir: &Path,
    client: &reqwest::Client,
    id: &str,
    license_accepted: bool,
    on_progress: impl Fn(Progress),
) -> AppResult<PathBuf> {
    let entry = registry::find(id).ok_or_else(|| AppError::NotFound(format!("model {id}")))?;
    if !license_accepted {
        return Err(AppError::Invalid(format!(
            "the {} license must be accepted before downloading {}",
            entry.license.id, entry.name
        )));
    }
    if let Some(path) = installed_path(db, data_dir, id).await? {
        return Ok(path);
    }

    let dest = model_path(data_dir, entry);
    tracing::info!(id, url = entry.url, "downloading model");
    download::download_verified(
        client,
        entry.url,
        &dest,
        entry.size_bytes,
        entry.sha256,
        on_progress,
    )
    .await?;

    let ts = now();
    sqlx::query(
        "INSERT INTO installed_models \
         (id, kind, name, file_path, size_bytes, sha256, license_id, license_accepted_at, installed_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT (id) DO UPDATE SET file_path = excluded.file_path, \
           installed_at = excluded.installed_at, license_accepted_at = excluded.license_accepted_at",
    )
    .bind(entry.id)
    .bind(entry.kind.as_str())
    .bind(entry.name)
    .bind(dest.display().to_string())
    .bind(entry.size_bytes as i64)
    .bind(entry.sha256)
    .bind(entry.license.id)
    .bind(&ts)
    .bind(&ts)
    .execute(db)
    .await?;
    tracing::info!(id, path = %dest.display(), "model installed");
    Ok(dest)
}

pub async fn delete(db: &SqlitePool, data_dir: &Path, id: &str) -> AppResult<()> {
    let entry = registry::find(id).ok_or_else(|| AppError::NotFound(format!("model {id}")))?;
    sqlx::query("DELETE FROM installed_models WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    let path = model_path(data_dir, entry);
    match tokio::fs::remove_file(&path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;

    #[tokio::test]
    async fn refuses_without_license_and_lists_uninstalled() {
        let db = connect_in_memory().await.unwrap();
        let dir = std::env::temp_dir().join(format!("yappa-models-{}", crate::db::new_id()));
        let client = reqwest::Client::new();

        let err = install(&db, &dir, &client, "whisper-tiny.en", false, |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.kind(), "invalid");
        assert!(!dir.exists(), "nothing downloaded");

        let models = list(&db, &dir).await.unwrap();
        assert_eq!(models.len(), registry::CATALOG.len());
        assert!(models.iter().all(|m| !m.installed));

        let err = install(&db, &dir, &client, "nope", true, |_| {}).await;
        assert_eq!(err.unwrap_err().kind(), "not_found");
    }

    /// Downloads the 78 MB tiny model for real:
    /// `cargo test live_install_tiny -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_install_tiny() {
        let db = connect_in_memory().await.unwrap();
        let dir = std::env::temp_dir().join(format!("yappa-models-{}", crate::db::new_id()));
        let client = reqwest::Client::new();
        let path = install(&db, &dir, &client, "whisper-tiny.en", true, |p| {
            println!("{}/{}", p.downloaded, p.total)
        })
        .await
        .unwrap();
        assert!(path.is_file());
        assert!(list(&db, &dir).await.unwrap()[0].installed);
        delete(&db, &dir, "whisper-tiny.en").await.unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
