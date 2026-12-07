//! Tutor logic: turn orchestration, prompts, sentence splitting and
//! correction analysis. Independent of Tauri so it can be unit-tested.

pub mod analysis;
pub mod analysis_worker;
pub mod language;
pub mod orchestrator;
pub mod patterns;
pub mod prompt;
pub mod replay;
pub mod sanitize;
pub mod sentences;
pub mod speech;
pub mod summary;
pub mod translate;
