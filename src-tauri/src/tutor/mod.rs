//! Tutor logic: turn orchestration, prompts, sentence splitting and
//! correction analysis. Independent of Tauri so it can be unit-tested.

#[allow(dead_code)] // wired into the turn flow in M4.4
pub mod analysis;
pub mod language;
pub mod orchestrator;
pub mod prompt;
pub mod sanitize;
pub mod sentences;
pub mod speech;
