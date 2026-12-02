//! Offline stand-in for TTS: returns silence sized to the text length.

use async_trait::async_trait;

use super::{ANY_LANGUAGE, AudioClip, TtsCapabilities, TtsEngine, TtsOptions, Voice};
use crate::error::AppResult;

pub struct StubTts;

pub const ID: &str = "stub";

const SAMPLE_RATE: u32 = 24_000;

#[async_trait]
impl TtsEngine for StubTts {
    fn id(&self) -> &'static str {
        ID
    }

    fn name(&self) -> &'static str {
        "Silent (test)"
    }

    fn capabilities(&self) -> TtsCapabilities {
        TtsCapabilities { speed: false }
    }

    fn languages(&self) -> &'static [&'static str] {
        &[ANY_LANGUAGE]
    }

    async fn voices(&self, _lang: &str) -> AppResult<Vec<Voice>> {
        Ok(vec![Voice {
            id: "silent".into(),
            name: "Silent".into(),
        }])
    }

    async fn synthesize(&self, text: &str, _opts: &TtsOptions) -> AppResult<AudioClip> {
        // ~60 ms per character, a rough speaking rate.
        let len = text.chars().count() * SAMPLE_RATE as usize * 60 / 1000;
        Ok(AudioClip {
            samples: vec![0.0; len],
            sample_rate: SAMPLE_RATE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn longer_text_gives_longer_clip() {
        let opts = TtsOptions::default();
        let short = StubTts.synthesize("Hi.", &opts).await.unwrap();
        let long = StubTts
            .synthesize("Hello there, how are you?", &opts)
            .await
            .unwrap();
        assert!(long.duration_ms() > short.duration_ms());
        assert_eq!(short.sample_rate, SAMPLE_RATE);
    }
}
