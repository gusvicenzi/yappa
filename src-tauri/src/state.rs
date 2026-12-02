//! Shared application state, registered with `app.manage(...)` and read in
//! commands via `tauri::State<'_, AppState>`.
//!
//! Rust note: Tauri may call commands from many threads at once, so anything
//! stored here must be `Send + Sync` (safe to share across threads).
//! `SqlitePool` is already cheap to clone and thread-safe. The engines can be
//! swapped when settings change, so they sit behind a `RwLock` (many readers
//! or one writer at a time).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use sqlx::SqlitePool;

use crate::audio::capture::{MicHold, Recording};
use crate::audio::voice_io::VoiceIo;
use crate::engines::Engines;
use crate::tutor::analysis_worker::AnalysisWorker;
use crate::tutor::speech::Speaker;

pub struct AppState {
    /// `<app_data_dir>`: holds the DB, downloaded models and recordings.
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub db: SqlitePool,
    /// Shared HTTP client (connection pooling) for downloads.
    pub http: reqwest::Client,
    pub downloads: ActiveDownloads,
    /// The push-to-talk recording in progress, if any.
    pub recording: Mutex<Option<Recording>>,
    /// Hands-free with a Bluetooth mic: keeps it open between turns.
    pub mic_hold: Mutex<Option<MicHold>>,
    /// Hands-free on built-in speakers (M7): the echo-cancelling unit that
    /// owns the mic and speakers while it runs.
    pub voice_io: Mutex<Option<VoiceIo>>,
    /// Speaks tutor replies; owns the speaker output.
    pub speaker: Speaker,
    /// Background correction analysis; nudge it after each turn.
    pub analysis: AnalysisWorker,
    engines: RwLock<Engines>,
}

impl AppState {
    pub fn new(
        data_dir: PathBuf,
        db_path: PathBuf,
        db: SqlitePool,
        engines: Engines,
        speaker: Speaker,
    ) -> Self {
        Self {
            data_dir,
            db_path,
            db,
            http: reqwest::Client::new(),
            downloads: ActiveDownloads::default(),
            recording: Mutex::new(None),
            mic_hold: Mutex::new(None),
            voice_io: Mutex::new(None),
            speaker,
            analysis: AnalysisWorker::default(),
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

/// Ids of models currently downloading, so the same model isn't fetched twice.
#[derive(Default, Clone)]
pub struct ActiveDownloads(Arc<Mutex<HashSet<String>>>);

impl ActiveDownloads {
    /// Mark `id` as downloading. Returns `None` if it already is. The mark
    /// is removed when the returned guard is dropped (even on error/panic).
    ///
    /// Rust note: this "guard" pattern uses `Drop` (a destructor) as a
    /// `finally` block that can't be forgotten.
    pub fn begin(&self, id: &str) -> Option<DownloadGuard> {
        let mut set = self.0.lock().unwrap_or_else(|p| p.into_inner());
        set.insert(id.to_string()).then(|| DownloadGuard {
            set: self.clone(),
            id: id.to_string(),
        })
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(id)
    }
}

pub struct DownloadGuard {
    set: ActiveDownloads,
    id: String,
}

impl Drop for DownloadGuard {
    fn drop(&mut self) {
        self.set
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_guard_is_exclusive_and_released_on_drop() {
        let d = ActiveDownloads::default();
        let g = d.begin("a").unwrap();
        assert!(d.begin("a").is_none());
        assert!(d.is_active("a"));
        drop(g);
        assert!(!d.is_active("a"));
        assert!(d.begin("a").is_some());
    }
}
