//! Shared application state, registered with `app.manage(...)` and read in
//! commands via `tauri::State<'_, AppState>`.
//!
//! Rust note: Tauri may call commands from many threads at once, so anything
//! stored here must be `Send + Sync` (safe to share across threads).
//! `SqlitePool` is already cheap to clone and thread-safe. The engines can be
//! swapped when settings change, so they sit behind a `RwLock` (many readers
//! or one writer at a time).

use std::path::PathBuf;
use std::sync::RwLock;

use sqlx::SqlitePool;

use crate::engines::Engines;

pub struct AppState {
    /// `<app_data_dir>`: holds the DB, downloaded models and recordings.
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub db: SqlitePool,
    engines: RwLock<Engines>,
}

impl AppState {
    pub fn new(data_dir: PathBuf, db_path: PathBuf, db: SqlitePool, engines: Engines) -> Self {
        Self {
            data_dir,
            db_path,
            db,
            engines: RwLock::new(engines),
        }
    }

    /// A snapshot of the active engines. Cloning only copies `Arc` pointers,
    /// and the lock is released right away, so it's never held across `.await`.
    pub fn engines(&self) -> Engines {
        self.engines
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn set_engines(&self, engines: Engines) {
        *self
            .engines
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = engines;
    }
}
