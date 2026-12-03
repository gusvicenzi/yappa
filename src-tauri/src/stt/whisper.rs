//! Embedded whisper.cpp via `whisper-rs` (Metal on Apple Silicon).
//!
//! The model is chosen per call (`stt::resolve_model` picks it per
//! language) and loaded lazily. Only **one** model is kept in memory: asking
//! for another one drops the loaded model before loading the new one, so
//! switching between a Spanish and an English conversation costs a reload
//! (a second or two) but RAM stays flat.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use super::{SttEngine, Transcript, Word};
use crate::error::{AppError, AppResult};
use crate::models::{self, registry};

pub const ID: &str = "whisper";

struct Loaded {
    model_id: String,
    ctx: Arc<WhisperContext>,
}

pub struct WhisperStt {
    data_dir: PathBuf,
    /// Tests: load this file whatever model is asked for.
    path_override: Option<PathBuf>,
    /// The loaded model, if any. `Mutex<Option<..>>` = "load once, then
    /// share"; the `Arc` lets a running transcription keep using its model
    /// even if the slot is swapped meanwhile.
    loaded: Mutex<Option<Loaded>>,
}

impl WhisperStt {
    /// `data_dir` is where downloaded models live. Model files don't have to
    /// exist yet; `transcribe` reports a friendly error if one is missing.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            path_override: None,
            loaded: Mutex::new(None),
        }
    }

    #[cfg(test)]
    pub(crate) fn from_path(path: PathBuf) -> Self {
        Self {
            data_dir: PathBuf::new(),
            path_override: Some(path),
            loaded: Mutex::new(None),
        }
    }

    fn model_path(&self, model_id: &str) -> Option<PathBuf> {
        self.path_override
            .clone()
            .or_else(|| registry::find(model_id).map(|e| models::model_path(&self.data_dir, e)))
    }

    fn context(&self, model_id: &str) -> AppResult<Arc<WhisperContext>> {
        let mut slot = self.loaded.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(loaded) = slot.as_ref().filter(|l| l.model_id == model_id) {
            return Ok(loaded.ctx.clone());
        }
        let path = self
            .model_path(model_id)
            .filter(|p| p.is_file())
            .ok_or_else(|| {
                let name = registry::find(model_id).map_or(model_id, |e| e.name);
                AppError::Invalid(format!(
                    "The speech model '{name}' isn't downloaded yet. Download it in Settings."
                ))
            })?;
        // Free the old model first, so two never sit in memory together.
        if let Some(old) = slot.take() {
            tracing::info!(from = %old.model_id, to = %model_id, "switching whisper model");
        }
        let started = std::time::Instant::now();
        let mut params = WhisperContextParameters::default();
        params.use_gpu(true);
        let ctx = WhisperContext::new_with_params(&path, params)
            .map_err(|e| stt_err(format!("could not load the speech model: {e}")))?;
        tracing::info!(
            model = %model_id,
            ms = started.elapsed().as_millis() as u64,
            "whisper model loaded"
        );
        let ctx = Arc::new(ctx);
        *slot = Some(Loaded {
            model_id: model_id.to_string(),
            ctx: ctx.clone(),
        });
        Ok(ctx)
    }
}

#[async_trait]
impl SttEngine for WhisperStt {
    /// Drop the model while the process is still running normally. If it were
    /// still loaded at exit, ggml's Metal cleanup (a C++ static destructor)
    /// would find live GPU buffers and abort, and macOS reports a crash.
    fn unload(&self) {
        self.loaded.lock().unwrap_or_else(|p| p.into_inner()).take();
    }

    fn id(&self) -> &'static str {
        ID
    }

    async fn transcribe(
        &self,
        pcm_16k_mono: Vec<f32>,
        lang: &str,
        model: &str,
    ) -> AppResult<Transcript> {
        // Less than 0.3 s of audio: nothing useful to transcribe.
        if pcm_16k_mono.len() < 4_800 {
            return Ok(Transcript {
                text: String::new(),
                words: vec![],
                avg_confidence: 0.0,
            });
        }
        let ctx = self.context(model)?;
        let lang = lang.to_string();
        // whisper is CPU/GPU-bound and blocking: run it off the async runtime.
        tokio::task::spawn_blocking(move || run(&ctx, &pcm_16k_mono, &lang))
            .await
            .map_err(|e| stt_err(format!("transcription task failed: {e}")))?
    }
}

/// One decoded (non-special) token.
#[derive(Debug, Clone, PartialEq)]
struct RawToken {
    text: String,
    /// Centiseconds (whisper's timestamp unit).
    t0: i64,
    t1: i64,
    p: f32,
}

