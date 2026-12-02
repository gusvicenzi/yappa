//! Hardware check (M5.4): read RAM, chip and cores with `sysinfo`, then
//! recommend one of three presets for the first-run wizard.
//!
//! A preset is a Whisper model plus a size budget for the tutor LLM. We
//! don't name Ollama tags (they change too often); instead we pick the
//! largest *installed* chat model that fits the budget, and otherwise tell
//! the learner what size to pull.

use serde::{Deserialize, Serialize};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use crate::error::{AppError, AppResult};
use crate::llm::ModelInfo;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    /// e.g. "Apple M2 Pro". Empty if the OS doesn't say.
    pub chip: String,
    /// e.g. "arm64".
    pub arch: String,
    pub total_memory_bytes: u64,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    /// Whisper runs on the GPU (Metal) only on Apple Silicon; elsewhere this
    /// build transcribes on the CPU, which is several times slower.
    pub gpu_speech: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PresetId {
    Light,
    Balanced,
    Quality,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: PresetId,
    pub name: &'static str,
    pub description: &'static str,
    /// Whisper model id from `models::registry`: the default (global) pick,
    /// English-only where that's more accurate.
    pub whisper_model: &'static str,
    /// Multilingual Whisper model for languages `whisper_model` can't handle
    /// (see `stt::resolve_model`).
    pub whisper_multilingual: &'static str,
    /// Largest tutor model, in billions of parameters. Bigger models write
    /// better replies but answer more slowly, and a conversation needs quick
    /// turns, so even Quality stays mid-sized.
    pub llm_max_billions: f32,
}

pub const PRESETS: [Preset; 3] = [
    Preset {
        id: PresetId::Light,
        name: "Light",
        description: "Fast on any machine. Simpler tutor replies, and speech recognition can miss strong accents.",
        whisper_model: "whisper-base.en",
        whisper_multilingual: "whisper-small",
        llm_max_billions: 4.5,
    },
    Preset {
        id: PresetId::Balanced,
        name: "Balanced",
        description: "Good replies and accurate speech recognition. Best for most computers with 16 GB of memory.",
        whisper_model: "whisper-small.en",
        whisper_multilingual: "whisper-large-v3-turbo-q5_0",
        llm_max_billions: 9.5,
    },
    Preset {
        id: PresetId::Quality,
        name: "Quality",
        description: "The most natural tutor and the most accurate transcripts. Needs 32 GB of memory or more.",
        whisper_model: "whisper-medium.en",
        whisper_multilingual: "whisper-large-v3-turbo-q5_0",
        llm_max_billions: 14.5,
    },
];

pub fn preset(id: PresetId) -> &'static Preset {
    // PRESETS is ordered like the enum, so this can't go out of bounds.
    &PRESETS[id as usize]
}

const GIB: u64 = 1024 * 1024 * 1024;

/// Read the hardware. Blocking (a few ms of syscalls): call it from
/// `spawn_blocking`.
pub fn detect() -> AppResult<HardwareInfo> {
    let sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::nothing().with_ram())
            .with_cpu(CpuRefreshKind::nothing()),
    )
    .map_err(|e| AppError::Engine {
        engine: "sysinfo".into(),
        message: e.to_string(),
    })?;
    let arch = System::cpu_arch();
    let chip = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_default();
    Ok(HardwareInfo {
        gpu_speech: cfg!(target_os = "macos") && matches!(arch.as_str(), "arm64" | "aarch64"),
        chip,
        arch,
        total_memory_bytes: sys.total_memory(),
        physical_cores: System::physical_core_count().ok(),
        logical_cores: sys.cpus().len(),
    })
}

/// Memory decides the tier (the LLM and Whisper both live in RAM; on Apple
/// Silicon that RAM is also the GPU's). Without GPU speech, or with very few
/// cores, step down one tier so turns stay quick.
pub fn recommend(hw: &HardwareInfo) -> PresetId {
    // GiB, with slack: an "8 GB" machine reports exactly 8 GiB, and some
    // PCs reserve part of it for integrated graphics.
    let tier = match hw.total_memory_bytes {
        m if m < 14 * GIB => PresetId::Light,
        m if m < 30 * GIB => PresetId::Balanced,
        _ => PresetId::Quality,
    };
    let cores = hw.physical_cores.unwrap_or(hw.logical_cores);
    if !hw.gpu_speech || cores < 6 {
        step_down(tier)
    } else {
        tier
    }
}

fn step_down(id: PresetId) -> PresetId {
    match id {
        PresetId::Quality => PresetId::Balanced,
        _ => PresetId::Light,
    }
}

/// Ollama's `parameter_size` ("9B", "8.0B", "595.78M") in billions.
pub fn parse_billions(size: &str) -> Option<f32> {
    let s = size.trim();
    let (num, unit) = s.split_at(s.len().checked_sub(1)?);
    let n: f32 = num.trim().parse().ok()?;
    match unit {
        "B" | "b" => Some(n),
        "M" | "m" => Some(n / 1000.0),
        "K" | "k" => Some(n / 1_000_000.0),
        "T" | "t" => Some(n * 1000.0),
        _ => None,
    }
}

