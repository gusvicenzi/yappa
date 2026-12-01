//! Tutor logic: turn orchestration, prompts, sentence splitting and
//! correction analysis. Independent of Tauri so it can be unit-tested.

pub mod language;
pub mod orchestrator;
pub mod prompt;
pub mod sanitize;
pub mod sentences;
pub mod speech;
