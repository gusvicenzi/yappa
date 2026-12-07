//! Text-to-speech through Ollama's OpenAI-compatible speech endpoint
//! (`POST /v1/audio/speech`), served by the Phonon models: the configured
//! model (`phonon`, English, Apache-2.0) for English, and the pack's
//! `phonon_model` (`phonon:es`, `phonon:pt`, `phonon:de`, CC BY-NC 4.0) for the others.
//!
//! Docs: https://docs.ollama.com/capabilities/speech
//! - `response_format: "pcm"` returns raw 16-bit little-endian mono at 24 kHz.
//! - Only `speed = 1` is accepted, so `capabilities().speed` is false.
//! - Input is limited to 4,096 characters per request.
//! - Voices come from `/api/show` (`voices`); an unknown voice is a 400.

use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;

use super::{AudioClip, TtsCapabilities, TtsEngine, TtsOptions, Voice};
use crate::error::{AppError, AppResult};
use crate::tutor::language;

pub const ID: &str = "ollama";
pub const DEFAULT_MODEL: &str = "phonon";
const SAMPLE_RATE: u32 = 24_000;
const MAX_INPUT_CHARS: usize = 4_096;

pub struct OllamaTts {
    client: reqwest::Client,
    base_url: String,
    model: String,
}

impl OllamaTts {
    pub fn new(base_url: &str, model: &str) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| tts_err(format!("could not create HTTP client: {e}")))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
        })
    }

    /// The Phonon tag that speaks `lang`: the pack's own model, else the
    /// configured (English) one.
    fn model_for(&self, lang: &str) -> &str {
        language::pack(lang)
            .and_then(|p| p.phonon_model)
            .unwrap_or(&self.model)
    }

    fn transport_err(&self, e: reqwest::Error) -> AppError {
        if e.is_connect() {
            tts_err(format!(
                "Ollama isn't running at {}. Open the Ollama app or run `ollama serve`.",
                self.base_url
            ))
        } else {
            tts_err(format!("speech request failed: {e}"))
        }
    }
}

#[derive(Serialize)]
struct SpeechRequest<'a> {
    model: &'a str,
    input: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<&'a str>,
    response_format: &'a str,
}

/// Raw 16-bit little-endian PCM to f32 samples. An odd trailing byte (a
/// truncated sample) is ignored.
fn pcm16le_to_f32(bytes: &[u8]) -> Vec<f32> {
    // `as_chunks` splits into `[u8; 2]` arrays plus a remainder we drop.
    let (samples, _remainder) = bytes.as_chunks::<2>();
    samples
        .iter()
        .map(|b| i16::from_le_bytes(*b) as f32 / 32_768.0)
        .collect()
}

/// `/api/show` lists voices either as strings or as objects with a name;
/// accept both so a small format change doesn't hide every voice.
fn parse_voices(show: &serde_json::Value) -> Vec<Voice> {
    let Some(list) = show.get("voices").and_then(|v| v.as_array()) else {
        return vec![];
    };
    list.iter()
        .filter_map(|v| {
            let id = v
                .as_str()
                .or_else(|| v.get("name").and_then(|n| n.as_str()))
                .or_else(|| v.get("id").and_then(|n| n.as_str()))?;
            // "default" is what omitting the voice gives; the UI already
            // offers that as "Default".
            if id.eq_ignore_ascii_case("default") {
                return None;
            }
            Some(Voice {
                id: id.to_string(),
                name: titlecase(id),
            })
        })
        .collect()
}

