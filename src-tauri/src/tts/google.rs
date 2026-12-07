//! Google Cloud Text-to-Speech (REST v1) with an API key from the keychain.
//!
//! Docs (checked 2026-12-02): https://docs.cloud.google.com/text-to-speech/docs/reference/rest
//! - `POST /v1/text:synthesize`: `input.text` (≤ 5,000 bytes), `voice
//!   { languageCode, name }`, `audioConfig { audioEncoding, sampleRateHertz,
//!   speakingRate }`. `LINEAR16` comes back base64-encoded with a WAV header.
//! - `GET /v1/voices?languageCode=es`: `voices[] { name, languageCodes }`.
//!   Names are `<locale>-<model>-<voice>`, e.g. `pt-BR-Chirp3-HD-Achernar`.
//! - The key goes in the `X-Goog-Api-Key` header, never in the URL.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use serde::Deserialize;

use super::{AudioClip, TtsCapabilities, TtsEngine, TtsOptions, Voice};
use crate::error::{AppError, AppResult};
use crate::secrets;
use crate::tutor::language::{self, LanguagePack};

pub const ID: &str = "google";
const BASE_URL: &str = "https://texttospeech.googleapis.com";
const SAMPLE_RATE: u32 = 24_000;
const MAX_INPUT_BYTES: usize = 5_000;

/// Voice families we offer, best first: `(marker in the name, label)`.
/// Others (Studio, Journey, Polyglot, News, older Chirp HD) are skipped.
const TIERS: &[(&str, &str)] = &[
    ("-Chirp3-HD-", "Chirp 3 HD"),
    ("-Neural2-", "Neural2"),
    ("-Wavenet-", "WaveNet"),
    ("-Standard-", "Standard"),
];

/// Where the API key comes from.
pub enum KeySource {
    /// The OS keychain, read on every use, so a key saved or removed in
    /// Settings applies at once.
    Keychain,
    /// A fixed key (live tests).
    #[cfg_attr(not(test), allow(dead_code))]
    Fixed(String),
}

pub struct GoogleTts {
    client: reqwest::Client,
    base_url: String,
    key: KeySource,
    /// Voices per language code, sorted best first. Rust note: a `Mutex`
    /// lets `&self` methods update the cache safely from several tasks.
    voices: Mutex<HashMap<String, Vec<Voice>>>,
}

impl GoogleTts {
    pub fn new(key: KeySource) -> AppResult<Self> {
        Self::with_base_url(BASE_URL, key)
    }

    fn with_base_url(base_url: &str, key: KeySource) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| tts_err(format!("could not create HTTP client: {e}")))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            key,
            voices: Mutex::new(HashMap::new()),
        })
    }

    async fn key(&self) -> AppResult<String> {
        let key = match &self.key {
            KeySource::Fixed(k) => Some(k.clone()),
            KeySource::Keychain => {
                tokio::task::spawn_blocking(|| secrets::get(secrets::GOOGLE_TTS))
                    .await
                    .map_err(|e| tts_err(e.to_string()))??
            }
        };
        key.ok_or_else(|| {
            AppError::Invalid(
                "Add a Google Cloud API key in Settings → Models to use Google voices.".into(),
            )
        })
    }

    /// Voices for `pack`, from the cache or the API.
    async fn voices_for(&self, pack: &LanguagePack) -> AppResult<Vec<Voice>> {
        if let Some(v) = self.voices.lock().unwrap().get(pack.code) {
            return Ok(v.clone());
        }
        let resp = self
            .client
            // `whisper_lang` is a bare ISO code ("es"), safe in a URL as is.
            .get(format!(
                "{}/v1/voices?languageCode={}",
                self.base_url, pack.whisper_lang
            ))
            .header("X-Goog-Api-Key", self.key().await?)
            .send()
            .await
            .map_err(transport_err)?;
        let resp = check(resp).await?;
        let list: VoiceList = resp.json().await.map_err(transport_err)?;
        let voices = pick_voices(list, pack);
        self.voices
            .lock()
            .unwrap()
            .insert(pack.code.to_string(), voices.clone());
        Ok(voices)
    }
}

