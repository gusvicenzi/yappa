//! Builds the active engines from their ids in settings.
//!
//! Rust note: `Arc` ("atomically reference-counted") is a shared, thread-safe
//! pointer. Cloning an `Arc` just bumps a counter, so every task can hold the
//! same engine cheaply, the way many JS variables can reference one object.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::llm::{LlmProvider, ollama::OllamaProvider, stub::StubLlm};
use crate::settings::Settings;
use crate::stt::{SttEngine, stub::StubStt, whisper::WhisperStt};
use crate::tts::{TtsEngine, ollama::OllamaTts, stub::StubTts};

/// Which implementation to use for each engine kind (stored in settings).
/// `Default` lives in `settings.rs`, next to the other setting defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineIds {
    pub llm: String,
    pub stt: String,
    pub tts: String,
}

#[derive(Clone)]
pub struct Engines {
    pub llm: Arc<dyn LlmProvider>,
    pub stt: Arc<dyn SttEngine>,
    pub tts: Arc<dyn TtsEngine>,
}

impl Engines {
    /// `data_dir` is where downloaded models live (used by local engines).
    pub fn build(settings: &Settings, data_dir: &Path) -> AppResult<Self> {
        let ids = &settings.engines;
        Ok(Self {
            llm: build_llm(&ids.llm, settings)?,
            stt: build_stt(&ids.stt, settings, data_dir)?,
            tts: build_tts(&ids.tts, settings)?,
        })
    }

    pub fn ids(&self) -> EngineIds {
        EngineIds {
            llm: self.llm.id().into(),
            stt: self.stt.id().into(),
            tts: self.tts.id().into(),
        }
    }
}

fn build_llm(id: &str, settings: &Settings) -> AppResult<Arc<dyn LlmProvider>> {
    match id {
        "ollama" => Ok(Arc::new(OllamaProvider::new(&settings.llm.ollama_url)?)),
        "stub" => Ok(Arc::new(StubLlm)),
        other => Err(unknown("LLM provider", other)),
    }
}

fn build_stt(id: &str, settings: &Settings, data_dir: &Path) -> AppResult<Arc<dyn SttEngine>> {
    match id {
        "whisper" => Ok(Arc::new(WhisperStt::new(
            data_dir,
            &settings.stt.whisper_model,
        ))),
        "stub" => Ok(Arc::new(StubStt)),
        other => Err(unknown("STT engine", other)),
    }
}

fn build_tts(id: &str, settings: &Settings) -> AppResult<Arc<dyn TtsEngine>> {
    match id {
        "ollama" => Ok(Arc::new(OllamaTts::new(
            &settings.llm.ollama_url,
            &settings.tts.ollama_model,
        )?)),
        "stub" => Ok(Arc::new(StubTts)),
        other => Err(unknown("TTS engine", other)),
    }
}

fn unknown(kind: &str, id: &str) -> AppError {
    AppError::Invalid(format!("unknown {kind} '{id}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_ids(llm: &str, stt: &str, tts: &str) -> Settings {
        Settings {
            engines: EngineIds {
                llm: llm.into(),
                stt: stt.into(),
                tts: tts.into(),
            },
            ..Settings::default()
        }
    }

    #[test]
    fn builds_stubs_and_reports_ids() {
        let s = with_ids("stub", "stub", "stub");
        assert_eq!(
            Engines::build(&s, Path::new("/tmp")).unwrap().ids(),
            s.engines
        );
    }

    #[test]
    fn builds_ollama_llm() {
        let s = with_ids("ollama", "stub", "stub");
        assert_eq!(
            Engines::build(&s, Path::new("/tmp")).unwrap().ids().llm,
            "ollama"
        );
    }

    #[test]
    fn builds_whisper_stt_without_a_downloaded_model() {
        let s = with_ids("stub", "whisper", "stub");
        assert_eq!(
            Engines::build(&s, Path::new("/tmp")).unwrap().ids().stt,
            "whisper"
        );
    }

    #[test]
    fn rejects_unknown_ids() {
        let err = Engines::build(&with_ids("nope", "stub", "stub"), Path::new("/tmp"))
            .err()
            .unwrap();
        assert_eq!(err.kind(), "invalid");
    }
}