fn titlecase(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

#[async_trait]
impl TtsEngine for OllamaTts {
    fn id(&self) -> &'static str {
        ID
    }

    fn name(&self) -> &'static str {
        "Phonon (Ollama)"
    }

    fn capabilities(&self) -> TtsCapabilities {
        TtsCapabilities { speed: false }
    }

    /// English plus every pack with a `phonon_model` (a test keeps the two
    /// in sync).
    fn languages(&self) -> &'static [&'static str] {
        &["en", "es", "pt-BR", "de"]
    }

    fn accent_note(&self, lang: &str) -> Option<&'static str> {
        language::pack(lang).and_then(|p| p.phonon_accent)
    }

    async fn voices(&self, lang: &str) -> AppResult<Vec<Voice>> {
        let model = self.model_for(lang);
        let resp = self
            .client
            .post(format!("{}/api/show", self.base_url))
            .json(&serde_json::json!({ "model": model }))
            .send()
            .await
            .map_err(|e| self.transport_err(e))?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(model_missing(model));
        }
        let show: serde_json::Value = resp
            .error_for_status()
            .map_err(|e| self.transport_err(e))?
            .json()
            .await
            .map_err(|e| self.transport_err(e))?;
        Ok(parse_voices(&show))
    }

    async fn synthesize(&self, text: &str, opts: &TtsOptions) -> AppResult<AudioClip> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(AudioClip {
                samples: vec![],
                sample_rate: SAMPLE_RATE,
            });
        }
        // Sentences are far below the limit; this only guards odd input.
        let input: String = text.chars().take(MAX_INPUT_CHARS).collect();
        let model = self.model_for(&opts.lang);
        let body = SpeechRequest {
            model,
            input: &input,
            voice: opts.voice.as_deref().filter(|v| !v.is_empty()),
            response_format: "pcm",
        };
        let resp = self
            .client
            .post(format!("{}/v1/audio/speech", self.base_url))
            .json(&body)
            .send()
            .await
            .map_err(|e| self.transport_err(e))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            let message = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| {
                    v.pointer("/error/message")
                        .or_else(|| v.get("error"))
                        .and_then(|m| m.as_str())
                        .map(String::from)
                })
                .unwrap_or_else(|| format!("HTTP {status}: {text}"));
            if status == reqwest::StatusCode::NOT_FOUND || message.contains("not found") {
                return Err(model_missing(model));
            }
            return Err(tts_err(message));
        }

        let bytes = resp.bytes().await.map_err(|e| self.transport_err(e))?;
        Ok(AudioClip {
            samples: pcm16le_to_f32(&bytes),
            sample_rate: SAMPLE_RATE,
        })
    }
}

fn model_missing(model: &str) -> AppError {
    let license = if language::SUPPORTED
        .iter()
        .any(|p| p.phonon_model == Some(model))
    {
        " Its license (CC BY-NC 4.0) allows non-commercial use only."
    } else {
        ""
    };
    AppError::Invalid(format!(
        "The speech model '{model}' isn't installed in Ollama. Run `ollama pull {model}`.{license}"
    ))
}