#[derive(Deserialize)]
struct VoiceList {
    #[serde(default)]
    voices: Vec<GoogleVoice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleVoice {
    name: String,
    #[serde(default)]
    language_codes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SynthesizeResponse {
    audio_content: String,
}

/// `es-US-Chirp3-HD-Kore` → locale `es-US`, tier 0, voice `Kore`.
fn parse_name(name: &str) -> Option<(&str, usize, &str)> {
    let (tier, (marker, _)) = TIERS
        .iter()
        .enumerate()
        .find(|(_, (m, _))| name.contains(m))?;
    let (locale, voice) = name.split_once(marker)?;
    Some((locale, tier, voice))
}

/// The voices that suit `pack`: known families in its locales, ordered by
/// locale preference (the pack's variety first), then family, then name.
fn pick_voices(list: VoiceList, pack: &LanguagePack) -> Vec<Voice> {
    let mut found: Vec<(usize, usize, Voice)> = list
        .voices
        .iter()
        .filter_map(|v| {
            let (locale, tier, short) = parse_name(&v.name)?;
            let rank = pack
                .system_voice_locales
                .iter()
                .position(|l| *l == locale)?;
            if !v.language_codes.is_empty() && !v.language_codes.iter().any(|c| c == locale) {
                return None;
            }
            Some((
                rank,
                tier,
                Voice {
                    id: v.name.clone(),
                    name: format!("{short} · {} · {locale}", TIERS[tier].1),
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| (a.0, a.1, &a.2.name).cmp(&(b.0, b.1, &b.2.name)));
    found.into_iter().map(|(_, _, v)| v).collect()
}

/// Cut `text` to at most `max` bytes on a character boundary.
fn clip_bytes(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// LINEAR16 audio (a WAV file) to f32 samples.
fn decode_wav(bytes: &[u8]) -> AppResult<AudioClip> {
    let reader = hound::WavReader::new(Cursor::new(bytes))
        .map_err(|e| tts_err(format!("unreadable audio from Google: {e}")))?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.bits_per_sample != 16 {
        return Err(tts_err(format!(
            "unexpected audio from Google: {} channels, {} bits",
            spec.channels, spec.bits_per_sample
        )));
    }
    let samples = reader
        .into_samples::<i16>()
        .map(|s| s.map(|s| s as f32 / 32_768.0))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| tts_err(format!("unreadable audio from Google: {e}")))?;
    Ok(AudioClip {
        samples,
        sample_rate: spec.sample_rate,
    })
}

/// Turn an error response into a message the learner can act on.
async fn check(resp: reqwest::Response) -> AppResult<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    Err(api_error(status.as_u16(), &body))
}

fn api_error(status: u16, body: &str) -> AppError {
    let json: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let message = json
        .pointer("/error/message")
        .and_then(|m| m.as_str())
        .unwrap_or(body)
        .to_string();
    let code = json
        .pointer("/error/status")
        .and_then(|m| m.as_str())
        .unwrap_or("");
    let lower = message.to_lowercase();
    if lower.contains("api key not valid") || lower.contains("api_key_invalid") {
        return AppError::Invalid(
            "Google rejected the API key. Check it in Settings → Models.".into(),
        );
    }
    if lower.contains("has not been used") || lower.contains("is disabled") {
        return AppError::Invalid(
            "The Cloud Text-to-Speech API isn't enabled for this key's Google Cloud project. \
             Enable it in the Google Cloud console (APIs & Services → Library)."
                .into(),
        );
    }
    if status == 429 || code == "RESOURCE_EXHAUSTED" {
        return tts_err("Google's quota for this key is used up. Try again later.");
    }
    if status == 403 {
        return AppError::Invalid(format!(
            "Google refused the request: {message}. Check that the key may use the \
             Cloud Text-to-Speech API."
        ));
    }
    tts_err(format!("HTTP {status}: {message}"))
}

fn transport_err(e: reqwest::Error) -> AppError {
    if e.is_connect() || e.is_timeout() {
        tts_err("Couldn't reach Google Cloud. Check your internet connection.")
    } else {
        tts_err(format!("speech request failed: {e}"))
    }
}

fn tts_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: "google-tts".into(),
        message: message.into(),
    }
}

#[async_trait]
impl TtsEngine for GoogleTts {
    fn id(&self) -> &'static str {
        ID
    }

    fn name(&self) -> &'static str {
        "Google Cloud"
    }

    fn capabilities(&self) -> TtsCapabilities {
        TtsCapabilities { speed: true }
    }

    /// Every supported pack (a test keeps the two in sync).
    fn languages(&self) -> &'static [&'static str] {
        &["en", "es", "pt-BR", "it", "de"]
    }

    async fn voices(&self, lang: &str) -> AppResult<Vec<Voice>> {
        self.voices_for(&language::require(lang)?).await
    }

