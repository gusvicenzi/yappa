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
use crate::tutor::prompt;

pub const MAX_CORRECTIONS: usize = 8;
pub const MAX_TOPICS: usize = 3;
pub const MAX_VOCABULARY: usize = 20;
/// Caps for `original` / `suggestion`; longer text is cut, not rejected.
const MAX_SNIPPET_CHARS: usize = 300;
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
    /// Dictionary form, lowercase ("go", not "went").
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

/// Parse and validate raw model output for `user_text`.
///
/// Hard errors (the caller retries): shape/enum mismatch, empty fields,
/// severity out of range, unusable pattern key. Soft fixes (silently
/// applied): trimming, length caps, lowercase lemmas, de-duplication,
/// dropping vocabulary whose `word` the learner never said, and
/// dropping corrections that change nothing or quote words the learner never
/// said (a hallucinated quote can't be shown against the message).
pub fn parse(value: Value, user_text: &str) -> Result<Analysis, String> {
    let raw: Analysis = serde_json::from_value(value).map_err(|e| e.to_string())?;
    validate(raw, user_text)
}

fn validate(raw: Analysis, user_text: &str) -> Result<Analysis, String> {
    let said = normalize_text(user_text);
    let mut corrections: Vec<Correction> = Vec::new();
    for (i, c) in raw.corrections.into_iter().enumerate() {
        let original = c.original.trim();
        let suggestion = c.suggestion.trim();
        let explanation = c.explanation.trim();
        let description = c.pattern_description.trim();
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
        if norm_original == normalize_text(suggestion) || !said.contains(&norm_original) {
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
        let name = truncate(&t.name.trim().to_lowercase(), MAX_NAME_CHARS);
        if !name.is_empty() && !topics.iter().any(|k| k.name == name) {
            topics.push(Topic {
                name,
                category: t.category,
            });
        }
    }
    topics.truncate(MAX_TOPICS);

    let mut vocabulary: Vec<VocabItem> = Vec::new();
    for v in raw.vocabulary {
        let lemma = truncate(&v.lemma.trim().to_lowercase(), MAX_NAME_CHARS);
        let word = normalize_text(&v.word);
        // Pad with spaces so "go" matches the word "go", not "going".
        if lemma.is_empty()
            || word.is_empty()
            || !format!(" {said} ").contains(&format!(" {word} "))
        {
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
    learner_text: &str,
) -> AppResult<ChatRequest> {
    let system = prompt::analysis_system_prompt(profile, learner_patterns)?;
    let mut user = String::new();
    if let Some(tutor) = tutor_context.map(str::trim).filter(|t| !t.is_empty()) {
        user.push_str(&format!(
            "The tutor had just said (context only, do not analyze): \"{tutor}\"\n"
        ));
    }
    user.push_str(&format!("Learner: \"{}\"", learner_text.trim()));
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
    user_text: &str,
) -> AppResult<Analysis> {
    let schema = schema();
    let mut last_error = String::new();
    for attempt in 1..=2 {
        match llm.chat_json(req.clone(), schema.clone()).await {
            Ok(value) => {
                let reply = value.to_string();
                match parse(value, user_text) {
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

/// Lowercase, keep letters/digits/apostrophes, collapse the rest to single
/// spaces. Used to compare quotes with what Whisper transcribed, ignoring
/// punctuation and case ("She don't" matches "she don't,").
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

    const SAID: &str = "Yesterday she don't like the movie, so I am agree with her.";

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
            SAID,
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
        assert_eq!(parse(json!({}), SAID).unwrap(), Analysis::default());
    }

    #[test]
    fn rejects_bad_shape_enum_and_fields() {
        let mut bad_kind = correction("she don't", "she didn't", "k");
        bad_kind["kind"] = json!("spelling");
        assert!(parse(output(vec![bad_kind]), SAID).is_err());

        let mut bad_sev = correction("she don't", "she didn't", "k");
        bad_sev["severity"] = json!(5);
        assert!(
            parse(output(vec![bad_sev]), SAID)
                .unwrap_err()
                .contains("severity")
        );

        let empty = correction("she don't", "  ", "k");
        assert!(
            parse(output(vec![empty]), SAID)
                .unwrap_err()
                .contains("suggestion")
        );

        let bad_key = correction("she don't", "she didn't", "  -- ");
        assert!(
            parse(output(vec![bad_key]), SAID)
                .unwrap_err()
                .contains("pattern_key")
        );

        assert!(parse(json!({ "corrections": "none" }), SAID).is_err());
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
            SAID,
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
        let a = parse(v, &text).unwrap();
        assert_eq!(
            a.corrections[0].explanation.chars().count(),
            MAX_EXPLANATION_CHARS
        );
        assert_eq!(a.vocabulary.len(), MAX_VOCABULARY);
    }

    #[test]
    fn merges_duplicate_lemmas() {
        let v = json!({ "vocabulary": [
            { "word": "agree", "lemma": "agree", "misused": false },
            { "word": "Agree", "lemma": "Agree ", "misused": true }
        ]});
        let a = parse(v, SAID).unwrap();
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
        let a = parse(v, SAID).unwrap();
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
            " I goed home. ",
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

        let req = analysis_request(&profile("B1"), "m", &[], Some("  "), "Hi").unwrap();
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
        let a = analyze(&llm, request(), SAID).await.unwrap();
        assert_eq!(a.corrections.len(), 1);

        let reqs = llm.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        let retry = &reqs[1].messages;
        assert_eq!(retry.len(), 3, "original + bad reply + feedback");
        assert_eq!(retry[1].role, ChatRole::Assistant);
        assert!(retry[2].content.contains("severity"));
    }

    #[tokio::test]
    async fn gives_up_after_two_invalid_outputs() {
        let llm = ScriptedLlm::new(vec![Err(not_json()), Err(not_json())]);
        let err = analyze(&llm, request(), SAID).await.unwrap_err();
        assert_eq!(err.kind(), "engine");
        assert!(err.to_string().contains("twice"), "{err}");
    }

    #[tokio::test]
    async fn transport_errors_are_not_retried() {
        let llm = ScriptedLlm::new(vec![Err(AppError::Engine {
            engine: "ollama".into(),
            message: "not running".into(),
        })]);
        assert!(analyze(&llm, request(), SAID).await.is_err());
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
            let req = analysis_request(&profile("B1"), &model, &known, Some(tutor), text).unwrap();
            let a = analyze(&p, req, text).await.unwrap();
            println!("\n=== {text}\n{a:#?}");
            if expect {
                assert!(!a.corrections.is_empty(), "missed mistakes in: {text}");
            } else if !a.corrections.is_empty() {
                false_positives += 1;
            }
        }
        assert_eq!(false_positives, 0, "flagged a correct sentence");
    }
}