fn tts_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: "ollama-tts".into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_pcm16le() {
        let bytes = [0x00, 0x00, 0xff, 0x7f, 0x00, 0x80, 0x01];
        let s = pcm16le_to_f32(&bytes);
        assert_eq!(s.len(), 3, "odd trailing byte ignored");
        assert_eq!(s[0], 0.0);
        assert!((s[1] - 1.0).abs() < 1e-4);
        assert_eq!(s[2], -1.0);
    }

    #[test]
    fn parses_voice_lists_in_either_shape() {
        let strings = serde_json::json!({ "voices": ["zoey", "default", "Easton"] });
        let objects = serde_json::json!({ "voices": [{ "name": "freya" }] });
        assert_eq!(
            parse_voices(&strings),
            [
                Voice {
                    id: "zoey".into(),
                    name: "Zoey".into()
                },
                Voice {
                    id: "Easton".into(),
                    name: "Easton".into()
                },
            ]
        );
        assert_eq!(parse_voices(&objects)[0].id, "freya");
        assert!(parse_voices(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn languages_match_the_packs_with_a_phonon_model() {
        let engine = OllamaTts::new("http://localhost:11434", DEFAULT_MODEL).unwrap();
        let mut expected = vec!["en"];
        expected.extend(
            language::SUPPORTED
                .iter()
                .filter(|p| p.phonon_model.is_some())
                .map(|p| p.code),
        );
        assert_eq!(engine.languages(), expected.as_slice());
    }

    #[test]
    fn picks_the_model_by_language() {
        let engine = OllamaTts::new("http://localhost:11434", "phonon").unwrap();
        assert_eq!(engine.model_for("en"), "phonon");
        assert_eq!(engine.model_for("es"), "phonon:es");
        assert_eq!(engine.model_for("pt-BR"), "phonon:pt");
        assert_eq!(engine.model_for("de"), "phonon:de");
        assert_eq!(
            engine.accent_note("pt-BR"),
            Some("European Portuguese accent")
        );
        assert_eq!(engine.accent_note("es"), None);
        assert!(
            model_missing("phonon:es")
                .to_string()
                .contains("non-commercial")
        );
        assert!(
            !model_missing("phonon")
                .to_string()
                .contains("non-commercial")
        );
    }

    #[test]
    fn request_omits_empty_voice() {
        let body = SpeechRequest {
            model: "phonon",
            input: "Hi.",
            voice: None,
            response_format: "pcm",
        };
        let json = serde_json::to_value(&body).unwrap();
        assert!(json.get("voice").is_none());
        assert_eq!(json["response_format"], "pcm");
    }

    /// Needs `ollama pull phonon`:
    /// `cargo test live_ollama_tts -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_ollama_tts() {
        let tts = OllamaTts::new("http://localhost:11434", DEFAULT_MODEL).unwrap();
        let voices = tts.voices("en").await.unwrap();
        println!("voices: {voices:?}");
        let clip = tts
            .synthesize("Hello! How was your weekend?", &TtsOptions::default())
            .await
            .unwrap();
        println!("{} ms of audio", clip.duration_ms());
        assert!(clip.duration_ms() > 500);
        let peak = clip.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.01, "not silent");
    }

    /// Speaks Spanish, Portuguese and German with their Phonon tags and transcribes
    /// the audio back with Whisper, to check the voices are understandable.
    /// Needs `phonon:es`, `phonon:pt` and `phonon:de` pulled in Ollama and a multilingual model:
    /// `YAPPA_WHISPER_MODEL=/path/ggml-large-v3-turbo-q5_0.bin cargo test live_phonon_round_trip -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_phonon_round_trip() {
        use crate::audio::resample::resample_mono;
        use crate::stt::{SttEngine, whisper::WhisperStt};

        let model = std::env::var("YAPPA_WHISPER_MODEL").expect("set YAPPA_WHISPER_MODEL");
        let stt = WhisperStt::from_path(std::path::PathBuf::from(model));
        let tts = OllamaTts::new("http://localhost:11434", DEFAULT_MODEL).unwrap();
        let samples = [
            (
                "es",
                "es",
                "Hola, ¿cómo estás? ¿Qué hiciste el fin de semana con tus amigos?",
            ),
            (
                "pt-BR",
                "pt",
                "Oi, tudo bem? O que você fez no fim de semana com a sua família?",
            ),
            (
                "de",
                "de",
                "Hallo, wie geht's? Am 3. Oktober fahre ich mit meinen Freunden nach München.",
            ),
        ];
        for (lang, whisper_lang, text) in samples {
            let opts = TtsOptions {
                lang: lang.into(),
                ..TtsOptions::default()
            };
            let clip = tts.synthesize(text, &opts).await.unwrap();
            let audio = resample_mono(&clip.samples, clip.sample_rate, 16_000).unwrap();
            let t = stt.transcribe(audio, whisper_lang, "test").await.unwrap();
            println!(
                "{lang}: {} ms, confidence {:.2}\n  said:  {text}\n  heard: {}",
                clip.duration_ms(),
                t.avg_confidence,
                t.text.trim()
            );
            assert!(clip.duration_ms() > 1_000);
            assert!(t.avg_confidence > 0.5, "{lang}: {:.2}", t.avg_confidence);
        }
    }
}
