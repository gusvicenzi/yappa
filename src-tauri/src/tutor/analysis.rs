//! Correction analysis (M4): the structured result the LLM returns for one
//! learner message, its JSON Schema, and validation.
//!
//! Flow: `analyze()` calls `LlmProvider::chat_json` with `schema()`, which
//! constrains the model's output. Serde then turns the JSON into Rust structs
//! (wrong enum values or types fail here), and `validate()` checks what a
//! schema can't express: non-empty text, severity range, and corrections that
//! quote words the learner actually said. Invalid output is retried once,
//! with the error fed back to the model.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::profiles::Profile;
use crate::error::{AppError, AppResult};
use crate::llm::{ChatMessage, ChatRequest, ChatRole, LlmProvider};
use crate::tutor::language::LanguagePack;
use crate::tutor::prompt::{self, ExplanationLanguage};

pub const MAX_CORRECTIONS: usize = 8;
pub const MAX_TOPICS: usize = 3;
pub const MAX_VOCABULARY: usize = 20;
/// Caps for `original` / `suggestion`; longer text is cut, not rejected.
const MAX_SNIPPET_CHARS: usize = 300;

/// Token cap for one analysis reply. A full one (8 corrections, topics and
/// 20 words) is well under this; the cap only stops a runaway generation
/// (e.g. a grammar-constrained model emitting whitespace forever).
const ANALYSIS_MAX_TOKENS: u32 = 2_048;

/// Longest one analysis attempt may take, including a cold model load. On
/// a hung request, dropping it closes the connection, which frees the
/// local model for the tutor's next reply.
pub const ANALYSIS_DEADLINE: std::time::Duration = std::time::Duration::from_secs(90);
const MAX_EXPLANATION_CHARS: usize = 400;
const MAX_DESCRIPTION_CHARS: usize = 120;
const MAX_KEY_CHARS: usize = 64;
const MAX_NAME_CHARS: usize = 60;

/// What kind of mistake a correction fixes. Matches `corrections.kind` in the
/// DB, minus `pronunciation`: a text-only analysis can't judge that (it will
/// come from Whisper word confidence later).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionKind {
    Grammar,
    Vocabulary,
    Naturalness,
}

impl CorrectionKind {
    pub const ALL: [CorrectionKind; 3] = [Self::Grammar, Self::Vocabulary, Self::Naturalness];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grammar => "grammar",
            Self::Vocabulary => "vocabulary",
            Self::Naturalness => "naturalness",
        }
    }
}

/// Broad topic buckets, so the Progress page can group topics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicCategory {
    DailyLife,
    Work,
    Travel,
    FoodAndDrink,
    Hobbies,
    Relationships,
    Education,
    Health,
    Culture,
    Technology,
    Other,
}

impl TopicCategory {
    pub const ALL: [TopicCategory; 11] = [
        Self::DailyLife,
        Self::Work,
        Self::Travel,
        Self::FoodAndDrink,
        Self::Hobbies,
        Self::Relationships,
        Self::Education,
        Self::Health,
        Self::Culture,
        Self::Technology,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DailyLife => "daily_life",
            Self::Work => "work",
            Self::Travel => "travel",
            Self::FoodAndDrink => "food_and_drink",
            Self::Hobbies => "hobbies",
            Self::Relationships => "relationships",
            Self::Education => "education",
            Self::Health => "health",
            Self::Culture => "culture",
            Self::Technology => "technology",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Correction {
    pub kind: CorrectionKind,
    /// The learner's words, quoted from their message.
    pub original: String,
    pub suggestion: String,
    /// Short, CEFR-appropriate reason.
    pub explanation: String,
    /// 1 = minor/naturalness, 2 = noticeable, 3 = blocks understanding.
    pub severity: u8,
    /// Stable snake_case id of the recurring mistake, e.g.
    /// `third_person_s`. Becomes `error_patterns.key`.
    pub pattern_key: String,
    /// Human label for a new pattern, e.g. "Third-person -s in present simple".
    pub pattern_description: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Topic {
    pub name: String,
    pub category: TopicCategory,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VocabItem {
    /// The word as the learner said it ("went"); must appear in the message.
    #[serde(default)]
    pub word: String,
    /// Dictionary form, lowercase ("go", not "went"), except that nouns keep
    /// their capital where the language writes one (German "Haus").
    pub lemma: String,
    /// True when the learner used this word wrongly in the message.
    pub misused: bool,
}

/// The analysis of one learner message.
///
/// Rust note: `#[serde(default)]` makes a missing array deserialize as an
/// empty `Vec`, like `field ?? []` in TS.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Analysis {
    #[serde(default)]
    pub corrections: Vec<Correction>,
    #[serde(default)]
    pub topics: Vec<Topic>,
    #[serde(default)]
    pub vocabulary: Vec<VocabItem>,
}

/// JSON Schema passed to `chat_json` (Ollama's `format`). It mirrors the
/// structs above; keep the two in sync.
pub fn schema() -> Value {
    let kinds: Vec<&str> = CorrectionKind::ALL.iter().map(|k| k.as_str()).collect();
    let categories: Vec<&str> = TopicCategory::ALL.iter().map(|c| c.as_str()).collect();
    json!({
        "type": "object",
        "properties": {
            "corrections": {
                "type": "array",
                "maxItems": MAX_CORRECTIONS,
                "items": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": kinds },
                        "original": { "type": "string" },
                        "suggestion": { "type": "string" },
                        "explanation": { "type": "string" },
                        "severity": { "type": "integer", "minimum": 1, "maximum": 3 },
                        "pattern_key": { "type": "string" },
                        "pattern_description": { "type": "string" }
                    },
                    "required": ["kind", "original", "suggestion", "explanation",
                                 "severity", "pattern_key", "pattern_description"]
                }
            },
            "topics": {
                "type": "array",
                "maxItems": MAX_TOPICS,
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "category": { "type": "string", "enum": categories }
                    },
                    "required": ["name", "category"]
                }
            },
            "vocabulary": {
                "type": "array",
                "maxItems": MAX_VOCABULARY,
                "items": {
                    "type": "object",
                    "properties": {
                        "word": { "type": "string" },
                        "lemma": { "type": "string" },
                        "misused": { "type": "boolean" }
                    },
                    "required": ["word", "lemma", "misused"]
                }
            }
        },
        "required": ["corrections", "topics", "vocabulary"]
    })
}

