//! Builds the active engines from their ids in settings.
//!
//! Rust note: `Arc` ("atomically reference-counted") is a shared, thread-safe
//! pointer. Cloning an `Arc` just bumps a counter, so every task can hold the
//! same engine cheaply, the way many JS variables can reference one object.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::llm::{LlmProvider, stub::StubLlm};
use crate::stt::{SttEngine, stub::StubStt};
use crate::tts::{TtsEngine, stub::StubTts};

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
    pub fn build(ids: &EngineIds) -> AppResult<Self> {
        Ok(Self {
            llm: build_llm(&ids.llm)?,
            stt: build_stt(&ids.stt)?,
            tts: build_tts(&ids.tts)?,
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

// Real engines are added to these `match`es as they land (ollama in M1,
// whisper in M2, ollama TTS in M3).
fn build_llm(id: &str) -> AppResult<Arc<dyn LlmProvider>> {
    match id {
        "stub" => Ok(Arc::new(StubLlm)),
        other => Err(unknown("LLM provider", other)),
    }
}

fn build_stt(id: &str) -> AppResult<Arc<dyn SttEngine>> {
    match id {
        "stub" => Ok(Arc::new(StubStt)),
        other => Err(unknown("STT engine", other)),
    }
}

fn build_tts(id: &str) -> AppResult<Arc<dyn TtsEngine>> {
    match id {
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

    fn stub_ids() -> EngineIds {
        EngineIds {
            llm: "stub".into(),
            stt: "stub".into(),
            tts: "stub".into(),
        }
    }

    #[test]
    fn builds_stubs_and_reports_ids() {
        let engines = Engines::build(&stub_ids()).unwrap();
        assert_eq!(engines.ids(), stub_ids());
    }

    #[test]
    fn rejects_unknown_ids() {
        let ids = EngineIds {
            llm: "nope".into(),
            ..stub_ids()
        };
        let err = Engines::build(&ids).err().unwrap();
        assert_eq!(err.kind(), "invalid");
    }
}