    async fn synthesize(&self, text: &str, opts: &TtsOptions) -> AppResult<AudioClip> {
        let text = clip_bytes(text.trim(), MAX_INPUT_BYTES);
        if text.is_empty() {
            return Ok(AudioClip {
                samples: vec![],
                sample_rate: SAMPLE_RATE,
            });
        }
        let pack = language::require(&opts.lang)?;
        let voices = self.voices_for(&pack).await?;
        // The learner's voice if it is still offered for this language,
        // else the best one (a Chirp 3 HD voice in the pack's variety).
        let voice = opts
            .voice
            .as_deref()
            .and_then(|id| voices.iter().find(|v| v.id == id))
            .or_else(|| voices.first())
            .ok_or_else(|| {
                AppError::Invalid(format!("Google has no {} voice for Yappa yet.", pack.name))
            })?;
        let (locale, _, _) = parse_name(&voice.id).expect("listed voices parse");
        let body = serde_json::json!({
            "input": { "text": text },
            "voice": { "languageCode": locale, "name": voice.id },
            "audioConfig": {
                "audioEncoding": "LINEAR16",
                "sampleRateHertz": SAMPLE_RATE,
                "speakingRate": opts.speed.clamp(0.25, 2.0),
            },
        });
        let resp = self
            .client
            .post(format!("{}/v1/text:synthesize", self.base_url))
            .header("X-Goog-Api-Key", self.key().await?)
            .json(&body)
            .send()
            .await
            .map_err(transport_err)?;
        let resp: SynthesizeResponse = check(resp).await?.json().await.map_err(transport_err)?;
        let wav = base64::engine::general_purpose::STANDARD
            .decode(resp.audio_content)
            .map_err(|e| tts_err(format!("unreadable audio from Google: {e}")))?;
        decode_wav(&wav)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tutor::language::{ENGLISH, GERMAN, ITALIAN, PORTUGUESE_BR, SPANISH};

    fn list(names: &[&str]) -> VoiceList {
        VoiceList {
            voices: names
                .iter()
                .map(|n| GoogleVoice {
                    name: n.to_string(),
                    language_codes: vec![parse_name(n).map(|p| p.0).unwrap_or("xx").to_string()],
                })
                .collect(),
        }
    }

    #[test]
    fn languages_cover_every_pack() {
        let tts = GoogleTts::new(KeySource::Fixed("k".into())).unwrap();
        let codes: Vec<&str> = language::SUPPORTED.iter().map(|p| p.code).collect();
        assert_eq!(tts.languages(), codes.as_slice());
    }

    #[test]
    fn parses_voice_names() {
        assert_eq!(
            parse_name("pt-BR-Chirp3-HD-Achernar"),
            Some(("pt-BR", 0, "Achernar"))
        );
        assert_eq!(parse_name("es-US-Neural2-A"), Some(("es-US", 1, "A")));
        assert_eq!(parse_name("it-IT-Wavenet-B"), Some(("it-IT", 2, "B")));
        assert_eq!(parse_name("en-US-Studio-O"), None);
        assert_eq!(parse_name("en-US-Polyglot-1"), None);
    }

    #[test]
    fn orders_voices_by_variety_then_family() {
        let voices = pick_voices(
            list(&[
                "es-ES-Chirp3-HD-Kore",
                "es-US-Standard-A",
                "es-US-Chirp3-HD-Puck",
                "es-US-Chirp3-HD-Aoede",
                "es-US-Studio-B",
                "fr-FR-Chirp3-HD-Kore",
            ]),
            &SPANISH,
        );
        let ids: Vec<&str> = voices.iter().map(|v| v.id.as_str()).collect();
        // es-US before es-ES (Latin American first), Chirp 3 HD before
        // Standard, names in order; Studio and French are dropped.
        assert_eq!(
            ids,
            [
                "es-US-Chirp3-HD-Aoede",
                "es-US-Chirp3-HD-Puck",
                "es-US-Standard-A",
                "es-ES-Chirp3-HD-Kore",
            ]
        );
        assert_eq!(voices[0].name, "Aoede · Chirp 3 HD · es-US");
    }

    #[test]
    fn keeps_only_the_packs_locales() {
        let all = ["pt-PT-Wavenet-A", "pt-BR-Chirp3-HD-Leda", "it-IT-Neural2-A"];
        let pt = pick_voices(list(&all), &PORTUGUESE_BR);
        assert_eq!(pt.len(), 1);
        assert_eq!(pt[0].id, "pt-BR-Chirp3-HD-Leda");
        assert_eq!(pick_voices(list(&all), &ITALIAN)[0].id, "it-IT-Neural2-A");
        assert!(pick_voices(list(&all), &ENGLISH).is_empty());
    }

    #[test]
    fn clips_on_a_character_boundary() {
        assert_eq!(clip_bytes("olá", 3), "ol");
        assert_eq!(clip_bytes("olá", 4), "olá");
        assert_eq!(clip_bytes("hi", 10), "hi");
    }

    #[test]
    fn decodes_wav() {
        let mut buf = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::new(&mut buf, spec).unwrap();
        for s in [0i16, 16_384, -32_768] {
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        let clip = decode_wav(buf.get_ref()).unwrap();
        assert_eq!(clip.sample_rate, SAMPLE_RATE);
        assert_eq!(clip.samples, [0.0, 0.5, -1.0]);
    }

    #[test]
    fn explains_api_errors() {
        let bad_key = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#;
        let e = api_error(400, bad_key);
        assert_eq!(e.kind(), "invalid");
        assert!(e.to_string().contains("rejected the API key"), "{e}");

        let disabled = r#"{"error":{"code":403,"message":"Cloud Text-to-Speech API has not been used in project 123 before or it is disabled.","status":"PERMISSION_DENIED"}}"#;
        assert!(
            api_error(403, disabled)
                .to_string()
                .contains("isn't enabled")
        );

        let quota =
            r#"{"error":{"code":429,"message":"Quota exceeded","status":"RESOURCE_EXHAUSTED"}}"#;
        assert!(api_error(429, quota).to_string().contains("quota"));

        assert!(
            api_error(500, "oops")
                .to_string()
                .contains("HTTP 500: oops")
        );
    }

    /// Lists voices and speaks one sentence per language with a real key,
    /// from `YAPPA_GOOGLE_TTS_KEY` or else the one saved in Settings (macOS
    /// may ask to let the test binary read the keychain):
    /// `cargo test live_google_tts -- --ignored --nocapture`
    /// With `YAPPA_WHISPER_MODEL` set too, it transcribes each clip back.
    #[tokio::test]
    #[ignore]
    async fn live_google_tts() {
        let key = match std::env::var("YAPPA_GOOGLE_TTS_KEY") {
            Ok(k) => KeySource::Fixed(k),
            Err(_) => KeySource::Keychain,
        };
        let tts = GoogleTts::new(key).unwrap();
        let t = std::time::Instant::now();
        tts.key().await.unwrap();
        println!("key read in {} ms", t.elapsed().as_millis());
        let stt = std::env::var("YAPPA_WHISPER_MODEL")
            .ok()
            .map(|m| crate::stt::whisper::WhisperStt::from_path(std::path::PathBuf::from(m)));
        for (pack, text) in [
            (
                ENGLISH,
                "Hi! How was your weekend? Did you do anything fun?",
            ),
            (SPANISH, "Hola, ¿cómo estás? ¿Qué hiciste el fin de semana?"),
            (
                PORTUGUESE_BR,
                "Oi, tudo bem? O que você fez no fim de semana?",
            ),
            (
                ITALIAN,
                "Ciao, come stai? Che cosa hai fatto nel fine settimana?",
            ),
            (
                GERMAN,
                "Hallo, wie geht's? Was hast du am Wochenende gemacht?",
            ),
        ] {
            let t = std::time::Instant::now();
            println!("{}: listing voices…", pack.code);
            let voices = tts.voices(pack.code).await.unwrap();
            println!("{}: voices in {} ms", pack.code, t.elapsed().as_millis());
            assert!(!voices.is_empty(), "{}: no voices", pack.code);
            let opts = TtsOptions {
                lang: pack.code.into(),
                ..TtsOptions::default()
            };
            let start = std::time::Instant::now();
            let clip = tts.synthesize(text, &opts).await.unwrap();
            println!(
                "{}: {} voices, default {}, {} ms audio in {} ms",
                pack.code,
                voices.len(),
                voices[0].name,
                clip.duration_ms(),
                start.elapsed().as_millis()
            );
            assert!(clip.duration_ms() > 1_000);
            if let Some(stt) = &stt {
                use crate::stt::SttEngine;
                let audio =
                    crate::audio::resample::resample_mono(&clip.samples, clip.sample_rate, 16_000)
                        .unwrap();
                let t = stt
                    .transcribe(audio, pack.whisper_lang, "test")
                    .await
                    .unwrap();
                println!("  heard ({:.2}): {}", t.avg_confidence, t.text.trim());
            }
        }
    }
}
