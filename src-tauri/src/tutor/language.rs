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
    /// Starter list of `(pattern_key, description)` for correction analysis.
    /// The model reuses these keys so the same mistake groups together across
    /// sessions; the learner's own keys from the DB are added on top.
    pub common_patterns: &'static [(&'static str, &'static str)],
    /// A worked example (learner message + expected JSON) for the analysis
    /// prompt. Keys used here must exist in `common_patterns`.
    pub analysis_example: &'static str,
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
    common_patterns: &[
        (
            "third_person_s",
            "Third-person -s in present simple (she likes, he doesn't)",
        ),
        (
            "subject_verb_agreement",
            "Subject-verb agreement (they are, there are)",
        ),
        (
            "verb_tense",
            "Choosing the right tense for the time (yesterday I went)",
        ),
        (
            "past_simple_form",
            "Past simple forms (went, didn't go, irregular verbs)",
        ),
        (
            "present_perfect",
            "Present perfect vs past simple (I have lived / I lived)",
        ),
        (
            "be_with_verb",
            "Extra or missing 'be' (I agree, she is tired)",
        ),
        (
            "question_form",
            "Question forms (do/does, word order in questions)",
        ),
        ("modal_verbs", "Modal verbs + base verb (can go, should do)"),
        (
            "verb_pattern",
            "Verb + -ing or to-infinitive (enjoy doing, want to do)",
        ),
        ("articles", "Articles a / an / the"),
        ("prepositions", "Prepositions (in, on, at, to)"),
        (
            "plural_countable",
            "Plurals and countable/uncountable nouns",
        ),
        ("pronouns", "Pronouns (he/she/it, me/I, his/her)"),
        (
            "comparatives",
            "Comparatives and superlatives (bigger, the best)",
        ),
        ("word_order", "Word order (adjectives, adverbs, objects)"),
        (
            "word_choice",
            "Wrong word for the meaning (false friends, make/do)",
        ),
        (
            "collocation",
            "Words that naturally go together (take a photo)",
        ),
    ],
    analysis_example: r#"Example. Learner: "Last week I go to the beach with my friends and we swimmed a lot."
{"corrections":[{"kind":"grammar","original":"Last week I go","suggestion":"Last week I went","explanation":"'Last week' is in the past, so use the past simple: 'went'.","severity":2,"pattern_key":"verb_tense","pattern_description":"Choosing the right tense for the time"},{"kind":"grammar","original":"we swimmed","suggestion":"we swam","explanation":"'Swim' is irregular. The past simple is 'swam'.","severity":2,"pattern_key":"past_simple_form","pattern_description":"Past simple forms"}],"topics":[{"name":"beach trip","category":"travel"}],"vocabulary":[{"word":"week","lemma":"week","misused":false},{"word":"go","lemma":"go","misused":true},{"word":"beach","lemma":"beach","misused":false},{"word":"friends","lemma":"friend","misused":false},{"word":"swimmed","lemma":"swim","misused":true}]}"#,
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

    #[test]
    fn example_uses_known_snake_case_keys() {
        for pack in SUPPORTED {
            for (key, _) in pack.common_patterns {
                assert!(
                    key.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                    "{key}"
                );
            }
            let json_start = pack.analysis_example.find('{').unwrap();
            let example: serde_json::Value =
                serde_json::from_str(&pack.analysis_example[json_start..]).unwrap();
            for c in example["corrections"].as_array().unwrap() {
                let key = c["pattern_key"].as_str().unwrap();
                assert!(
                    pack.common_patterns.iter().any(|(k, _)| *k == key),
                    "example key {key} not in common_patterns"
                );
            }
        }
    }
}