/// Words the speech recognizer was less sure about than this are treated
/// as possibly misheard: shown to the model as `[word?]`, and never quoted
/// by a saved correction.
pub const UNCERTAIN_BELOW: f32 = 0.5;

/// What the learner said. Spoken messages carry Whisper's per-word
/// confidence, so a misheard word ("range" heard as "rain") isn't blamed on
/// the learner.
#[derive(Debug, Clone, PartialEq)]
pub struct LearnerText {
    text: String,
    /// Recognized words with an "uncertain" flag; empty for typed text.
    words: Vec<(String, bool)>,
    /// Normalized tokens with the same flag, for matching quotes.
    tokens: Vec<(String, bool)>,
}

impl LearnerText {
    pub fn typed(text: &str) -> Self {
        let tokens = normalize_text(text)
            .split(' ')
            .filter(|t| !t.is_empty())
            .map(|t| (t.to_string(), false))
            .collect();
        Self {
            text: text.trim().to_string(),
            words: Vec::new(),
            tokens,
        }
    }

    /// `words` are `(text, confidence)` in order, as Whisper returned them.
    /// Without words this is the same as `typed`.
    pub fn spoken<'a>(text: &str, words: impl IntoIterator<Item = (&'a str, f32)>) -> Self {
        let words: Vec<(String, bool)> = words
            .into_iter()
            .map(|(w, confidence)| (w.trim().to_string(), confidence < UNCERTAIN_BELOW))
            .filter(|(w, _)| !w.is_empty())
            .collect();
        if words.is_empty() {
            return Self::typed(text);
        }
        // One word can hold several tokens ("well-known" → "well known").
        let tokens = words
            .iter()
            .flat_map(|(w, uncertain)| {
                normalize_text(w)
                    .split(' ')
                    .filter(|t| !t.is_empty())
                    .map(|t| (t.to_string(), *uncertain))
                    .collect::<Vec<_>>()
            })
            .collect();
        Self {
            text: text.trim().to_string(),
            words,
            tokens,
        }
    }

    pub fn has_uncertain_words(&self) -> bool {
        self.words.iter().any(|(_, uncertain)| *uncertain)
    }

    /// The text for the prompt, with uncertain words written as `[word?]`
    /// (punctuation on either side stays outside: `[rain?],`, `¿[dónde?]`).
    pub fn marked(&self) -> String {
        if !self.has_uncertain_words() {
            return self.text.clone();
        }
        self.words
            .iter()
            .map(|(w, uncertain)| {
                if !uncertain {
                    return w.clone();
                }
                let core = w.trim_matches(is_edge_punctuation);
                if core.is_empty() {
                    return w.clone();
                }
                let head = &w[..w.len() - w.trim_start_matches(is_edge_punctuation).len()];
                let tail = &w[head.len() + core.len()..];
                format!("{head}[{core}?]{tail}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// True if `text` (e.g. a topic name, which paraphrases rather than
    /// quotes) uses a word the learner only said uncertainly.
    fn leans_on_misheard(&self, text: &str) -> bool {
        normalize_text(text).split(' ').any(|word| {
            let mut heard = self.tokens.iter().filter(|(t, _)| t == word);
            let mut heard_any = false;
            let clear = heard.any(|(_, uncertain)| {
                heard_any = true;
                !uncertain
            });
            heard_any && !clear
        })
    }

    /// True if `phrase` occurs as whole words somewhere in the message
    /// without touching an uncertain word. Case and punctuation are ignored.
    fn said_clearly(&self, phrase: &str) -> bool {
        let phrase = normalize_text(phrase);
        let phrase: Vec<&str> = phrase.split(' ').filter(|t| !t.is_empty()).collect();
        if phrase.is_empty() || phrase.len() > self.tokens.len() {
            return false;
        }
        self.tokens.windows(phrase.len()).any(|window| {
            window
                .iter()
                .zip(&phrase)
                .all(|((token, uncertain), p)| !uncertain && token == p)
        })
    }
}

/// Parse and validate raw model output for what the learner said.
///
/// Hard errors (the caller retries): shape/enum mismatch, empty fields,
/// severity out of range, unusable pattern key. Soft fixes (silently
/// applied): trimming, length caps, lowercase lemmas and topics (unless
/// `lang.capitalized_nouns`), de-duplication,
/// dropping vocabulary whose `word` the learner never said, and
/// dropping corrections that change nothing or quote words the learner never
/// said (a hallucinated quote can't be shown against the message).
pub fn parse(value: Value, learner: &LearnerText, lang: &LanguagePack) -> Result<Analysis, String> {
    let raw: Analysis = serde_json::from_value(value).map_err(|e| e.to_string())?;
    validate(raw, learner, lang)
}

fn validate(raw: Analysis, learner: &LearnerText, lang: &LanguagePack) -> Result<Analysis, String> {
    let name_of = |text: &str| {
        let text = strip_json_debris(text);
        if lang.capitalized_nouns {
            // "essen" and "Essen" are different words, so the case stays.
            truncate(text, MAX_NAME_CHARS)
        } else {
            truncate(&text.to_lowercase(), MAX_NAME_CHARS)
        }
    };
    let mut corrections: Vec<Correction> = Vec::new();
    for (i, c) in raw.corrections.into_iter().enumerate() {
        let original = strip_json_debris(&c.original);
        let suggestion = strip_json_debris(&c.suggestion);
        let explanation = strip_json_debris(&c.explanation);
        let description = strip_json_debris(&c.pattern_description);
        for (field, value) in [
            ("original", original),
            ("suggestion", suggestion),
            ("explanation", explanation),
            ("pattern_description", description),
        ] {
            if value.is_empty() {
                return Err(format!("corrections[{i}].{field} is empty"));
            }
        }
        if !(1..=3).contains(&c.severity) {
            return Err(format!(
                "corrections[{i}].severity must be 1, 2 or 3 (got {})",
                c.severity
            ));
        }
        let pattern_key = normalize_key(&c.pattern_key);
        if pattern_key.is_empty() {
            return Err(format!(
                "corrections[{i}].pattern_key must be snake_case words (got {:?})",
                c.pattern_key
            ));
        }

        let norm_original = normalize_text(original);
        // Drop no-op fixes, and quotes the learner didn't say or that rest on
        // a possibly misheard word.
        if norm_original == normalize_text(suggestion) || !learner.said_clearly(original) {
            continue;
        }
        if corrections
            .iter()
            .any(|k| k.pattern_key == pattern_key && normalize_text(&k.original) == norm_original)
        {
            continue;
        }
        corrections.push(Correction {
            kind: c.kind,
            original: truncate(original, MAX_SNIPPET_CHARS),
            suggestion: truncate(suggestion, MAX_SNIPPET_CHARS),
            explanation: truncate(explanation, MAX_EXPLANATION_CHARS),
            severity: c.severity,
            pattern_key,
            pattern_description: truncate(description, MAX_DESCRIPTION_CHARS),
        });
    }
    corrections.truncate(MAX_CORRECTIONS);

    let mut topics: Vec<Topic> = Vec::new();
    for t in raw.topics {
        let name = name_of(&t.name);
        if !name.is_empty()
            && !learner.leans_on_misheard(&name)
            && !topics.iter().any(|k| k.name == name)
        {
            topics.push(Topic {
                name,
                category: t.category,
            });
        }
    }
    topics.truncate(MAX_TOPICS);

    let mut vocabulary: Vec<VocabItem> = Vec::new();
    for v in raw.vocabulary {
        let lemma = name_of(&v.lemma);
        // Whole words only ("go" doesn't match "going"), never a possibly
        // misheard one.
        if lemma.is_empty() || !learner.said_clearly(&v.word) {
            continue;
        }
        match vocabulary.iter_mut().find(|k| k.lemma == lemma) {
            Some(existing) => existing.misused |= v.misused,
            None => vocabulary.push(VocabItem {
                word: v.word.trim().to_string(),
                lemma,
                misused: v.misused,
            }),
        }
    }
    vocabulary.truncate(MAX_VOCABULARY);

    Ok(Analysis {
        corrections,
        topics,
        vocabulary,
    })
}

/// A pattern the learner already has (`error_patterns.key/description`),
/// passed to the prompt so the model reuses its key.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownPattern {
    pub key: String,
    pub description: String,
}

/// Build the analysis request for one learner message. `tutor_context` is
/// the tutor's previous message: it helps judge whether the answer fits
/// (e.g. tense of the question) but is never analyzed itself.
pub fn analysis_request(
    profile: &Profile,
    model: &str,
    learner_patterns: &[KnownPattern],
    tutor_context: Option<&str>,
    learner: &LearnerText,
    explain: ExplanationLanguage,
) -> AppResult<ChatRequest> {
    let system = prompt::analysis_system_prompt(profile, learner_patterns, explain)?;
    let mut user = String::new();
    if let Some(tutor) = tutor_context.map(str::trim).filter(|t| !t.is_empty()) {
        user.push_str(&format!(
            "The tutor had just said (context only, do not analyze): \"{tutor}\"\n"
        ));
    }
    user.push_str(&format!("Learner: \"{}\"", learner.marked()));
    Ok(ChatRequest {
        model: model.to_string(),
        messages: vec![
            ChatMessage {
                role: ChatRole::System,
                content: system,
            },
            ChatMessage {
                role: ChatRole::User,
                content: user,
            },
        ],
        // Deterministic: the same message should get the same verdict.
        temperature: Some(0.0),
        max_tokens: Some(ANALYSIS_MAX_TOKENS),
    })
}

/// Ask `llm` for an analysis, retrying once if the output is invalid.
/// Transport errors (e.g. Ollama not running) are returned at once.
///
/// Rust note: `&dyn LlmProvider` borrows "some provider" without taking
/// ownership; a caller holding an `Arc<dyn LlmProvider>` passes `&*arc`.
pub async fn analyze(
    llm: &dyn LlmProvider,
    mut req: ChatRequest,
    learner: &LearnerText,
    lang: &LanguagePack,
) -> AppResult<Analysis> {
    let schema = schema();
    let mut last_error = String::new();
    for attempt in 1..=2 {
        let reply = tokio::time::timeout(
            ANALYSIS_DEADLINE,
            llm.chat_json(req.clone(), schema.clone()),
        )
        .await
        .unwrap_or_else(|_| {
            Err(AppError::Engine {
                engine: llm.id().into(),
                message: format!(
                    "the analysis took longer than {} s and was stopped",
                    ANALYSIS_DEADLINE.as_secs()
                ),
            })
        });
        match reply {
            Ok(value) => {
                let reply = value.to_string();
                match parse(value, learner, lang) {
                    Ok(analysis) => return Ok(analysis),
                    Err(e) => {
                        tracing::warn!(attempt, error = %e, "invalid analysis output");
                        // Show the model its own answer and what was wrong.
                        req.messages.push(ChatMessage {
                            role: ChatRole::Assistant,
                            content: reply,
                        });
                        req.messages.push(ChatMessage {
                            role: ChatRole::User,
                            content: format!(
                                "That JSON was invalid: {e}. Reply again with corrected JSON only."
                            ),
                        });
                        last_error = e;
                    }
                }
            }
            // Not JSON at all (e.g. cut off): just ask again.
            Err(AppError::Json(e)) => {
                tracing::warn!(attempt, error = %e, "analysis output was not JSON");
                last_error = e.to_string();
            }
            Err(e) => return Err(e),
        }
    }
    Err(AppError::Engine {
        engine: llm.id().into(),
        message: format!("the model gave an invalid analysis twice: {last_error}"),
    })
}

/// `"Third person S"` / `"third-person-s"` → `"third_person_s"`. Returns ""
/// when nothing usable is left.
fn normalize_key(key: &str) -> String {
    let mut out = String::new();
    for ch in key.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_');
    let out: String = out.chars().take(MAX_KEY_CHARS).collect();
    let out = out.trim_end_matches('_').to_string();
    if out.starts_with(|c: char| c.is_ascii_alphabetic()) {
        out
    } else {
        String::new()
    }
}

/// Punctuation that can lead or trail a word: ASCII plus Spanish inverted
/// marks, guillemets and curly quotes (`¿Dónde`, `«casa»`, `„Haus“`).
fn is_edge_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || matches!(c, '¿' | '¡' | '«' | '»' | '„' | '“' | '”')
}

/// Lowercase, keep letters/digits/apostrophes, collapse the rest to single
/// spaces. Used to compare quotes with what Whisper transcribed, ignoring
/// punctuation and case ("She don't" matches "she don't,").
/// Trims `text` and cuts off JSON syntax the model sometimes leaks into a
/// string value, like `what Lula said"}],`: Ollama's constrained decoding can
/// let the model "close" the object inside the string. `"}`, `"]`, `}]` and
/// `}}` don't occur in normal sentences, so everything from the first one on
/// is debris.
fn strip_json_debris(text: &str) -> &str {
    let cut = ["\"}", "\"]", "}]", "}}"]
        .iter()
        .filter_map(|p| text.find(p))
        .min()
        .unwrap_or(text.len());
    text[..cut].trim_end_matches([',', ' ']).trim()
}

fn normalize_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().flat_map(char::to_lowercase) {
        let ch = if ch == '\u{2019}' { '\'' } else { ch };
        if ch.is_alphanumeric() || ch == '\'' {
            out.push(ch);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// Cut to at most `max` characters (not bytes, so multi-byte text is safe).
fn truncate(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((byte_idx, _)) => text[..byte_idx].trim_end().to_string(),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::llm::{ChatStream, ModelInfo};
    use crate::tutor::language::{self, ENGLISH, GERMAN};

    /// Most tests are in English.
    fn parse(value: Value, learner: &LearnerText) -> Result<Analysis, String> {
        super::parse(value, learner, &ENGLISH)
    }

    const SAID: &str = "Yesterday she don't like the movie, so I am agree with her.";

    fn said() -> LearnerText {
        LearnerText::typed(SAID)
    }

    /// The real case from a test session: "range" heard as "rain" (0.44).
    fn misheard() -> LearnerText {
        let words = [
            ("I", 0.63),
            ("like", 0.99),
            ("to", 0.99),
            ("go", 0.97),
            ("to", 0.94),
            ("the", 0.94),
            ("rain,", 0.44),
            ("to", 0.44),
            ("shoot", 0.98),
            ("something.", 0.98),
        ];
        LearnerText::spoken("I like to go to the rain, to shoot something.", words)
    }

    #[test]
    fn marks_uncertain_words_for_the_prompt() {
        let l = misheard();
        assert!(l.has_uncertain_words());
        assert_eq!(
            l.marked(),
            "I like to go to the [rain?], [to?] shoot something."
        );
        assert_eq!(l.text, "I like to go to the rain, to shoot something.");

        let clear = LearnerText::spoken("Hi there.", [("Hi", 0.9), ("there.", 0.8)]);
        assert_eq!(clear.marked(), "Hi there.");
        assert_eq!(
            LearnerText::spoken("typed", []),
            LearnerText::typed("typed")
        );
    }

    #[test]
    fn marks_keep_spanish_punctuation_outside() {
        let l = LearnerText::spoken(
            "¿Dónde está «la casa»?",
            [
                ("¿Dónde", 0.3),
                ("está", 0.9),
                ("«la", 0.9),
                ("casa»?", 0.2),
                ("¡", 0.1),
            ],
        );
        assert_eq!(l.marked(), "¿[Dónde?] está «la [casa?]»? ¡");
    }

    #[test]
    fn drops_corrections_and_vocabulary_on_misheard_words() {
        let v = json!({
            "corrections": [
                // Both from the real session: each touches a 0.44 word.
                correction("to the rain", "to run", "word_choice"),
                correction("to shoot something", "to take a photo", "word_choice"),
                // The model copied the marker: still recognized and dropped.
                correction("the [rain?]", "the range", "word_choice"),
                // Clearly heard words are still corrected.
                correction("I like to go", "I love going", "naturalness"),
            ],
            "vocabulary": [
                { "word": "rain", "lemma": "rain", "misused": true },
                { "word": "shoot", "lemma": "shoot", "misused": false }
            ]
        });
        let a = parse(v, &misheard()).unwrap();
        let originals: Vec<&str> = a.corrections.iter().map(|c| c.original.as_str()).collect();
        assert_eq!(originals, ["I like to go"]);
        let lemmas: Vec<&str> = a.vocabulary.iter().map(|v| v.lemma.as_str()).collect();
        assert_eq!(lemmas, ["shoot"]);
    }

    #[test]
    fn drops_topics_built_on_misheard_words() {
        let v = json!({ "topics": [
            { "name": "going to the rain", "category": "hobbies" },
            { "name": "photography", "category": "hobbies" },
            // "to" was uncertain once but also heard clearly: kept.
            { "name": "go to shoot", "category": "hobbies" }
        ]});
        let names: Vec<String> = parse(v, &misheard())
            .unwrap()
            .topics
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert_eq!(names, ["photography", "go to shoot"]);
    }

    #[test]
    fn a_clear_repeat_of_an_uncertain_word_still_counts() {
        // "to" is uncertain once (0.44) but clear elsewhere.
        let v = json!({ "corrections": [correction("go to the", "go to a", "articles")] });
        assert_eq!(parse(v, &misheard()).unwrap().corrections.len(), 1);
    }

    fn correction(original: &str, suggestion: &str, key: &str) -> Value {
        json!({
            "kind": "grammar",
            "original": original,
            "suggestion": suggestion,
            "explanation": "Use 'didn't' for the past.",
            "severity": 2,
            "pattern_key": key,
            "pattern_description": "Past simple negative"
        })
    }

    fn output(corrections: Vec<Value>) -> Value {
        json!({
            "corrections": corrections,
            "topics": [{ "name": "Movies", "category": "hobbies" }],
            "vocabulary": [{ "word": "movie", "lemma": "Movie", "misused": false }]
        })
    }

    #[test]
    fn schema_lists_the_enums() {
        let s = schema();
        let kinds = &s["properties"]["corrections"]["items"]["properties"]["kind"]["enum"];
        assert_eq!(kinds, &json!(["grammar", "vocabulary", "naturalness"]));
        let cats = &s["properties"]["topics"]["items"]["properties"]["category"]["enum"];
        assert_eq!(cats.as_array().unwrap().len(), TopicCategory::ALL.len());
        assert!(cats.as_array().unwrap().contains(&json!("food_and_drink")));
    }

    #[test]
    fn parses_and_normalizes_valid_output() {
        let a = parse(
            output(vec![correction(
                "she don't like",
                "she didn't like",
                "Past Simple-Negative",
            )]),
            &said(),
        )
        .unwrap();
        assert_eq!(a.corrections.len(), 1);
        assert_eq!(a.corrections[0].pattern_key, "past_simple_negative");
        assert_eq!(a.corrections[0].kind, CorrectionKind::Grammar);
        assert_eq!(a.topics[0].name, "movies");
        assert_eq!(a.topics[0].category, TopicCategory::Hobbies);
        assert_eq!(a.vocabulary[0].lemma, "movie");
    }

    #[test]
    fn missing_arrays_mean_empty() {
        assert_eq!(parse(json!({}), &said()).unwrap(), Analysis::default());
    }

    #[test]
    fn rejects_bad_shape_enum_and_fields() {
        let mut bad_kind = correction("she don't", "she didn't", "k");
        bad_kind["kind"] = json!("spelling");
        assert!(parse(output(vec![bad_kind]), &said()).is_err());

        let mut bad_sev = correction("she don't", "she didn't", "k");
        bad_sev["severity"] = json!(5);
        assert!(
            parse(output(vec![bad_sev]), &said())
                .unwrap_err()
                .contains("severity")
        );

        let empty = correction("she don't", "  ", "k");
        assert!(
            parse(output(vec![empty]), &said())
                .unwrap_err()
                .contains("suggestion")
        );

        let bad_key = correction("she don't", "she didn't", "  -- ");
        assert!(
            parse(output(vec![bad_key]), &said())
                .unwrap_err()
                .contains("pattern_key")
        );

        assert!(parse(json!({ "corrections": "none" }), &said()).is_err());
    }

    #[test]
    fn strips_json_leaked_into_strings() {
        assert_eq!(strip_json_debris(r#"what Lula said"}],"#), "what Lula said");
        assert_eq!(
            strip_json_debris(r#" I agree"},{"kind":"grammar" "#),
            "I agree"
        );
        assert_eq!(
            strip_json_debris(r#"say "hi" instead"#),
            r#"say "hi" instead"#
        );
        assert_eq!(strip_json_debris("  I agree. "), "I agree.");

        let a = parse(
            output(vec![correction("I am agree", r#"I agree"}],"#, "be_agree")]),
            &said(),
        )
        .unwrap();
        assert_eq!(a.corrections[0].suggestion, "I agree");
    }

    #[test]
    fn drops_noop_unquoted_and_duplicate_corrections() {
        let a = parse(
            output(vec![
                correction("I am agree", "I agree", "be_agree"),
                // Same words, different case/punctuation: no change.
                correction("the movie,", "The movie", "articles"),
                // The learner never said this.
                correction("he go home", "he goes home", "third_person_s"),
                // Duplicate of the first.
                correction("i am agree", "I agree", "be_agree"),
            ]),
            &said(),
        )
        .unwrap();
        let originals: Vec<&str> = a.corrections.iter().map(|c| c.original.as_str()).collect();
        assert_eq!(originals, ["I am agree"]);
    }

    #[test]
    fn caps_lengths_and_counts() {
        let long = "x".repeat(1000);
        let mut c = correction("she don't", "she didn't", "k");
        c["explanation"] = json!(long);
        let text: Vec<String> = (0..30).map(|i| format!("word{i}")).collect();
        let text = format!("{SAID} {}", text.join(" "));
        let many: Vec<Value> = (0..30)
            .map(|i| json!({ "word": format!("word{i}"), "lemma": format!("word{i}"), "misused": false }))
            .collect();
        let v = json!({ "corrections": [c], "vocabulary": many });
        let a = parse(v, &LearnerText::typed(&text)).unwrap();
        assert_eq!(
            a.corrections[0].explanation.chars().count(),
            MAX_EXPLANATION_CHARS
        );
        assert_eq!(a.vocabulary.len(), MAX_VOCABULARY);
    }

    #[test]
    fn german_nouns_keep_their_capital() {
        let learner = LearnerText::typed("Wir essen im Haus, das Essen ist gut.");
        let v = json!({
            "topics": [{ "name": "Essen zu Hause", "category": "food_and_drink" }],
            "vocabulary": [
                { "word": "essen", "lemma": "essen", "misused": false },
                { "word": "Haus", "lemma": "Haus", "misused": false },
                { "word": "Essen", "lemma": "Essen", "misused": false }
            ]
        });
        let names = |lang| {
            let a = super::parse(v.clone(), &learner, lang).unwrap();
            let lemmas: Vec<String> = a.vocabulary.into_iter().map(|v| v.lemma).collect();
            (a.topics[0].name.clone(), lemmas.join(" "))
        };
        assert_eq!(
            names(&GERMAN),
            ("Essen zu Hause".into(), "essen Haus Essen".into())
        );
        assert_eq!(
            names(&ENGLISH),
            ("essen zu hause".into(), "essen haus".into())
        );
    }

    #[test]
    fn merges_duplicate_lemmas() {
        let v = json!({ "vocabulary": [
            { "word": "agree", "lemma": "agree", "misused": false },
            { "word": "Agree", "lemma": "Agree ", "misused": true }
        ]});
        let a = parse(v, &said()).unwrap();
        assert_eq!(
            a.vocabulary,
            [VocabItem {
                word: "agree".into(),
                lemma: "agree".into(),
                misused: true
            }]
        );
    }

    #[test]
    fn drops_vocabulary_the_learner_never_said() {
        let v = json!({ "vocabulary": [
            { "word": "dislike", "lemma": "dislike", "misused": true },
            { "word": "mov", "lemma": "movie", "misused": false },
            { "lemma": "agree", "misused": false },
            { "word": "Movie", "lemma": "movie", "misused": false }
        ]});
        let a = parse(v, &said()).unwrap();
        let lemmas: Vec<&str> = a.vocabulary.iter().map(|v| v.lemma.as_str()).collect();
        assert_eq!(
            lemmas,
            ["movie"],
            "made-up, partial and word-less items dropped"
        );
    }

    fn profile(cefr: &str) -> Profile {
        Profile {
            id: "p".into(),
            display_name: "Learner".into(),
            native_lang: "pt".into(),
            target_lang: "en".into(),
            cefr_level: cefr.into(),
            created_at: String::new(),
        }
    }

    #[test]
    fn builds_the_request() {
        let req = analysis_request(
            &profile("B1"),
            "m",
            &[],
            Some(" What did you do? "),
            &LearnerText::typed(" I goed home. "),
            ExplanationLanguage::Auto,
        )
        .unwrap();
        assert_eq!(req.model, "m");
        assert_eq!(req.temperature, Some(0.0));
        assert_eq!(req.messages[0].role, ChatRole::System);
        assert!(req.messages[0].content.contains("expert English teacher"));
        assert_eq!(
            req.messages[1].content,
            "The tutor had just said (context only, do not analyze): \"What did you do?\"\nLearner: \"I goed home.\""
        );

        let req = analysis_request(
            &profile("B1"),
            "m",
            &[],
            Some("  "),
            &LearnerText::typed("Hi"),
            ExplanationLanguage::Auto,
        )
        .unwrap();
        assert_eq!(req.messages[1].content, "Learner: \"Hi\"");
    }

    #[test]
    fn normalizers() {
        assert_eq!(normalize_key("Third person S"), "third_person_s");
        assert_eq!(normalize_key("__a--b__"), "a_b");
        assert_eq!(normalize_key("3rd_person"), "");
        assert_eq!(normalize_text("She  DON\u{2019}T, like!"), "she don't like");
        assert_eq!(truncate("héllo", 2), "hé");
    }

    /// Returns queued `chat_json` results in order and records requests.
    struct ScriptedLlm {
        replies: Mutex<VecDeque<AppResult<Value>>>,
        requests: Mutex<Vec<ChatRequest>>,
    }

    impl ScriptedLlm {
        fn new(replies: Vec<AppResult<Value>>) -> Self {
            Self {
                replies: Mutex::new(replies.into()),
                requests: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl LlmProvider for ScriptedLlm {
        fn id(&self) -> &'static str {
            "scripted"
        }
        async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat_stream(&self, _req: ChatRequest) -> AppResult<ChatStream> {
            unimplemented!()
        }
        async fn chat_json(&self, req: ChatRequest, _schema: Value) -> AppResult<Value> {
            self.requests.lock().unwrap().push(req);
            self.replies.lock().unwrap().pop_front().unwrap()
        }
    }

    fn request() -> ChatRequest {
        ChatRequest {
            model: "m".into(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: SAID.into(),
            }],
            temperature: Some(0.0),
            max_tokens: None,
        }
    }

    fn not_json() -> AppError {
        AppError::Json(serde_json::from_str::<Value>("{").unwrap_err())
    }

    #[tokio::test]
    async fn retries_once_with_feedback() {
        let mut bad = correction("she don't", "she didn't", "k");
        bad["severity"] = json!(9);
        let llm = ScriptedLlm::new(vec![
            Ok(output(vec![bad])),
            Ok(output(vec![correction("she don't", "she didn't", "k")])),
        ]);
        let a = analyze(&llm, request(), &said(), &ENGLISH).await.unwrap();
        assert_eq!(a.corrections.len(), 1);

        let reqs = llm.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        let retry = &reqs[1].messages;
        assert_eq!(retry.len(), 3, "original + bad reply + feedback");
        assert_eq!(retry[1].role, ChatRole::Assistant);
        assert!(retry[2].content.contains("severity"));
    }

    /// Never answers, like the hung Ollama request seen on 2026-12-02.
    struct HangingLlm;

    #[async_trait]
    impl LlmProvider for HangingLlm {
        fn id(&self) -> &'static str {
            "hanging"
        }
        async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat_stream(&self, _req: ChatRequest) -> AppResult<ChatStream> {
            unimplemented!()
        }
        async fn chat_json(&self, _req: ChatRequest, _schema: Value) -> AppResult<Value> {
            std::future::pending().await
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_hung_model_is_given_up_on_after_the_deadline() {
        let started = tokio::time::Instant::now();
        let err = analyze(&HangingLlm, request(), &said(), &ENGLISH)
            .await
            .unwrap_err();
        assert_eq!(err.kind(), "engine");
        assert!(err.to_string().contains("longer than"), "{err}");
        assert_eq!(started.elapsed(), ANALYSIS_DEADLINE, "not retried");
    }

    #[test]
    fn analysis_requests_are_capped() {
        let req = analysis_request(
            &profile("B1"),
            "m",
            &[],
            None,
            &LearnerText::typed("Hi"),
            ExplanationLanguage::Auto,
        )
        .unwrap();
        assert_eq!(req.max_tokens, Some(ANALYSIS_MAX_TOKENS));
    }

    #[tokio::test]
    async fn gives_up_after_two_invalid_outputs() {
        let llm = ScriptedLlm::new(vec![Err(not_json()), Err(not_json())]);
        let err = analyze(&llm, request(), &said(), &ENGLISH)
            .await
            .unwrap_err();
        assert_eq!(err.kind(), "engine");
        assert!(err.to_string().contains("twice"), "{err}");
    }

    #[tokio::test]
    async fn transport_errors_are_not_retried() {
        let llm = ScriptedLlm::new(vec![Err(AppError::Engine {
            engine: "ollama".into(),
            message: "not running".into(),
        })]);
        assert!(analyze(&llm, request(), &said(), &ENGLISH).await.is_err());
        assert_eq!(llm.requests.lock().unwrap().len(), 1);
    }

    /// Runs the real prompt and schema through a local Ollama model:
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_analysis -- --ignored --nocapture`.
    /// Prints the result for each sample; asserts only the clear-cut cases.
    #[tokio::test]
    #[ignore]
    async fn live_analysis() {
        use crate::llm::ollama::OllamaProvider;
        let p = OllamaProvider::new("http://localhost:11434").unwrap();
        let model = match std::env::var("YAPPA_TEST_MODEL") {
            Ok(m) => m,
            Err(_) => p.list_models().await.unwrap().remove(0).name,
        };
        let known = [KnownPattern {
            key: "be_with_verb".into(),
            description: "Extra or missing 'be' (I agree, she is tired)".into(),
        }];
        let samples = [
            // (tutor context, learner text, expect corrections?)
            ("Did you watch anything good lately?", SAID, true),
            (
                "What do you do on weekends?",
                "She don't like coffee, but I am agree that tea is nice.",
                true,
            ),
            (
                "What did you do last weekend?",
                "I went hiking with my brother and we had a great time.",
                false,
            ),
            (
                "Where are you from?",
                "I'm from Brazil, from a city called Curitiba, it's in the south.",
                false,
            ),
        ];
        let mut false_positives = 0;
        for (tutor, text, expect) in samples {
            let req = analysis_request(
                &profile("B1"),
                &model,
                &known,
                Some(tutor),
                &LearnerText::typed(text),
                ExplanationLanguage::Auto,
            )
            .unwrap();
            let a = analyze(&p, req, &LearnerText::typed(text), &ENGLISH)
                .await
                .unwrap();
            println!("\n=== {text}\n{a:#?}");
            if expect {
                assert!(!a.corrections.is_empty(), "missed mistakes in: {text}");
            } else if !a.corrections.is_empty() {
                false_positives += 1;
            }
        }
        assert_eq!(false_positives, 0, "flagged a correct sentence");
    }

    /// The real misheard sentence through local Ollama; prints the raw output
    /// (before validation) and what survives it.
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_misheard -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_misheard() {
        use crate::llm::ollama::OllamaProvider;
        let p = OllamaProvider::new("http://localhost:11434").unwrap();
        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let learner = misheard();
        let req = analysis_request(
            &profile("B1"),
            &model,
            &[],
            Some("What do you like to do in your free time?"),
            &learner,
            ExplanationLanguage::Auto,
        )
        .unwrap();
        println!("user message: {}", req.messages[1].content);
        let raw = p.chat_json(req, schema()).await.unwrap();
        println!("raw: {raw:#}");
        let a = parse(raw, &learner).unwrap();
        println!("kept: {:#?}", a.corrections);
        assert!(a.corrections.iter().all(|c| !c.original.contains("rain")));
    }

    /// (tutor context, learner text, one entry per mistake: the pattern keys
    /// that count as a hit, since a slip can honestly be filed under more
    /// than one). An empty list means the sentence is correct.
    type LiveSample = (
        &'static str,
        &'static str,
        &'static [&'static [&'static str]],
    );

    /// Runs `samples` in `target` through the real prompt and a local Ollama
    /// model (`YAPPA_TEST_MODEL`, default ornith:9b). Prints every result
    /// before failing, so one run shows the whole picture.
    async fn check_live_samples(target: &str, samples: &[LiveSample]) {
        use crate::llm::ollama::OllamaProvider;
        let p = OllamaProvider::new("http://localhost:11434").unwrap();
        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let profile = Profile {
            target_lang: target.into(),
            native_lang: "en".into(),
            ..profile("B1")
        };
        let pack = language::require(target).unwrap();
        let mut failures = Vec::new();
        for &(tutor, text, expected) in samples {
            let learner = LearnerText::typed(text);
            let req = analysis_request(
                &profile,
                &model,
                &[],
                Some(tutor),
                &learner,
                ExplanationLanguage::Auto,
            )
            .unwrap();
            let a = analyze(&p, req, &learner, &pack).await.unwrap();
            println!("\n=== {text}");
            let lemmas: Vec<&str> = a.vocabulary.iter().map(|v| v.lemma.as_str()).collect();
            let topics: Vec<&str> = a.topics.iter().map(|t| t.name.as_str()).collect();
            println!("  words {lemmas:?}, topics {topics:?}");
            for c in &a.corrections {
                println!(
                    "  [{}] \"{}\" → \"{}\" ({})",
                    c.pattern_key, c.original, c.suggestion, c.explanation
                );
            }
            let keys: Vec<&str> = a
                .corrections
                .iter()
                .map(|c| c.pattern_key.as_str())
                .collect();
            if expected.is_empty() && !keys.is_empty() {
                failures.push(format!("false positive {keys:?} in: {text}"));
            }
            for accepted in expected {
                if !keys.iter().any(|k| accepted.contains(k)) {
                    failures.push(format!(
                        "expected one of {accepted:?}, got {keys:?} in: {text}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    /// Spanish quality check (M6.9): six sentences with known mistakes and
    /// three correct ones.
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_es -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_es_analysis() {
        check_live_samples(
            "es",
            &[
                (
                    "¿Qué hiciste ayer?",
                    "Ayer yo ir al parque con mi amigos.",
                    &[&["verb_tense", "verb_conjugation"], &["number_agreement"]],
                ),
                // Known gap: both 9-12B models accept "mi oficina es en el
                // centro" (ser for location; ser en is right only for events).
                (
                    "¿A qué se dedica tu hermano?",
                    "Mi hermano está médico en un hospital grande de Bogotá.",
                    &[&["ser_estar"]],
                ),
                (
                    "¿Cómo es la casa de tu abuela?",
                    "La casa de mi abuela es muy bonito y tiene un jardín grande.",
                    &[&["gender_agreement"]],
                ),
                (
                    "Me alegra poder ayudarte con tu español.",
                    "Muchas gracias para tu ayuda, eres muy amable.",
                    &[&["por_para", "prepositions"]],
                ),
                (
                    "¿Qué animales te gustan?",
                    "Yo gusto mucho los perros, pero no los gatos.",
                    &[&["gustar_verbs"]],
                ),
                (
                    "¿Qué planes tienes para el fin de semana?",
                    "Quiero que tú vienes a mi fiesta el sábado.",
                    &[&["subjunctive"]],
                ),
                (
                    "¿Qué hiciste el fin de semana pasado?",
                    "Fui a la playa con mis amigos y comimos pescado frito.",
                    &[],
                ),
                (
                    "¿Qué tipo de películas te gustan?",
                    "Me gustan mucho las películas de terror, pero a mi hermana no le gustan nada.",
                    &[],
                ),
                (
                    "¿Cómo te sientes hoy?",
                    "Estoy un poco cansado porque ayer trabajé hasta muy tarde.",
                    &[],
                ),
            ],
        )
        .await;
    }

    /// Brazilian Portuguese quality check (M6.10), like `live_es_analysis`.
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_pt -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_pt_br_analysis() {
        check_live_samples(
            "pt-BR",
            &[
                (
                    "O que você fez ontem?",
                    "Ontem eu vou no mercado com meu amigos.",
                    &[&["verb_tense", "verb_conjugation"], &["number_agreement"]],
                ),
                (
                    "Onde você mora?",
                    "Eu moro em o centro, perto de a praia.",
                    &[&["preposition_contractions", "prepositions"]],
                ),
                (
                    "Como é a sua cidade?",
                    "A minha cidade é muito bonito e tranquilo.",
                    &[&["gender_agreement"]],
                ),
                // Known gap: ornith:9b misses "gosto muito cozinhar" (with
                // an adverb in between); gemma4:12b catches it.
                (
                    "Você gosta de cozinhar?",
                    "Sim, eu gosto cozinhar comida italiana nos fins de semana.",
                    &[&["verb_prepositions", "prepositions"]],
                ),
                (
                    "Quais são seus planos para as férias?",
                    "Espero que meus pais vêm me visitar em dezembro.",
                    &[&["subjunctive"]],
                ),
                (
                    "Como foi o seu fim de semana?",
                    "Foi ótimo! A gente foi pra praia e comeu peixe frito.",
                    &[],
                ),
                (
                    "Que tipo de música você curte?",
                    "Eu curto muito samba, mas meu irmão prefere rock.",
                    &[],
                ),
                (
                    "Tudo bem com você?",
                    "Tudo bem, só estou um pouco cansado porque trabalhei até tarde.",
                    &[],
                ),
            ],
        )
        .await;
    }

    /// Italian quality check (M6.11), like `live_es_analysis`.
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_it -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_it_analysis() {
        check_live_samples(
            "it",
            &[
                (
                    "Cosa hai fatto ieri sera?",
                    "Ieri sera ho andato al cinema con le mie amiche.",
                    &[&["auxiliary_essere_avere"]],
                ),
                (
                    "Dove hai lasciato le chiavi?",
                    "Le chiavi sono su il tavolo in la cucina.",
                    &[&["articulated_prepositions", "prepositions"]],
                ),
                (
                    "Com'è il tuo appartamento?",
                    "La mia casa è molto piccolo ma luminosa.",
                    &[&["gender_agreement"]],
                ),
                (
                    "Cosa hai comprato al supermercato?",
                    "Ho comprato lo pane, il latte e due bottiglie d'acqua.",
                    &[&["articles"]],
                ),
                (
                    "Che programmi hai per il fine settimana?",
                    "Voglio che tu vieni alla mia festa sabato sera.",
                    &[&["subjunctive"]],
                ),
                (
                    "Com'è andato il fine settimana?",
                    "Sabato sono andata al mare con mia sorella e abbiamo mangiato una pizza buonissima.",
                    &[],
                ),
                (
                    "Cosa ti piace fare nel tempo libero?",
                    "Mi piace molto leggere, soprattutto i romanzi gialli.",
                    &[],
                ),
                (
                    "Come stai oggi?",
                    "Oggi sono un po' stanco perché ieri ho lavorato fino a tardi.",
                    &[],
                ),
            ],
        )
        .await;
    }

    /// German quality check (M11.4), like `live_es_analysis`.
    /// `YAPPA_TEST_MODEL=gemma4:12b-mlx cargo test live_de -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_de_analysis() {
        check_live_samples(
            "de",
            &[
                (
                    "Was machst du morgen?",
                    "Morgen ich fahre nach Berlin.",
                    &[&["verb_second", "word_order"]],
                ),
                (
                    "Wie kommst du zur Arbeit?",
                    "Ich fahre jeden Tag mit den Bus zur Arbeit.",
                    &[&["preposition_case"]],
                ),
                (
                    "Warum ist Thomas heute nicht da?",
                    "Ich glaube, dass er ist krank.",
                    &[&["subordinate_word_order", "word_order"]],
                ),
                (
                    "Was hast du gestern Abend gemacht?",
                    "Gestern Abend habe ich ins Kino gegangen.",
                    &[&["auxiliary_haben_sein"]],
                ),
                (
                    "Wo wohnst du?",
                    "Ich wohne in Hamburg. Die Haus ist klein, aber schön.",
                    &[&["gender_agreement"]],
                ),
                (
                    "Wie war dein Wochenende?",
                    "Am Samstag bin ich mit meiner Schwester an den See gefahren und wir haben dort gegrillt.",
                    &[],
                ),
                (
                    "Was machst du gern in deiner Freizeit?",
                    "In meiner Freizeit lese ich gern, vor allem Krimis.",
                    &[],
                ),
                (
                    "Wie geht es dir heute?",
                    "Heute bin ich ein bisschen müde, weil ich gestern lange gearbeitet habe.",
                    &[],
                ),
            ],
        )
        .await;
    }
}