fn run(ctx: &WhisperContext, audio: &[f32], lang: &str) -> AppResult<Transcript> {
    let started = std::time::Instant::now();
    let mut state = ctx
        .create_state()
        .map_err(|e| stt_err(format!("could not start transcription: {e}")))?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(lang));
    params.set_n_threads(
        std::thread::available_parallelism()
            .map(|n| n.get().min(8) as i32)
            .unwrap_or(4),
    );
    params.set_token_timestamps(true);
    params.set_no_context(true);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true); // drop non-speech tokens like "[music]"
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);

    state
        .full(params, audio)
        .map_err(|e| stt_err(format!("transcription failed: {e}")))?;

    let eot = ctx.token_eot();
    let mut tokens = Vec::new();
    let mut text = String::new();
    for segment in state.as_iter() {
        if let Ok(s) = segment.to_str_lossy() {
            text.push_str(&s);
        }
        for i in 0..segment.n_tokens() {
            let Some(token) = segment.get_token(i) else {
                continue;
            };
            // Ids at/after end-of-text are special tokens ([_BEG_], timestamps...).
            if token.token_id() >= eot {
                continue;
            }
            let data = token.token_data();
            tokens.push(RawToken {
                text: token
                    .to_str_lossy()
                    .map(|s| s.into_owned())
                    .unwrap_or_default(),
                t0: data.t0,
                t1: data.t1,
                p: data.p,
            });
        }
    }

    let words = merge_tokens(&tokens);
    let avg_confidence = if words.is_empty() {
        0.0
    } else {
        words.iter().map(|w| w.confidence).sum::<f32>() / words.len() as f32
    };
    tracing::debug!(
        ms = started.elapsed().as_millis() as u64,
        audio_ms = audio.len() as u64 * 1000 / 16_000,
        words = words.len(),
        "transcribed"
    );
    Ok(Transcript {
        text: text.trim().to_string(),
        words,
        avg_confidence,
    })
}

/// Group sub-word tokens into words. A token starting with a space begins a
/// new word; punctuation-only tokens stick to the previous word. A word's
/// confidence is the mean probability of its tokens.
fn merge_tokens(tokens: &[RawToken]) -> Vec<Word> {
    struct Acc {
        text: String,
        t0: i64,
        t1: i64,
        p_sum: f32,
        n: u32,
    }
    let mut words: Vec<Acc> = Vec::new();
    for t in tokens {
        if t.text.trim().is_empty() {
            continue;
        }
        let starts_word = t.text.starts_with(' ');
        let is_punct = t.text.trim().chars().all(|c| c.is_ascii_punctuation());
        match words.last_mut() {
            Some(w) if !starts_word || is_punct => {
                w.text.push_str(t.text.trim_start());
                w.t1 = w.t1.max(t.t1);
                if !is_punct {
                    w.p_sum += t.p;
                    w.n += 1;
                }
            }
            _ => words.push(Acc {
                text: t.text.trim().to_string(),
                t0: t.t0,
                t1: t.t1,
                p_sum: t.p,
                n: 1,
            }),
        }
    }
    words
        .into_iter()
        .map(|w| Word {
            text: w.text,
            start_ms: (w.t0.max(0) * 10) as u32,
            end_ms: (w.t1.max(0) * 10) as u32,
            confidence: (w.p_sum / w.n.max(1) as f32).clamp(0.0, 1.0),
        })
        .collect()
}

fn stt_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: ID.into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(text: &str, t0: i64, t1: i64, p: f32) -> RawToken {
        RawToken {
            text: text.into(),
            t0,
            t1,
            p,
        }
    }

    #[test]
    fn merges_subwords_and_attaches_punctuation() {
        let words = merge_tokens(&[
            tok(" And", 0, 30, 0.9),
            tok(" so", 30, 50, 0.8),
            tok(" my", 50, 60, 1.0),
            tok(" fellow", 60, 90, 0.6),
            tok(" Amer", 90, 110, 0.5),
            tok("icans", 110, 140, 0.7),
            tok(",", 140, 141, 0.1),
        ]);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["And", "so", "my", "fellow", "Americans,"]);
        let americans = &words[4];
        assert_eq!((americans.start_ms, americans.end_ms), (900, 1410));
        assert!(
            (americans.confidence - 0.6).abs() < 1e-6,
            "punctuation doesn't count"
        );
    }

    #[test]
    fn ignores_blank_tokens() {
        assert!(merge_tokens(&[tok(" ", 0, 1, 0.5), tok("", 1, 2, 0.5)]).is_empty());
    }

    #[tokio::test]
    async fn missing_model_is_a_friendly_error() {
        let stt = WhisperStt::new(Path::new("/nonexistent"));
        let err = stt
            .transcribe(vec![0.0; 16_000], "en", "whisper-base.en")
            .await
            .unwrap_err();
        assert_eq!(err.kind(), "invalid");
        assert!(err.to_string().contains("Whisper base (English)"), "{err}");
        assert!(err.to_string().contains("Download it in Settings"));
    }

    /// Transcribes the JFK sample with a real model:
    /// `YAPPA_WHISPER_MODEL=/path/ggml-tiny.en.bin cargo test live_whisper -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_whisper_jfk() {
        let model = std::env::var("YAPPA_WHISPER_MODEL").expect("set YAPPA_WHISPER_MODEL");
        let wav = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/jfk.wav");
        let samples: Vec<f32> = hound::WavReader::open(wav)
            .unwrap()
            .into_samples::<i16>()
            .map(|s| s.unwrap() as f32 / i16::MAX as f32)
            .collect();
        let stt = WhisperStt::from_path(PathBuf::from(model));
        let t = stt.transcribe(samples, "en", "test").await.unwrap();
        println!("{}\navg confidence {:.2}", t.text, t.avg_confidence);
        for w in &t.words {
            println!(
                "{:>6}-{:<6} {:.2} {}",
                w.start_ms, w.end_ms, w.confidence, w.text
            );
        }
        let lower = t.text.to_lowercase();
        assert!(
            lower.contains("ask not what your country can do for you"),
            "{lower}"
        );
        assert!(t.words.len() >= 20);
        assert!(t.words.windows(2).all(|w| w[0].start_ms <= w[1].start_ms));
    }
}
