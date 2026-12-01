//! Runs one conversation turn: save the learner's message, stream the
//! tutor's reply, save it. Knows nothing about Tauri; events go out through
//! a plain callback so this can be unit-tested with the stub LLM.

use std::time::Instant;

use futures::StreamExt;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::db::messages::{self, Message, NewMessage, Role};
use crate::db::{profiles, sessions};
use crate::error::{AppError, AppResult};
use crate::llm::{ChatMessage, ChatRequest, ChatRole, LlmProvider};
use crate::tutor::{prompt, sanitize};

/// Longest learner message we accept (characters).
pub const MAX_USER_TEXT: usize = 2_000;

/// How many past messages we send to the model. Keeps prompts small and fast
/// for local models; older context matters little for small talk.
const HISTORY_LIMIT: usize = 30;

const TEMPERATURE: f32 = 0.7;

/// Streamed to the UI during a turn (a tagged union on the TS side:
/// `{ type: "tutorDelta", text: "..." }`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TurnEvent {
    /// The learner's message was saved.
    UserMessage { message: Message },
    /// A chunk of the tutor's reply.
    TutorDelta { text: String },
    /// The full tutor reply was saved.
    TurnDone { message: Message },
}

/// Run a typed turn. `emit` is called for every event, in order.
///
/// Rust note: `impl Fn(TurnEvent)` accepts any closure with that signature,
/// like a `(e: TurnEvent) => void` callback parameter in TS.
pub async fn text_turn(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    session_id: &str,
    text: &str,
    emit: impl Fn(TurnEvent),
) -> AppResult<Message> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::Invalid("message is empty".into()));
    }
    if text.chars().count() > MAX_USER_TEXT {
        return Err(AppError::Invalid(format!(
            "message is too long (max {MAX_USER_TEXT} characters)"
        )));
    }

    let session = sessions::get(db, session_id).await?;
    if session.ended_at.is_some() {
        return Err(AppError::Invalid("this session has ended".into()));
    }
    let profile = profiles::get(db, &session.profile_id).await?;

    let user_msg = messages::append(db, NewMessage::text(session_id, Role::User, text)).await?;
    emit(TurnEvent::UserMessage {
        message: user_msg.clone(),
    });

    let history = messages::list(db, session_id).await?;
    let mut chat = vec![ChatMessage {
        role: ChatRole::System,
        content: prompt::tutor_system_prompt(&profile)?,
    }];
    chat.extend(to_chat_history(&history));

    let started = Instant::now();
    let mut first_token_ms: Option<i64> = None;
    let mut reply = String::new();

    let mut stream = llm
        .chat_stream(ChatRequest {
            model: session.llm_model.clone(),
            messages: chat,
            temperature: Some(TEMPERATURE),
        })
        .await?;
    while let Some(delta) = stream.next().await {
        let delta = delta?;
        first_token_ms.get_or_insert_with(|| started.elapsed().as_millis() as i64);
        reply.push_str(&delta.text);
        emit(TurnEvent::TutorDelta { text: delta.text });
    }

    // Streamed deltas are shown raw; the saved (and later spoken) reply is
    // cleaned of any markdown/emojis the model added despite the prompt.
    let reply = sanitize::plain_text(&reply);
    if reply.is_empty() {
        return Err(AppError::Engine {
            engine: llm.id().into(),
            message: "the model returned an empty reply".into(),
        });
    }

    // `latency_ms` = time to the first token: what the learner feels as the
    // tutor's reaction time.
    let mut tutor = NewMessage::text(session_id, Role::Tutor, &reply);
    tutor.latency_ms = first_token_ms;
    let tutor_msg = messages::append(db, tutor).await?;
    tracing::debug!(
        session_id,
        first_token_ms,
        total_ms = started.elapsed().as_millis() as u64,
        prompt = prompt::TUTOR_PROMPT_VERSION,
        "tutor reply saved"
    );
    emit(TurnEvent::TurnDone {
        message: tutor_msg.clone(),
    });
    Ok(tutor_msg)
}

