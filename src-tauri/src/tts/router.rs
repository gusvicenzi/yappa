//! Picks the TTS engine for each language (M6.6).
//!
//! A language uses `tts.engineByLang[lang]` if the learner picked one, and
//! otherwise its pack's `preferred_tts`. The engine must be available here
//! and speak the language; if not, the reply stays text-only and the learner
//! gets a clear reason. When `engines.tts` is "stub" (offline tests and dev)
//! every language uses the stub.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{TtsEngine, TtsOptions};
use crate::error::{AppError, AppResult};
use crate::settings::TtsSettings;
use crate::tutor::language::LanguagePack;

pub struct TtsRouter {
    /// Engines available on this machine.
    engines: Vec<Arc<dyn TtsEngine>>,
    engine_by_lang: BTreeMap<String, String>,
    /// Set in stub mode: every language uses this engine.
    only: Option<Arc<dyn TtsEngine>>,
}

impl TtsRouter {
    pub fn new(engines: Vec<Arc<dyn TtsEngine>>, engine_by_lang: BTreeMap<String, String>) -> Self {
        Self {
            engines,
            engine_by_lang,
            only: None,
        }
    }

    /// Every language goes to `engine`, whatever the settings say.
    pub fn only(engine: Arc<dyn TtsEngine>) -> Self {
        Self {
            engines: vec![engine.clone()],
            engine_by_lang: BTreeMap::new(),
            only: Some(engine),
        }
    }

    /// The engine id `pack` should use (it may not be available).
    pub fn engine_id(&self, pack: &LanguagePack) -> String {
        match &self.only {
            Some(engine) => engine.id().to_string(),
            None => self
                .engine_by_lang
                .get(pack.code)
                .cloned()
                .unwrap_or_else(|| pack.preferred_tts.to_string()),
        }
    }

    /// The engine that speaks `pack`, or why there is none.
    pub fn engine_for(&self, pack: &LanguagePack) -> AppResult<Arc<dyn TtsEngine>> {
        let id = self.engine_id(pack);
        let engine =
            self.engines.iter().find(|e| e.id() == id).ok_or_else(|| {
                no_voice(pack, &format!("the \"{id}\" voice engine isn't available"))
            })?;
        if !engine.speaks(pack.code) {
            return Err(no_voice(
                pack,
                &format!("{} only speaks other languages", engine.name()),
            ));
        }
        Ok(engine.clone())
    }

    /// Engines that can speak `pack`, for the Settings picker.
    pub fn engines_for(&self, pack: &LanguagePack) -> Vec<Arc<dyn TtsEngine>> {
        self.engines
            .iter()
            .filter(|e| e.speaks(pack.code))
            .cloned()
            .collect()
    }
}

fn no_voice(pack: &LanguagePack, why: &str) -> AppError {
    AppError::Invalid(format!(
        "No voice for {} yet: {why}. Replies are shown as text.",
        pack.name
    ))
}

/// Synthesis options for `pack` on `engine`: the learner's voice for that
/// language, and their speed when the engine supports it.
pub fn options(tts: &TtsSettings, pack: &LanguagePack, engine: &dyn TtsEngine) -> TtsOptions {
    TtsOptions {
        lang: pack.code.to_string(),
        voice: tts.voice_by_lang.get(pack.code).cloned(),
        speed: if engine.capabilities().speed {
            tts.speed
        } else {
            1.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tts::ollama::OllamaTts;
    use crate::tts::stub::StubTts;
    use crate::tutor::language::{ENGLISH, ITALIAN, SPANISH};

    fn router(by_lang: &[(&str, &str)]) -> TtsRouter {
        let ollama = OllamaTts::new("http://127.0.0.1:11434", "phonon").unwrap();
        TtsRouter::new(
            vec![Arc::new(ollama)],
            by_lang
                .iter()
                .map(|(l, e)| (l.to_string(), e.to_string()))
                .collect(),
        )
    }

    #[test]
    fn english_goes_to_ollama() {
        let r = router(&[]);
        assert_eq!(r.engine_for(&ENGLISH).unwrap().id(), "ollama");
        assert_eq!(r.engines_for(&ENGLISH).len(), 1);
    }

    #[test]
    fn a_language_without_an_engine_is_a_clear_error() {
        let err = router(&[]).engine_for(&ITALIAN).err().unwrap();
        assert_eq!(err.kind(), "invalid");
        let msg = err.to_string();
        assert!(msg.contains("No voice for Italian"), "{msg}");
        assert!(msg.contains("\"system\""), "{msg}");
        assert!(router(&[]).engines_for(&ITALIAN).is_empty());
    }

    #[test]
    fn spanish_can_pick_phonon() {
        let r = router(&[("es", "ollama")]);
        assert_eq!(r.engine_for(&SPANISH).unwrap().id(), "ollama");
        assert_eq!(r.engines_for(&SPANISH).len(), 1);
        // Not picked: the pack still prefers the system voices.
        assert_eq!(router(&[]).engine_id(&SPANISH), "system");
    }

    #[test]
    fn an_engine_that_cant_speak_the_language_is_refused() {
        let err = router(&[("it", "ollama")])
            .engine_for(&ITALIAN)
            .err()
            .unwrap();
        assert!(err.to_string().contains("Phonon"), "{err}");
    }

    #[test]
    fn the_learners_pick_beats_the_packs_preference() {
        let r = router(&[("en", "system")]);
        assert_eq!(r.engine_id(&ENGLISH), "system");
        assert!(r.engine_for(&ENGLISH).is_err(), "not available yet");
    }

    #[test]
    fn stub_mode_speaks_every_language() {
        let r = TtsRouter::only(Arc::new(StubTts));
        assert_eq!(r.engine_for(&SPANISH).unwrap().id(), "stub");
        assert_eq!(r.engine_id(&ENGLISH), "stub");
    }

    #[test]
    fn options_use_the_languages_voice_and_ignore_unsupported_speed() {
        let mut tts = TtsSettings {
            speed: 1.3,
            ..TtsSettings::default()
        };
        tts.voice_by_lang.insert("es".into(), "paulina".into());
        let opts = options(&tts, &SPANISH, &StubTts);
        assert_eq!(opts.lang, "es");
        assert_eq!(opts.voice.as_deref(), Some("paulina"));
        assert_eq!(opts.speed, 1.0, "the stub has no speed control");
        assert_eq!(options(&tts, &ENGLISH, &StubTts).voice, None);
    }
}
