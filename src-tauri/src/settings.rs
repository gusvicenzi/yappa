//! Typed app settings, stored in the `settings` table as one JSON row per
//! section (`key = "llm"`, `value_json = {...}`).
//!
//! Every struct uses `#[serde(default)]`: a missing field (e.g. one added in a
//! later version) is filled from `Default` instead of failing to load, similar
//! to `{ ...defaults, ...stored }` in TS.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::db;
use crate::engines::EngineIds;
use crate::error::AppResult;
use crate::hardware::PresetId;
use crate::tutor::patterns::PatternRule;
use crate::tutor::prompt::ExplanationLanguage;
use crate::vad::VadSettings;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub engines: EngineIds,
    pub llm: LlmSettings,
    pub stt: SttSettings,
    pub tts: TtsSettings,
    /// When a recurring mistake counts as improving/mastered (no UI yet).
    pub patterns: PatternRule,
    /// Voice activity detection thresholds (M5).
    pub vad: VadSettings,
    /// First-run wizard (M5.4).
    pub setup: SetupSettings,
    pub audio: AudioSettings,
    /// Correction analysis and summaries (M6.8).
    pub analysis: AnalysisSettings,
    pub tutor: TutorSettings,
    /// The interface itself (M15).
    pub ui: UiSettings,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UiSettings {
    /// The interface language; `System` follows the computer's.
    pub language: UiLanguagePref,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiLanguagePref {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "pt-BR")]
    PortugueseBr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TutorSettings {
    /// How varied the tutor's replies are, 1 (predictable) to 5 (creative).
    pub creativity: u8,
}

impl Default for TutorSettings {
    fn default() -> Self {
        Self { creativity: 3 }
    }
}

