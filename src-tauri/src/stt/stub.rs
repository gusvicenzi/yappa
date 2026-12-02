//! Offline stand-in for STT: always "hears" the same sentence.

use async_trait::async_trait;

use super::{SttEngine, Transcript, Word};
use crate::error::AppResult;

pub struct StubStt;

#[async_trait]
impl SttEngine for StubStt {
    fn id(&self) -> &'static str {
        "stub"
    }

    async fn transcribe(
        &self,
        _pcm_16k_mono: Vec<f32>,
        _lang: &str,
        _model: &str,
    ) -> AppResult<Transcript> {
        let words = vec![
            word("I", 0, 200, 0.98),
            word("goes", 200, 500, 0.71),
            word("to", 500, 600, 0.95),
            word("the", 600, 700, 0.97),
            word("park", 700, 1100, 0.93),
        ];
        let avg_confidence = words.iter().map(|w| w.confidence).sum::<f32>() / words.len() as f32;
        Ok(Transcript {
            text: "I goes to the park".into(),
            words,
            avg_confidence,
        })
    }
}

fn word(text: &str, start_ms: u32, end_ms: u32, confidence: f32) -> Word {
    Word {
        text: text.into(),
        start_ms,
        end_ms,
        confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn returns_words_matching_text() {
        let t = StubStt
            .transcribe(vec![0.0; 16_000], "en", "any")
            .await
            .unwrap();
        let joined: Vec<&str> = t.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(joined.join(" "), t.text);
        assert!(t.avg_confidence > 0.0 && t.avg_confidence <= 1.0);
    }
}
