//! Translates a tutor message, or one word of it, into the learner's native
//! language (M12), with the conversation's own model. Nothing is stored: the
//! UI keeps translations while the app runs.

use std::ops::Range;
use std::time::Duration;

use serde::Deserialize;
use sqlx::SqlitePool;

use crate::db::messages::{self, Role};
use crate::db::profiles::{self, Profile};
use crate::db::sessions;
use crate::error::{AppError, AppResult};
use crate::llm::{ChatMessage, ChatRequest, ChatRole, LlmProvider};
use crate::tutor::prompt;

/// The learner is waiting, so give up well before the HTTP timeout. Long
/// enough for Ollama to load the model first.
const DEADLINE: Duration = Duration::from_secs(30);
/// A tutor reply is at most 400 tokens; some languages need more for the same text.
const MESSAGE_MAX_TOKENS: u32 = 600;
const WORD_MAX_TOKENS: u32 = 60;

/// Translate a whole tutor message.
pub async fn translate_message(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    message_id: &str,
) -> AppResult<String> {
    let source = load(db, message_id).await?;
    let system = prompt::translate_message_prompt(&source.profile)?;
    ask(llm, source.model, system, source.text, MESSAGE_MAX_TOKENS).await
}

/// The meaning of one word of a tutor message, as it is used there. `start`
/// and `end` are JavaScript string offsets, so a repeated word is unambiguous.
pub async fn translate_word(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    message_id: &str,
    start: usize,
    end: usize,
) -> AppResult<String> {
    let source = load(db, message_id).await?;
    let system = prompt::translate_word_prompt(&source.profile)?;
    let marked = mark_word(&source.text, start, end)
        .ok_or_else(|| AppError::Invalid(format!("no word at {start}..{end}")))?;
    ask(llm, source.model, system, marked, WORD_MAX_TOKENS).await
}

struct Source {
    text: String,
    /// The conversation's model: most likely loaded already.
    model: String,
    profile: Profile,
}

async fn load(db: &SqlitePool, message_id: &str) -> AppResult<Source> {
    let message = messages::get(db, message_id).await?;
    if message.role != Role::Tutor {
        return Err(AppError::Invalid(
            "only tutor messages can be translated".into(),
        ));
    }
    let session = sessions::get(db, &message.session_id).await?;
    // The session's language, not the active one.
    let profile = profiles::for_language(db, &session.profile_id, &session.target_lang).await?;
    Ok(Source {
        text: message.text,
        model: session.llm_model,
        profile,
    })
}

#[derive(Deserialize)]
struct Reply {
    translation: String,
}

async fn ask(
    llm: &dyn LlmProvider,
    model: String,
    system: String,
    text: String,
    max_tokens: u32,
) -> AppResult<String> {
    let engine_err = |message: String| AppError::Engine {
        engine: llm.id().into(),
        message,
    };
    let req = ChatRequest {
        model,
        messages: vec![
            ChatMessage {
                role: ChatRole::System,
                content: system,
            },
            ChatMessage {
                role: ChatRole::User,
                content: text,
            },
        ],
        temperature: Some(0.0),
        max_tokens: Some(max_tokens),
    };
    // JSON keeps the model from wrapping the translation in chatter.
    let schema = serde_json::json!({
        "type": "object",
        "properties": { "translation": { "type": "string" } },
        "required": ["translation"],
    });
    let value = tokio::time::timeout(DEADLINE, llm.chat_json(req, schema))
        .await
        .map_err(|_| engine_err("the translation took too long and was stopped".into()))?
        .map_err(|e| match e {
            AppError::Json(_) => engine_err("the model gave an unusable translation".into()),
            other => other,
        })?;
    let translation = serde_json::from_value::<Reply>(value)
        .map(|r| r.translation.trim().to_string())
        .unwrap_or_default();
    if translation.is_empty() {
        return Err(engine_err("the model returned no translation".into()));
    }
    Ok(translation)
}

/// `text` with the word at `start..end` written as `[[word]]`, or `None`
/// when there is no such word.
fn mark_word(text: &str, start: usize, end: usize) -> Option<String> {
    let Range { start, end } = byte_range(text, start, end)?;
    let word = &text[start..end];
    if word.trim().is_empty() {
        return None;
    }
    Some(format!("{}[[{word}]]{}", &text[..start], &text[end..]))
}

