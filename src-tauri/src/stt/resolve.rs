//! Which Whisper model transcribes a given language (M6.5).
//!
//! Order:
//! 1. the learner's pick for this language (`stt.modelByLang`),
//! 2. the global `stt.whisperModel`, if it handles the language,
//! 3. the preset's multilingual model if it's installed, else any installed
//!    multilingual model (no download needed), else the preset's model (the
//!    learner is told to download it).
//!
//! A pick that can't handle the language (an English-only ".en" model for
//! Spanish) or isn't in the catalog is skipped, never used.

use std::collections::HashSet;

use serde::Serialize;

use crate::hardware::{self, PresetId};
use crate::models::registry::{self, CatalogEntry, ModelKind};
use crate::settings::Settings;
use crate::tutor::language::LanguagePack;

/// Where the resolved model came from, so the UI can say "Automatic".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelSource {
    /// `stt.modelByLang[lang]`.
    Language,
    /// `stt.whisperModel`.
    Global,
    /// The preset's multilingual model.
    Preset,
    /// Another installed multilingual model.
    Installed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedModel {
    pub model_id: &'static str,
    pub name: &'static str,
    pub source: ModelSource,
    pub installed: bool,
}

/// Preset used when the learner skipped the wizard.
const FALLBACK_PRESET: PresetId = PresetId::Balanced;

/// `installed`: ids of the downloaded models (`models::installed_ids`).
pub fn resolve_model(
    settings: &Settings,
    pack: &LanguagePack,
    installed: &HashSet<String>,
) -> ResolvedModel {
    let usable = |id: &str| -> Option<&'static CatalogEntry> {
        registry::find(id).filter(|e| e.kind == ModelKind::Stt && e.supports(pack.whisper_lang))
    };
    let resolved = |entry: &'static CatalogEntry, source| ResolvedModel {
        model_id: entry.id,
        name: entry.name,
        source,
        installed: installed.contains(entry.id),
    };

    if let Some(entry) = settings
        .stt
        .model_by_lang
        .get(pack.code)
        .and_then(|id| usable(id))
    {
        return resolved(entry, ModelSource::Language);
    }
    if let Some(entry) = usable(&settings.stt.whisper_model) {
        return resolved(entry, ModelSource::Global);
    }

    let preset = hardware::preset(settings.setup.preset.unwrap_or(FALLBACK_PRESET));
    // The preset ids are checked against the catalog by a hardware test.
    let preset_entry = usable(preset.whisper_multilingual)
        .expect("a preset's multilingual model is in the catalog and handles every language");
    if installed.contains(preset_entry.id) {
        return resolved(preset_entry, ModelSource::Preset);
    }
    // Most accurate first: the catalog lists each family small to large.
    let other = registry::CATALOG
        .iter()
        .rev()
        .filter(|e| installed.contains(e.id))
        .find_map(|e| usable(e.id));
    match other {
        Some(entry) => resolved(entry, ModelSource::Installed),
        None => resolved(preset_entry, ModelSource::Preset),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tutor::language::ENGLISH;

    /// A non-English pack for tests until Spanish ships (M6.8).
    const SPANISH: LanguagePack = LanguagePack {
        code: "es",
        whisper_lang: "es",
        ..ENGLISH
    };

    fn installed(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn settings(global: &str, by_lang: &[(&str, &str)], preset: Option<PresetId>) -> Settings {
        let mut s = Settings::default();
        s.stt.whisper_model = global.into();
        s.stt.model_by_lang = by_lang
            .iter()
            .map(|(l, m)| (l.to_string(), m.to_string()))
            .collect();
        s.setup.preset = preset;
        s
    }

    #[test]
    fn the_languages_own_pick_comes_first() {
        let s = settings("whisper-base", &[("es", "whisper-small")], None);
        let r = resolve_model(&s, &SPANISH, &installed(&["whisper-small"]));
        assert_eq!(r.model_id, "whisper-small");
        assert_eq!(r.source, ModelSource::Language);
        assert!(r.installed);
    }

    #[test]
    fn a_pick_for_another_language_is_ignored() {
        let s = settings("whisper-base.en", &[("es", "whisper-small")], None);
        let r = resolve_model(&s, &ENGLISH, &installed(&[]));
        assert_eq!(r.model_id, "whisper-base.en");
        assert_eq!(r.source, ModelSource::Global);
        assert!(!r.installed);
    }

    #[test]
    fn then_the_global_model_if_it_handles_the_language() {
        let s = settings("whisper-small", &[], None);
        let r = resolve_model(&s, &SPANISH, &installed(&[]));
        assert_eq!(r.model_id, "whisper-small");
        assert_eq!(r.source, ModelSource::Global);
    }

    #[test]
    fn an_english_only_pick_is_skipped_for_spanish() {
        let s = settings(
            "whisper-base.en",
            &[("es", "whisper-medium.en")],
            Some(PresetId::Light),
        );
        let r = resolve_model(&s, &SPANISH, &installed(&["whisper-small"]));
        assert_eq!(r.model_id, "whisper-small");
        assert_eq!(r.source, ModelSource::Preset);
    }

    #[test]
    fn unknown_ids_are_skipped() {
        let s = settings("whisper-base.en", &[("en", "no-such-model")], None);
        assert_eq!(
            resolve_model(&s, &ENGLISH, &installed(&[])).source,
            ModelSource::Global
        );
    }

    #[test]
    fn presets_pick_their_multilingual_model() {
        for (preset, want) in [
            (PresetId::Light, "whisper-small"),
            (PresetId::Balanced, "whisper-large-v3-turbo-q5_0"),
            (PresetId::Quality, "whisper-large-v3-turbo-q5_0"),
        ] {
            let s = settings("whisper-base.en", &[], Some(preset));
            let r = resolve_model(&s, &SPANISH, &installed(&[]));
            assert_eq!((r.model_id, r.source), (want, ModelSource::Preset));
            assert!(!r.installed, "the learner is asked to download it");
        }
    }

    #[test]
    fn no_preset_means_balanced() {
        let s = settings("whisper-base.en", &[], None);
        let r = resolve_model(&s, &SPANISH, &installed(&[]));
        assert_eq!(r.model_id, "whisper-large-v3-turbo-q5_0");
    }

    #[test]
    fn an_installed_multilingual_model_beats_downloading_the_presets() {
        let s = settings("whisper-base.en", &[], Some(PresetId::Quality));
        let r = resolve_model(
            &s,
            &SPANISH,
            // An English-only model doesn't count; the largest multilingual wins.
            &installed(&["whisper-medium.en", "whisper-base", "whisper-small"]),
        );
        assert_eq!(
            (r.model_id, r.source),
            ("whisper-small", ModelSource::Installed)
        );
        assert!(r.installed);
    }
}