/// The last `HISTORY_LIMIT` user/tutor messages as chat messages.
fn to_chat_history(history: &[Message]) -> Vec<ChatMessage> {
    let start = history.len().saturating_sub(HISTORY_LIMIT);
    history[start..]
        .iter()
        .filter_map(|m| {
            let role = match m.role {
                Role::User => ChatRole::User,
                Role::Tutor => ChatRole::Assistant,
                Role::System => return None,
            };
            Some(ChatMessage {
                role,
                content: m.text.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::db::sessions::tests::setup;
    use crate::llm::stub::{STUB_REPLY, StubLlm};

    #[tokio::test]
    async fn saves_both_messages_and_streams_events() {
        let (pool, s) = setup().await;
        let events = Mutex::new(Vec::new());
        let tutor = text_turn(&pool, &StubLlm, &s.id, "  I goes to the park  ", |e| {
            events.lock().unwrap().push(e)
        })
        .await
        .unwrap();

        assert_eq!(tutor.text, STUB_REPLY);
        assert_eq!(tutor.role, Role::Tutor);
        assert!(tutor.latency_ms.is_some());

        let events = events.into_inner().unwrap();
        let TurnEvent::UserMessage { message } = &events[0] else {
            panic!("first event should be the user message");
        };
        assert_eq!(message.text, "I goes to the park", "input is trimmed");
        let streamed: String = events
            .iter()
            .filter_map(|e| match e {
                TurnEvent::TutorDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(streamed, STUB_REPLY);
        assert_eq!(events.last(), Some(&TurnEvent::TurnDone { message: tutor }));

        let saved = messages::list(&pool, &s.id).await.unwrap();
        assert_eq!(saved.len(), 2);
    }

    #[tokio::test]
    async fn rejects_empty_text_and_ended_sessions() {
        let (pool, s) = setup().await;
        let err = text_turn(&pool, &StubLlm, &s.id, "   ", |_| {}).await;
        assert_eq!(err.unwrap_err().kind(), "invalid");

        sessions::end(&pool, &s.id).await.unwrap();
        let err = text_turn(&pool, &StubLlm, &s.id, "hello", |_| {}).await;
        assert_eq!(err.unwrap_err().kind(), "invalid");
        assert!(messages::list(&pool, &s.id).await.unwrap().is_empty());
    }

    /// Full turn against a real local Ollama with the real prompt:
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_text_turn -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_text_turn() {
        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let pool = crate::db::connect_in_memory().await.unwrap();
        let profile = profiles::ensure_default(&pool).await.unwrap();
        let s = sessions::create(
            &pool,
            sessions::NewSession {
                profile_id: &profile.id,
                target_lang: "en",
                llm_provider: "ollama",
                llm_model: &model,
            },
        )
        .await
        .unwrap();
        let llm = crate::llm::ollama::OllamaProvider::new("http://localhost:11434").unwrap();
        for text in [
            "Hi! Yesterday I goes to the park with my dog.",
            "He name is Max, he very happy.",
        ] {
            let reply = text_turn(&pool, &llm, &s.id, text, |_| {}).await.unwrap();
            println!(
                "> {text}\n< {} ({} ms to first token)",
                reply.text,
                reply.latency_ms.unwrap()
            );
            assert!(reply.text.contains('?'), "should end with a question");
        }
    }

    #[test]
    fn history_maps_roles_and_is_capped() {
        let mk = |seq: i64, role: Role| Message {
            id: seq.to_string(),
            session_id: "s".into(),
            seq,
            role,
            text: format!("m{seq}"),
            audio_path: None,
            stt_engine: None,
            stt_avg_confidence: None,
            latency_ms: None,
            analysis_status: "none".into(),
            created_at: String::new(),
        };
        let msgs: Vec<Message> = (1..=40)
            .map(|i| mk(i, if i % 2 == 1 { Role::User } else { Role::Tutor }))
            .collect();
        let chat = to_chat_history(&msgs);
        assert_eq!(chat.len(), HISTORY_LIMIT);
        assert_eq!(chat[0].content, "m11");
        assert_eq!(chat.last().unwrap().role, ChatRole::Assistant);
    }
}
