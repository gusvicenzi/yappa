//! Tutor logic: turn orchestration, prompts, sentence splitting and
//! correction analysis. Independent of Tauri so it can be unit-tested.

pub mod language;
pub mod orchestrator;
pub mod prompt;
pub mod sanitize;
#[allow(dead_code)] // wired into the TTS pipeline in M3.4
pub mod sentences;