/// Turn JavaScript string offsets into byte offsets.
///
/// Rust note: JS counts UTF-16 units ("é" is 1, "🎉" is 2), while Rust strings
/// are UTF-8 and are sliced by byte ("é" is 2, "🎉" is 4). Slicing in the
/// middle of a character panics, so only character boundaries are accepted.
fn byte_range(text: &str, start: usize, end: usize) -> Option<Range<usize>> {
    let to_byte = |offset: usize| {
        let mut units = 0;
        for (i, c) in text.char_indices() {
            if units >= offset {
                return (units == offset).then_some(i);
            }
            units += c.len_utf16();
        }
        (units == offset).then_some(text.len())
    };
    let range = to_byte(start)?..to_byte(end)?;
    (range.start < range.end).then_some(range)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use serde_json::{Value, json};

    use super::*;
    use crate::db::messages::NewMessage;
    use crate::db::sessions::tests::setup;
    use crate::llm::{ChatStream, ModelInfo};

    /// Records the request and gives a fixed reply.
    struct Recorder {
        reply: Value,
        request: Mutex<Option<ChatRequest>>,
    }

    impl Recorder {
        fn new(reply: Value) -> Self {
            Self {
                reply,
                request: Mutex::new(None),
            }
        }
        fn request(&self) -> ChatRequest {
            self.request.lock().unwrap().take().expect("a request")
        }
    }

    #[async_trait]
    impl LlmProvider for Recorder {
        fn id(&self) -> &'static str {
            "recorder"
        }
        async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat_stream(&self, _: ChatRequest) -> AppResult<ChatStream> {
            unimplemented!()
        }
        async fn chat_json(&self, req: ChatRequest, _: Value) -> AppResult<Value> {
            *self.request.lock().unwrap() = Some(req);
            Ok(self.reply.clone())
        }
    }

    /// An English session of a Portuguese speaker with one message.
    async fn message(role: Role, text: &str) -> (SqlitePool, String) {
        let (pool, s) = setup().await;
        profiles::update(&pool, &s.profile_id, "pt", "B1")
            .await
            .unwrap();
        let m = messages::append(&pool, NewMessage::text(&s.id, role, text))
            .await
            .unwrap();
        (pool, m.id)
    }

    #[tokio::test]
    async fn translates_a_message_with_the_sessions_model() {
        let (pool, id) = message(Role::Tutor, "How are you?").await;
        let llm = Recorder::new(json!({ "translation": " Como você está? " }));
        let t = translate_message(&pool, &llm, &id).await.unwrap();
        assert_eq!(t, "Como você está?");
        let req = llm.request();
        assert_eq!(req.model, "stub");
        assert!(req.messages[0].content.contains("into Portuguese"));
        assert_eq!(req.messages[1].content, "How are you?");
    }

    #[tokio::test]
    async fn marks_the_clicked_occurrence_of_a_word() {
        let (pool, id) = message(Role::Tutor, "I can open a can.").await;
        let llm = Recorder::new(json!({ "translation": "lata" }));
        let t = translate_word(&pool, &llm, &id, 13, 16).await.unwrap();
        assert_eq!(t, "lata");
        assert_eq!(llm.request().messages[1].content, "I can open a [[can]].");

        let err = translate_word(&pool, &llm, &id, 13, 99).await.unwrap_err();
        assert_eq!(err.kind(), "invalid");
    }

    #[tokio::test]
    async fn rejects_learner_messages_and_empty_translations() {
        let llm = Recorder::new(json!({ "translation": "  " }));
        let (pool, id) = message(Role::User, "I goed home").await;
        let err = translate_message(&pool, &llm, &id).await.unwrap_err();
        assert_eq!(err.kind(), "invalid");

        let (pool, id) = message(Role::Tutor, "Hi!").await;
        let err = translate_message(&pool, &llm, &id).await.unwrap_err();
        assert_eq!(err.kind(), "engine");
        let err = translate_message(&pool, &Recorder::new(json!({})), &id)
            .await
            .unwrap_err();
        assert_eq!(err.kind(), "engine");
    }

    #[test]
    fn converts_javascript_offsets() {
        // JS: "🎉" is 2 units, "ä" and "ß" are 1 each.
        let text = "🎉 Schöne Grüße!";
        assert_eq!(
            mark_word(text, 3, 9).as_deref(),
            Some("🎉 [[Schöne]] Grüße!")
        );
        assert_eq!(
            mark_word(text, 10, 15).as_deref(),
            Some("🎉 Schöne [[Grüße]]!")
        );
        assert_eq!(mark_word("Haus", 0, 4).as_deref(), Some("[[Haus]]"));
        assert_eq!(mark_word(text, 1, 9), None, "inside the emoji");
        assert_eq!(mark_word(text, 9, 10), None, "a space");
        assert_eq!(mark_word(text, 9, 3), None);
        assert_eq!(mark_word(text, 3, 3), None);
        assert_eq!(mark_word(text, 10, 99), None);
    }

    /// Quality check with a local model: prints each translation and its
    /// time, and checks the words that have only a few right answers.
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_translate -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_translate() {
        use crate::llm::ollama::OllamaProvider;
        use std::time::Instant;

        // (target, native, message, [(text before the word, word, accepted)])
        type Word = (&'static str, &'static str, &'static [&'static str]);
        let samples: &[(&str, &str, &str, &[Word])] = &[
            (
                "en",
                "pt",
                "That must have cost an arm and a leg! Can you open the can without a tool?",
                &[
                    ("Can you open the ", "can", &["lata", "latinha"]),
                    // Known gaps (printed, not checked): ornith:9b mixes up the
                    // two "can"s, and both models translate one word of an
                    // idiom literally.
                    ("", "Can", &[]),
                    ("cost an ", "arm", &[]),
                ],
            ),
            (
                "es",
                "en",
                "¡Qué guay! ¿Y qué tiempo hizo mientras estabas en la playa?",
                &[
                    ("¿Y qué ", "tiempo", &["weather"]),
                    ("", "playa", &["beach"]),
                ],
            ),
            (
                "it",
                "en",
                "In bocca al lupo per l'esame! Hai già comprato i biglietti?",
                &[
                    ("per ", "l'esame", &["the exam", "exam"]),
                    ("", "biglietti", &["tickets", "the tickets"]),
                ],
            ),
            (
                "pt-BR",
                "en",
                "Que saudade da praia! Você costuma ficar na casa de alguém?",
                &[("", "costuma", &["usually", "tend to", "do you usually"])],
            ),
            (
                "de",
                "pt",
                "Ich sitze gern auf der Bank im Park. Wann fährt dein Zug morgen ab?",
                &[
                    ("auf der ", "Bank", &["banco"]),
                    ("", "fährt", &["parte", "sai", "viaja"]),
                    ("morgen ", "ab", &["parte", "sai", "partir"]),
                    ("Zug ", "morgen", &["amanhã"]),
                ],
            ),
        ];

        let llm = OllamaProvider::new("http://localhost:11434").unwrap();
        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let mut failures = Vec::new();
        for &(target, native, text, words) in samples {
            let pool = crate::db::connect_in_memory().await.unwrap();
            let profile = profiles::ensure_default(&pool).await.unwrap();
            profiles::update(&pool, &profile.id, native, "B1")
                .await
                .unwrap();
            let s = sessions::create(
                &pool,
                sessions::NewSession {
                    profile_id: &profile.id,
                    target_lang: target,
                    llm_provider: "ollama",
                    llm_model: &model,
                },
            )
            .await
            .unwrap();
            let m = messages::append(&pool, NewMessage::text(&s.id, Role::Tutor, text))
                .await
                .unwrap();

            let t0 = Instant::now();
            let t = translate_message(&pool, &llm, &m.id).await.unwrap();
            println!("\n=== {text}\n  {t} ({} ms)", t0.elapsed().as_millis());
            if !t.ends_with('?') {
                failures.push(format!("not a question any more: {t}"));
            }
            for &(before, word, accepted) in words {
                let at = text.find(&format!("{before}{word}")).unwrap() + before.len();
                let start = text[..at].encode_utf16().count();
                let end = start + word.encode_utf16().count();
                let t0 = Instant::now();
                let t = translate_word(&pool, &llm, &m.id, start, end)
                    .await
                    .unwrap();
                println!("  {word} = {t} ({} ms)", t0.elapsed().as_millis());
                if !accepted.is_empty() && !accepted.contains(&t.to_lowercase().as_str()) {
                    failures.push(format!("{word}: expected one of {accepted:?}, got {t}"));
                }
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }
}
