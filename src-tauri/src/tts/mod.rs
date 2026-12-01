//! Text-to-speech engines behind the `TtsEngine` trait.

pub mod ollama;
pub mod stub;

use async_trait::async_trait;
use serde::Serialize;

use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
}

/// What an engine supports. The UI only shows controls that are supported
/// (e.g. Ollama's Phonon has no speed control, so the slider is hidden).
#[derive(Debug, Clone, Serialize)]
pub struct TtsCapabilities {
    pub speed: bool,
}

#[derive(Debug, Clone)]
pub struct TtsOptions {
    pub voice: Option<String>,
    /// 1.0 = normal. Ignored unless `capabilities().speed` is true.
    #[allow(dead_code)] // read by engines with speed control (Kokoro/Piper, later)
    pub speed: f32,
}

impl Default for TtsOptions {
    fn default() -> Self {
        Self {
            voice: None,
            speed: 1.0,
        }
    }
}

/// Mono audio in f32 samples (-1.0..=1.0).
#[derive(Debug, Clone)]
pub struct AudioClip {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl AudioClip {
    pub fn duration_ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / self.sample_rate as u64
    }
}

#[async_trait]
pub trait TtsEngine: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> TtsCapabilities;
    /// Voices the engine offers right now (may need a network call).
    async fn voices(&self) -> AppResult<Vec<Voice>>;
    async fn synthesize(&self, text: &str, opts: &TtsOptions) -> AppResult<AudioClip>;
}
