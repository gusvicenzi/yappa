//! Text-to-speech engines behind the `TtsEngine` trait.

pub mod google;
pub mod ollama;
pub mod router;
pub mod stub;
#[cfg(target_os = "macos")]
pub mod system;

use async_trait::async_trait;
use serde::Serialize;

use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
}

/// `TtsEngine::languages()` value for an engine that speaks anything (the stub).
pub const ANY_LANGUAGE: &str = "*";

/// What an engine supports. The UI only shows controls that are supported
/// (e.g. Ollama's Phonon has no speed control, so the slider is hidden).
#[derive(Debug, Clone, Serialize)]
pub struct TtsCapabilities {
    pub speed: bool,
}

#[derive(Debug, Clone)]
pub struct TtsOptions {
    /// The language being spoken (a `LanguagePack` code, e.g. "pt-BR").
    pub lang: String,
    pub voice: Option<String>,
    /// 1.0 = normal. Ignored unless `capabilities().speed` is true.
    #[allow(dead_code)] // read by engines with speed control (Kokoro/Piper, later)
    pub speed: f32,
}

impl Default for TtsOptions {
    fn default() -> Self {
        Self {
            lang: "en".into(),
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
    /// Name shown in Settings ("Phonon (Ollama)").
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> TtsCapabilities;
    /// Language codes this engine can speak (`ANY_LANGUAGE` = all).
    fn languages(&self) -> &'static [&'static str];
    /// Voices for `lang` the engine offers right now (may need a network call).
    async fn voices(&self, lang: &str) -> AppResult<Vec<Voice>>;
    async fn synthesize(&self, text: &str, opts: &TtsOptions) -> AppResult<AudioClip>;

    /// A caveat about how this engine speaks `lang` ("European Portuguese
    /// accent"), shown next to its name in Settings. Most engines have none.
    fn accent_note(&self, _lang: &str) -> Option<&'static str> {
        None
    }

    /// Rust note: a trait method with a body is a default implementation;
    /// engines get it for free, like a method on a TS base class.
    fn speaks(&self, lang: &str) -> bool {
        self.languages()
            .iter()
            .any(|l| *l == ANY_LANGUAGE || *l == lang)
    }
}
