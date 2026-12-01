//! Per-language behavior. Adding a target language means adding a
//! `LanguagePack` here (and later, prompt and voice variants); no schema
//! change is needed.

/// What Yappa knows about a target language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguagePack {
    /// BCP-47 code stored in the DB, e.g. "en".
    pub code: &'static str,
    /// English name used inside prompts, e.g. "English".
    pub name: &'static str,
    /// Lowercase words that end with a `.` without ending the sentence
    /// (used by the sentence splitter that feeds TTS).
    pub abbreviations: &'static [&'static str],
    /// Spoken by the voice preview (Settings → Tutor voice ▶).
    pub voice_sample: &'static str,
}

pub const ENGLISH: LanguagePack = LanguagePack {
    code: "en",
    name: "English",
    abbreviations: &[
        "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "mt", "vs", "etc", "e.g", "i.e",
        "approx", "vol", "fig", "inc", "ltd", "co", "jan", "feb", "mar", "apr", "jun", "jul",
        "aug", "sep", "sept", "oct", "nov", "dec", "a.m", "p.m", "u.s", "u.k",
    ],
    voice_sample: "Hi! I'm your English tutor. What would you like to talk about today?",
};

/// Target languages Yappa supports today.
pub const SUPPORTED: &[LanguagePack] = &[ENGLISH];

pub fn pack(code: &str) -> Option<LanguagePack> {
    SUPPORTED.iter().copied().find(|p| p.code == code)
}

/// English name for any language code, for describing the learner's native
/// language in prompts. Unknown or "und" (undetermined) codes return `None`.
pub fn display_name(code: &str) -> Option<&'static str> {
    let name = match code {
        "en" => "English",
        "pt" => "Portuguese",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "nl" => "Dutch",
        "pl" => "Polish",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "tr" => "Turkish",
        "ar" => "Arabic",
        "hi" => "Hindi",
        "zh" => "Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "vi" => "Vietnamese",
        "id" => "Indonesian",
        _ => return None,
    };
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_english() {
        assert_eq!(pack("en"), Some(ENGLISH));
        assert_eq!(pack("xx"), None);
        assert_eq!(display_name("pt"), Some("Portuguese"));
        assert_eq!(display_name("und"), None);
    }
}