/// The largest installed model that fits the preset's budget. Models with
/// no known size are skipped: we can't tell whether they'd be too slow.
pub fn pick_llm(models: &[ModelInfo], preset: &Preset) -> Option<String> {
    models
        .iter()
        .filter_map(|m| {
            let b = parse_billions(m.parameter_size.as_deref()?)?;
            // Tiny embedding-sized models can't hold a conversation.
            (b >= 1.0 && b <= preset.llm_max_billions).then_some((b, &m.name))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name)| name.clone())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetOption {
    #[serde(flatten)]
    pub preset: Preset,
    /// Best installed tutor model for this preset, if any.
    pub suggested_llm: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareCheck {
    pub hardware: HardwareInfo,
    pub recommended: PresetId,
    pub presets: Vec<PresetOption>,
    /// Set when the installed models couldn't be listed (Ollama not running).
    pub llm_error: Option<String>,
}

/// Combine the hardware and the installed models into the wizard's data.
pub fn check(hardware: HardwareInfo, models: AppResult<Vec<ModelInfo>>) -> HardwareCheck {
    let (models, llm_error) = match models {
        Ok(m) => (m, None),
        Err(e) => (Vec::new(), Some(e.to_string())),
    };
    HardwareCheck {
        recommended: recommend(&hardware),
        presets: PRESETS
            .iter()
            .map(|p| PresetOption {
                preset: p.clone(),
                suggested_llm: pick_llm(&models, p),
            })
            .collect(),
        hardware,
        llm_error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw(gib: u64, cores: usize, gpu: bool) -> HardwareInfo {
        HardwareInfo {
            chip: "Test".into(),
            arch: "arm64".into(),
            total_memory_bytes: gib * GIB,
            physical_cores: Some(cores),
            logical_cores: cores,
            gpu_speech: gpu,
        }
    }

    fn model(name: &str, size: Option<&str>) -> ModelInfo {
        ModelInfo {
            name: name.into(),
            size_bytes: None,
            family: None,
            parameter_size: size.map(Into::into),
        }
    }

    #[test]
    fn memory_picks_the_tier() {
        assert_eq!(recommend(&hw(8, 8, true)), PresetId::Light);
        assert_eq!(recommend(&hw(16, 8, true)), PresetId::Balanced);
        assert_eq!(recommend(&hw(24, 10, true)), PresetId::Balanced);
        assert_eq!(recommend(&hw(32, 10, true)), PresetId::Quality);
        assert_eq!(recommend(&hw(64, 12, true)), PresetId::Quality);
    }

    #[test]
    fn no_gpu_or_few_cores_steps_down() {
        assert_eq!(recommend(&hw(32, 8, false)), PresetId::Balanced);
        assert_eq!(recommend(&hw(16, 8, false)), PresetId::Light);
        assert_eq!(recommend(&hw(8, 8, false)), PresetId::Light);
        assert_eq!(recommend(&hw(16, 4, true)), PresetId::Light);
    }

    #[test]
    fn presets_line_up_with_ids_and_the_catalog() {
        for (i, p) in PRESETS.iter().enumerate() {
            assert_eq!(p.id as usize, i);
            assert_eq!(preset(p.id).id, p.id);
            let entry = crate::models::registry::find(p.whisper_model).expect(p.whisper_model);
            assert_eq!(entry.kind, crate::models::registry::ModelKind::Stt);
            let multi = crate::models::registry::find(p.whisper_multilingual)
                .expect(p.whisper_multilingual);
            assert_eq!(multi.kind, crate::models::registry::ModelKind::Stt);
            assert_eq!(multi.languages, ["*"], "{}", multi.id);
        }
    }

    #[test]
    fn parses_ollama_parameter_sizes() {
        assert_eq!(parse_billions("9B"), Some(9.0));
        assert_eq!(parse_billions("8.0B"), Some(8.0));
        assert_eq!(parse_billions("595.78M"), Some(0.59578));
        assert_eq!(parse_billions(""), None);
        assert_eq!(parse_billions("big"), None);
    }

    #[test]
    fn picks_the_largest_model_within_budget() {
        let models = [
            model("embed:0.6b", Some("595.78M")),
            model("small:3b", Some("3.2B")),
            model("mid:8b", Some("8.0B")),
            model("big:27b", Some("27B")),
            model("mystery:latest", None),
        ];
        assert_eq!(
            pick_llm(&models, preset(PresetId::Light)).as_deref(),
            Some("small:3b")
        );
        assert_eq!(
            pick_llm(&models, preset(PresetId::Balanced)).as_deref(),
            Some("mid:8b")
        );
        assert_eq!(
            pick_llm(&models, preset(PresetId::Quality)).as_deref(),
            Some("mid:8b")
        );
        assert_eq!(pick_llm(&models[3..], preset(PresetId::Light)), None);
    }

    #[test]
    fn check_reports_ollama_errors_without_failing() {
        let c = check(
            hw(16, 8, true),
            Err(AppError::Invalid("Ollama is not running".into())),
        );
        assert_eq!(c.recommended, PresetId::Balanced);
        assert!(c.llm_error.is_some());
        assert!(c.presets.iter().all(|p| p.suggested_llm.is_none()));
    }

    #[test]
    fn detects_this_machine() {
        let h = detect().unwrap();
        println!("{h:?} -> {:?}", recommend(&h));
        assert!(h.total_memory_bytes > GIB, "{h:?}");
        assert!(h.logical_cores >= 1, "{h:?}");
    }
}
