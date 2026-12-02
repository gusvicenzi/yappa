//! Static catalog of downloadable models. Sizes and sha256 hashes are for
//! files at pinned commits (Hugging Face for Whisper, GitHub for Silero), so
//! a changed upstream file fails verification instead of silently loading.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Stt,
    /// Voice activity detection (Silero). Matches the `kind` CHECK in
    /// `installed_models`.
    Vad,
}

impl ModelKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ModelKind::Stt => "stt",
            ModelKind::Vad => "vad",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct License {
    /// SPDX id, e.g. "MIT".
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    /// One or two plain-language sentences shown before download.
    pub summary: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// Stable id stored in settings and `installed_models.id`.
    pub id: &'static str,
    pub kind: ModelKind,
    pub name: &'static str,
    pub description: &'static str,
    /// Target languages it handles ("*" = multilingual).
    pub languages: &'static [&'static str],
    #[serde(skip)]
    pub url: &'static str,
    /// File name under `<data_dir>/models/<kind>/`.
    pub file_name: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
    pub license: License,
}

const WHISPER_LICENSE: License = License {
    id: "MIT",
    name: "MIT License (OpenAI Whisper)",
    url: "https://github.com/openai/whisper/blob/main/LICENSE",
    summary: "Free to use, copy, modify and distribute, including commercially, as long as the copyright notice is kept. Provided as is, without warranty.",
};

const SILERO_LICENSE: License = License {
    id: "MIT",
    name: "MIT License (Silero VAD)",
    url: "https://github.com/snakers4/silero-vad/blob/master/LICENSE",
    summary: "Free to use, copy, modify and distribute, including commercially, as long as the copyright notice is kept. Provided as is, without warranty.",
};

/// snakers4/silero-vad on GitHub, release v6.3 (commit 63d4a2a).
#[cfg(test)]
const SILERO_REPO: &str = "https://raw.githubusercontent.com/snakers4/silero-vad/63d4a2a7bfce8cd9bb39ed8fa0afcb5236d73e01/";

/// ggerganov/whisper.cpp on Hugging Face, pinned to a commit.
#[cfg(test)]
const WHISPER_REPO: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";

macro_rules! whisper_url {
    ($file:literal) => {
        concat!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/",
            "5359861c739e955e79d9a303bcbc70fb988958b1/",
            $file
        )
    };
}

pub const CATALOG: &[CatalogEntry] = &[
    CatalogEntry {
        id: "whisper-tiny.en",
        kind: ModelKind::Stt,
        name: "Whisper tiny (English)",
        description: "Fastest, least accurate. For older or low-memory machines.",
        languages: &["en"],
        url: whisper_url!("ggml-tiny.en.bin"),
        file_name: "ggml-tiny.en.bin",
        size_bytes: 77_704_715,
        sha256: "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f",
        license: WHISPER_LICENSE,
    },
    CatalogEntry {
        id: "whisper-base.en",
        kind: ModelKind::Stt,
        name: "Whisper base (English)",
        description: "Good balance of speed and accuracy. Recommended to start.",
        languages: &["en"],
        url: whisper_url!("ggml-base.en.bin"),
        file_name: "ggml-base.en.bin",
        size_bytes: 147_964_211,
        sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        license: WHISPER_LICENSE,
    },
    CatalogEntry {
        id: "whisper-small.en",
        kind: ModelKind::Stt,
        name: "Whisper small (English)",
        description: "More accurate, especially with accents. Slower to transcribe.",
        languages: &["en"],
        url: whisper_url!("ggml-small.en.bin"),
        file_name: "ggml-small.en.bin",
        size_bytes: 487_614_201,
        sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
        license: WHISPER_LICENSE,
    },
    CatalogEntry {
        id: "whisper-medium.en",
        kind: ModelKind::Stt,
        name: "Whisper medium (English)",
        description: "Most accurate, even with strong accents. Needs a fast computer with plenty of memory.",
        languages: &["en"],
        url: whisper_url!("ggml-medium.en.bin"),
        file_name: "ggml-medium.en.bin",
        size_bytes: 1_533_774_781,
        sha256: "cc37e93478338ec7700281a7ac30a10128929eb8f427dda2e865faa8f6da4356",
        license: WHISPER_LICENSE,
    },
    CatalogEntry {
        id: crate::vad::SILERO_MODEL_ID,
        kind: ModelKind::Vad,
        name: "Silero VAD",
        description: "Hears when you start and stop talking. Needed for hands-free mode.",
        languages: &["*"],
        url: concat!(
            "https://raw.githubusercontent.com/snakers4/silero-vad/",
            "63d4a2a7bfce8cd9bb39ed8fa0afcb5236d73e01/",
            "src/silero_vad/data/silero_vad.onnx"
        ),
        file_name: "silero_vad.onnx",
        size_bytes: 2_204_103,
        sha256: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        license: SILERO_LICENSE,
    },
];

pub fn find(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_well_formed() {
        for e in CATALOG {
            let repo = match e.kind {
                ModelKind::Stt => WHISPER_REPO,
                ModelKind::Vad => SILERO_REPO,
            };
            assert!(e.url.starts_with(repo), "{}", e.id);
            assert!(e.url.ends_with(e.file_name), "{}", e.id);
            assert_eq!(e.sha256.len(), 64, "{}", e.id);
            assert!(e.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", e.id);
            assert!(e.size_bytes > 1_000_000, "{}", e.id);
            assert_eq!(find(e.id).map(|f| f.id), Some(e.id));
        }
        let mut ids: Vec<_> = CATALOG.iter().map(|e| e.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len(), "ids must be unique");
    }
}
