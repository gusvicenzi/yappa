//! The interface language (M15). The frontend holds every translated text;
//! Rust only needs to know which language is in use, to label the macOS menu.

use serde::Serialize;

/// A language the interface is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum UiLanguage {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "pt-BR")]
    PortugueseBr,
}

/// The first of the computer's preferred languages that the interface is
/// translated into, else English. Any Portuguese gives Brazilian Portuguese.
///
/// Rust note: taking `impl IntoIterator<Item = S>` accepts a `Vec`, an array
/// or `sys_locale::get_locales()` alike, like a TS parameter typed
/// `Iterable<string>`.
pub fn from_locales<S: AsRef<str>>(locales: impl IntoIterator<Item = S>) -> UiLanguage {
    for locale in locales {
        // "pt-BR", "pt_PT", "en-US"… The primary subtag decides.
        let primary = locale.as_ref().split(['-', '_']).next().unwrap_or_default();
        match primary.to_ascii_lowercase().as_str() {
            "en" => return UiLanguage::English,
            "pt" => return UiLanguage::PortugueseBr,
            _ => {}
        }
    }
    UiLanguage::English
}

/// The computer's interface language, as far as Yappa is translated.
pub fn system() -> UiLanguage {
    from_locales(sys_locale::get_locales())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_translated_language() {
        assert_eq!(from_locales(["pt-BR", "en-US"]), UiLanguage::PortugueseBr);
        assert_eq!(from_locales(["pt_PT"]), UiLanguage::PortugueseBr);
        assert_eq!(from_locales(["fr-FR", "pt-BR"]), UiLanguage::PortugueseBr);
        assert_eq!(from_locales(["en-GB", "pt-BR"]), UiLanguage::English);
        assert_eq!(from_locales(["de-DE"]), UiLanguage::English);
        assert_eq!(from_locales(Vec::<String>::new()), UiLanguage::English);
    }

    #[test]
    fn serializes_as_the_frontend_codes() {
        assert_eq!(
            serde_json::to_string(&UiLanguage::PortugueseBr).unwrap(),
            r#""pt-BR""#
        );
    }
}
