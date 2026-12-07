//! Thin `#[tauri::command]` wrappers. Logic lives in the other modules.
//!
//! Each command returns `AppResult<T>`; Tauri serializes `Ok(T)` as the
//! resolved value of `invoke()` and `Err(AppError)` as the rejected
//! `{ kind, message }` object.

pub mod analysis;
pub mod app;
pub mod chat;
pub mod hardware;
pub mod languages;
pub mod llm;
pub mod models;
pub mod profile;
pub mod secrets;
pub mod sessions;
pub mod settings;
pub mod speech;
pub mod translate;
pub mod voice;
