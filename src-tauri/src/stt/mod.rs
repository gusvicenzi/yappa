//! Speech-to-text engines behind the `SttEngine` trait.

pub mod resolve;
pub mod stub;
pub mod whisper;

pub use resolve::{ResolvedModel, resolve_model};

use async_trait::async_trait;
use serde::Serialize;

use crate::error::AppResult;

/// One recognized word with timing and confidence (feeds `message_words`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub text: String,
    pub start_ms: u32,
    pub end_ms: u32,
    /// 0.0..=1.0
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub text: String,
    pub words: Vec<Word>,
    pub avg_confidence: f32,
}

#[async_trait]
pub trait SttEngine: Send + Sync {
    fn id(&self) -> &'static str;

    /// `pcm_16k_mono`: f32 samples in -1.0..=1.0 at 16 kHz.
    /// `lang`: the Whisper language code of the speech, e.g. "en" or "pt".
    /// `model`: catalog id of the model to use (see `resolve_model`).
    /// Engines without downloadable models ignore it.
    ///
    /// Rust note: taking `Vec<f32>` by value (not `&[f32]`) hands ownership to
    /// the engine, so it can move the buffer into a blocking worker thread.
    async fn transcribe(
        &self,
        pcm_16k_mono: Vec<f32>,
        lang: &str,
        model: &str,
    ) -> AppResult<Transcript>;

    /// Free whatever the engine keeps loaded (a model in memory). Called when
    /// the app quits; engines with nothing to free keep this default no-op.
    fn unload(&self) {}
}
