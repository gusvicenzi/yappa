// TEMPORARY: the skeleton defines types before commands use them.
// Remove at M0.8, when everything is wired, so clippy catches real dead code.
#![allow(dead_code)]

mod audio;
mod commands;
mod db;
mod engines;
mod error;
mod llm;
mod models;
mod state;
mod stt;
mod tts;
mod tutor;

use tauri::Manager;

use crate::state::AppState;

fn init_logging() {
    use tracing_subscriber::EnvFilter;
    // Override with e.g. `RUST_LOG=yappa_lib=trace yarn tauri dev`.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,yappa_lib=debug"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();

    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join(db::DB_FILE_NAME);
            tracing::info!(db = %db_path.display(), "starting Yappa");

            // `setup` is synchronous, so we block once at startup to open the
            // DB and run migrations before any command can use it.
            let db = tauri::async_runtime::block_on(db::connect(&db_path))?;

            app.manage(AppState {
                data_dir,
                db_path,
                db,
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
