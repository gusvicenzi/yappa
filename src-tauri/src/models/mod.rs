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
    /// ISO time of the download, when installed.
    pub installed_at: Option<String>,
}

/// Everything the model manager page shows (M5.5).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsOverview {
    pub models: Vec<ModelStatus>,
    /// Bytes under `<data_dir>/models`, including unfinished downloads.
    pub disk_bytes: u64,
    pub models_dir: String,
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
        let installed_at: Option<String> =
            sqlx::query_scalar("SELECT installed_at FROM installed_models WHERE id = ?")
                .bind(entry.id)
                .fetch_optional(db)
                .await?;
        // A row whose file went missing counts as not installed.
        let installed_at = installed_at.filter(|_| model_path(data_dir, entry).is_file());
        out.push(ModelStatus {
            entry: entry.clone(),
            installed: installed_at.is_some(),
            installed_at,
        });
    }
    Ok(out)
}

/// Ids of the downloaded models (for `stt::resolve_model`).
pub async fn installed_ids(
    db: &SqlitePool,
    data_dir: &Path,
) -> AppResult<std::collections::HashSet<String>> {
    Ok(list(db, data_dir)
        .await?
        .into_iter()
        .filter(|m| m.installed)
        .map(|m| m.entry.id.to_string())
        .collect())
}

pub async fn overview(db: &SqlitePool, data_dir: &Path) -> AppResult<ModelsOverview> {
    let dir = data_dir.join("models");
    let walk = dir.clone();
    let disk_bytes = tokio::task::spawn_blocking(move || dir_size(&walk))
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    Ok(ModelsOverview {
        models: list(db, data_dir).await?,
        disk_bytes,
        models_dir: dir.display().to_string(),
    })
}

/// Total size of the files under `dir` (0 if it doesn't exist). Symlinks are
/// not followed, so a link can't make us count something twice.
fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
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

    #[tokio::test]
    async fn overview_counts_files_and_install_dates() {
        let db = connect_in_memory().await.unwrap();
        let dir = std::env::temp_dir().join(format!("yappa-models-{}", crate::db::new_id()));
        assert_eq!(overview(&db, &dir).await.unwrap().disk_bytes, 0);

        // Fake an installed VAD model (10 bytes) and a partial download (5).
        let entry = registry::find(crate::vad::SILERO_MODEL_ID).unwrap();
        let path = model_path(&dir, entry);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, [0u8; 10]).unwrap();
        std::fs::create_dir_all(dir.join("models/stt")).unwrap();
        std::fs::write(dir.join("models/stt/x.part"), [0u8; 5]).unwrap();
        sqlx::query(
            "INSERT INTO installed_models VALUES (?, 'vad', 'Silero', ?, 10, 'x', 'MIT', 't', '2026-01-02T00:00:00Z')",
        )
        .bind(entry.id)
        .bind(path.display().to_string())
        .execute(&db)
        .await
        .unwrap();

        let o = overview(&db, &dir).await.unwrap();
        assert_eq!(o.disk_bytes, 15);
        let vad = o.models.iter().find(|m| m.entry.id == entry.id).unwrap();
        assert!(vad.installed);
        assert_eq!(vad.installed_at.as_deref(), Some("2026-01-02T00:00:00Z"));
        assert!(o.models.iter().filter(|m| m.installed).count() == 1);

        delete(&db, &dir, entry.id).await.unwrap();
        assert_eq!(overview(&db, &dir).await.unwrap().disk_bytes, 5);
        std::fs::remove_dir_all(dir).unwrap();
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