impl TutorSettings {
    /// The LLM temperature for `creativity`. The range is kept narrow: lower
    /// gets repetitive, higher drifts off level or off language on small
    /// local models. Out-of-range values are clamped.
    pub fn temperature(&self) -> f32 {
        const BY_LEVEL: [f32; 5] = [0.5, 0.6, 0.7, 0.82, 0.95];
        BY_LEVEL[usize::from(self.creativity.clamp(1, 5) - 1)]
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AnalysisSettings {
    /// Language of correction explanations and session summaries.
    pub explanation_language: ExplanationLanguage,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AudioSettings {
    /// Microphone (`audio::devices::InputDevice::id`). `None` = system default.
    pub input_device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SetupSettings {
    /// The wizard was finished or skipped; don't show it again.
    pub completed: bool,
    /// The hardware preset the learner chose, if any.
    pub preset: Option<PresetId>,
    /// The tutorial was finished or skipped; don't open it by itself again.
    pub tutorial_seen: bool,
}

impl Default for EngineIds {
    fn default() -> Self {
        Self {
            llm: "ollama".into(),
            stt: "whisper".into(),
            tts: "ollama".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LlmSettings {
    /// Chosen in the model picker (M1). `None` until the user picks one.
    pub model: Option<String>,
    /// Base URL of the Ollama server, for the tutor and for Phonon voices.
    /// Saved through `llm::ollama::normalize_url`.
    pub ollama_url: String,
}

impl Default for LlmSettings {
    fn default() -> Self {
        Self {
            model: None,
            ollama_url: crate::llm::ollama::DEFAULT_URL.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SttSettings {
    /// Default Whisper model id from the model catalog (`models::registry`).
    /// Used for every language it handles that has no pick of its own.
    pub whisper_model: String,
    /// The learner's model per target language (`"es" -> "whisper-small"`).
    /// See `stt::resolve_model` for the full order.
    ///
    /// Rust note: `BTreeMap` is a sorted map, so the saved JSON keeps a
    /// stable key order (a `HashMap` would shuffle it on every save).
    pub model_by_lang: BTreeMap<String, String>,
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            whisper_model: "whisper-base.en".into(),
            model_by_lang: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TtsSettings {
    /// Ollama speech model (Phonon). Only the default `phonon` tag
    /// (31M English, Apache-2.0) is used: the 40M tags are non-commercial.
    pub ollama_model: String,
    /// Engine per language (`tts::router`); unset = the pack's `preferred_tts`.
    pub engine_by_lang: BTreeMap<String, String>,
    /// Voice per language; unset = the engine's default voice.
    pub voice_by_lang: BTreeMap<String, String>,
    /// Pre-M6.6 single voice (always an English Phonon voice). `load` moves
    /// it to `voice_by_lang["en"]`; it is read but never written back.
    #[serde(skip_serializing)]
    pub voice: Option<String>,
    /// Only applied when the engine reports `capabilities().speed`.
    pub speed: f32,
    pub auto_speak: bool,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            ollama_model: crate::tts::ollama::DEFAULT_MODEL.into(),
            engine_by_lang: BTreeMap::new(),
            voice_by_lang: BTreeMap::new(),
            voice: None,
            speed: 1.0,
            auto_speak: true,
        }
    }
}

/// Load settings. Missing rows use defaults; an unreadable row is logged and
/// replaced by defaults so a bad value can never brick the app.
pub async fn load(pool: &SqlitePool) -> AppResult<Settings> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value_json FROM settings")
        .fetch_all(pool)
        .await?;

    let mut s = Settings::default();
    for (key, json) in rows {
        let result = match key.as_str() {
            "engines" => serde_json::from_str(&json).map(|v| s.engines = v),
            "llm" => serde_json::from_str(&json).map(|v| s.llm = v),
            "stt" => serde_json::from_str(&json).map(|v| s.stt = v),
            "tts" => serde_json::from_str(&json).map(|v| s.tts = v),
            "patterns" => serde_json::from_str(&json).map(|v| s.patterns = v),
            "vad" => serde_json::from_str(&json).map(|v| s.vad = v),
            "setup" => serde_json::from_str(&json).map(|v| s.setup = v),
            "audio" => serde_json::from_str(&json).map(|v| s.audio = v),
            "analysis" => serde_json::from_str(&json).map(|v| s.analysis = v),
            "tutor" => serde_json::from_str(&json).map(|v| s.tutor = v),
            "ui" => serde_json::from_str(&json).map(|v| s.ui = v),
            _ => Ok(()), // unknown key from a newer/older version: ignore
        };
        if let Err(e) = result {
            tracing::warn!(%key, error = %e, "ignoring unreadable settings row");
        }
    }
    upgrade_placeholder_engines(&mut s.engines);
    if crate::models::registry::find(&s.stt.whisper_model).is_none() {
        // e.g. "base.en" from before model ids came from the catalog.
        tracing::debug!(stored = %s.stt.whisper_model, "unknown whisper model, using default");
        s.stt.whisper_model = SttSettings::default().whisper_model;
    }
    s.stt
        .model_by_lang
        .retain(|_, id| crate::models::registry::find(id).is_some());
    if let Some(voice) = s.tts.voice.take() {
        s.tts.voice_by_lang.entry("en".into()).or_insert(voice);
    }
    Ok(s)
}

/// Early builds saved "stub" placeholders as engine ids (they were the
/// defaults before the real engines existed). There is no UI to pick a stub,
/// so a stored "stub" always means "the default at that time": upgrade it.
fn upgrade_placeholder_engines(ids: &mut EngineIds) {
    let defaults = EngineIds::default();
    for (id, default) in [
        (&mut ids.llm, defaults.llm),
        (&mut ids.stt, defaults.stt),
        (&mut ids.tts, defaults.tts),
    ] {
        if id == "stub" && default != "stub" {
            tracing::debug!(to = %default, "upgrading placeholder engine id");
            *id = default;
        }
    }
}

/// Save all sections in one transaction (all-or-nothing).
pub async fn save(pool: &SqlitePool, s: &Settings) -> AppResult<()> {
    let sections = [
        ("engines", serde_json::to_string(&s.engines)?),
        ("llm", serde_json::to_string(&s.llm)?),
        ("stt", serde_json::to_string(&s.stt)?),
        ("tts", serde_json::to_string(&s.tts)?),
        ("patterns", serde_json::to_string(&s.patterns)?),
        ("vad", serde_json::to_string(&s.vad)?),
        ("setup", serde_json::to_string(&s.setup)?),
        ("audio", serde_json::to_string(&s.audio)?),
        ("analysis", serde_json::to_string(&s.analysis)?),
        ("tutor", serde_json::to_string(&s.tutor)?),
        ("ui", serde_json::to_string(&s.ui)?),
    ];
    let now = db::now();
    let mut tx = pool.begin().await?;
    for (key, json) in sections {
        sqlx::query(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?, ?, ?) \
             ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json, \
             updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(json)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn empty_db_gives_defaults() {
        let pool = db::connect_in_memory().await.unwrap();
        assert_eq!(load(&pool).await.unwrap(), Settings::default());
    }

    #[tokio::test]
    async fn save_then_load_roundtrips() {
        let pool = db::connect_in_memory().await.unwrap();
        let mut s = Settings::default();
        s.llm.model = Some("ornith:9b".into());
        s.tts.auto_speak = false;
        s.setup.completed = true;
        s.setup.preset = Some(PresetId::Balanced);
        s.setup.tutorial_seen = true;
        s.audio.input_device = Some("coreaudio:BuiltInMicrophoneDevice".into());
        s.stt
            .model_by_lang
            .insert("es".into(), "whisper-small".into());
        s.tts.engine_by_lang.insert("es".into(), "system".into());
        s.analysis.explanation_language = ExplanationLanguage::Native;
        s.tts.voice_by_lang.insert("es".into(), "Paulina".into());
        s.tutor.creativity = 5;
        s.ui.language = UiLanguagePref::PortugueseBr;
        save(&pool, &s).await.unwrap();
        save(&pool, &s).await.unwrap(); // upsert, not duplicate
        assert_eq!(load(&pool).await.unwrap(), s);
    }

    #[tokio::test]
    async fn interface_language_is_stored_as_its_code() {
        let pool = db::connect_in_memory().await.unwrap();
        let mut s = Settings::default();
        assert_eq!(
            s.ui.language,
            UiLanguagePref::System,
            "old installs follow the computer"
        );
        s.ui.language = UiLanguagePref::PortugueseBr;
        save(&pool, &s).await.unwrap();
        let (json,): (String,) = sqlx::query_as("SELECT value_json FROM settings WHERE key = 'ui'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(json, r#"{"language":"pt-BR"}"#);
    }

    #[test]
    fn creativity_maps_to_a_safe_temperature_range() {
        let at = |creativity| TutorSettings { creativity }.temperature();
        assert_eq!(
            [at(1), at(2), at(3), at(4), at(5)],
            [0.5, 0.6, 0.7, 0.82, 0.95]
        );
        assert_eq!(TutorSettings::default().temperature(), 0.7);
        assert_eq!((at(0), at(200)), (0.5, 0.95));
    }

    #[tokio::test]
    async fn stored_stub_engines_upgrade_to_real_defaults() {
        let pool = db::connect_in_memory().await.unwrap();
        sqlx::query(
            "INSERT INTO settings VALUES ('engines', '{\"llm\":\"ollama\",\"stt\":\"stub\",\"tts\":\"stub\"}', '')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let s = load(&pool).await.unwrap();
        assert_eq!(s.engines.stt, "whisper");
        assert_eq!(s.engines.tts, EngineIds::default().tts);
    }

    #[tokio::test]
    async fn unknown_whisper_model_falls_back_to_default() {
        let pool = db::connect_in_memory().await.unwrap();
        sqlx::query("INSERT INTO settings VALUES ('stt', '{\"whisperModel\":\"base.en\"}', '')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            load(&pool).await.unwrap().stt.whisper_model,
            "whisper-base.en"
        );
    }

    #[tokio::test]
    async fn unknown_per_language_models_are_dropped() {
        let pool = db::connect_in_memory().await.unwrap();
        sqlx::query(
            "INSERT INTO settings VALUES ('stt', '{\"modelByLang\":{\"es\":\"gone\",\"it\":\"whisper-small\"}}', '')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let s = load(&pool).await.unwrap();
        assert_eq!(s.stt.whisper_model, "whisper-base.en");
        assert_eq!(
            s.stt.model_by_lang.into_iter().collect::<Vec<_>>(),
            [("it".to_string(), "whisper-small".to_string())]
        );
    }

    #[tokio::test]
    async fn the_old_single_voice_becomes_the_english_voice() {
        let pool = db::connect_in_memory().await.unwrap();
        sqlx::query("INSERT INTO settings VALUES ('tts', '{\"voice\":\"zoey\"}', '')")
            .execute(&pool)
            .await
            .unwrap();
        let s = load(&pool).await.unwrap();
        assert_eq!(s.tts.voice, None);
        assert_eq!(
            s.tts.voice_by_lang.get("en").map(String::as_str),
            Some("zoey")
        );
        // Saved without the old field, so it can't come back over a new pick.
        save(&pool, &s).await.unwrap();
        let json: String = sqlx::query_scalar("SELECT value_json FROM settings WHERE key = 'tts'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(!json.contains("\"voice\""), "{json}");
    }

    #[tokio::test]
    async fn partial_and_bad_rows_fall_back_to_defaults() {
        let pool = db::connect_in_memory().await.unwrap();
        sqlx::query(
            "INSERT INTO settings VALUES ('llm', '{\"model\":\"x\"}', ''), ('tts', 'not json', '')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let s = load(&pool).await.unwrap();
        assert_eq!(s.llm.model.as_deref(), Some("x"));
        assert_eq!(s.llm.ollama_url, LlmSettings::default().ollama_url);
        assert_eq!(s.tts, TtsSettings::default());
    }
}
