//! Shared application state, registered with `app.manage(...)` and read in
//! commands via `tauri::State<'_, AppState>`.
//!
//! Rust note: Tauri may call commands from many threads at once, so anything
//! stored here must be `Send + Sync` (safe to share across threads).
//! `SqlitePool` is already cheap to clone and thread-safe.

use std::path::PathBuf;

use sqlx::SqlitePool;

pub struct AppState {
    /// `<app_data_dir>`: holds the DB, downloaded models and recordings.
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub db: SqlitePool,
}
