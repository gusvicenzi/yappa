//! End-of-session summary (M4.8): a short, encouraging recap written by the
//! LLM after a session ends, saved in `sessions.summary`.
//!
//! It runs in the background worker (see `analysis_worker.rs`) once the
//! session's last messages are analyzed, so it can mention real corrections.

use futures::TryStreamExt;
use sqlx::SqlitePool;

use crate::db::analysis::corrections_for_session;
use crate::db::messages::{self, Role};
use crate::db::{profiles, sessions};
use crate::error::{AppError, AppResult};
use crate::llm::{ChatDelta, ChatMessage, ChatRequest, ChatRole, LlmProvider};
use crate::tutor::{prompt, sanitize};

/// Only the end of a long conversation is sent: enough to recap it.
const MAX_TRANSCRIPT_MESSAGES: usize = 40;
const MAX_LINE_CHARS: usize = 300;
const MAX_CORRECTIONS: usize = 12;
/// Longest summary we keep (characters); a runaway reply is cut here.
const MAX_SUMMARY_CHARS: usize = 1_200;
const TEMPERATURE: f32 = 0.3;

/// Write and save the summary of an ended session. Returns the summary.
pub async fn summarize_session(
    db: &SqlitePool,
    llm: &dyn LlmProvider,
    session_id: &str,
) -> AppResult<String> {
    let session = sessions::get(db, session_id).await?;
    // The session's language and its level (not the active language's).
    let profile = profiles::for_language(db, &session.profile_id, &session.target_lang).await?;
    let explain = crate::settings::load(db)
        .await?
        .analysis
        .explanation_language;

    let history = messages::list(db, session_id).await?;
    let start = history.len().saturating_sub(MAX_TRANSCRIPT_MESSAGES);
    let mut transcript = String::new();
    for m in &history[start..] {
        let who = match m.role {
            Role::User => "Learner",
            Role::Tutor => "Tutor",
            Role::System => continue,
        };
        transcript.push_str(&format!("{who}: {}\n", clip(&m.text, MAX_LINE_CHARS)));
    }

    let corrections = corrections_for_session(db, session_id).await?;
    let corrections_text = if corrections.is_empty() {
        "None.".to_string()
    } else {
        corrections
            .iter()
            .take(MAX_CORRECTIONS)
            .map(|c| {
                format!(
                    "- \"{}\" -> \"{}\" ({})",
                    c.original, c.suggestion, c.explanation
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let req = ChatRequest {
        model: session.llm_model.clone(),
        messages: vec![
            ChatMessage {
                role: ChatRole::System,
                content: prompt::session_summary_prompt(&profile, explain)?,
            },
            ChatMessage {
                role: ChatRole::User,
                content: format!(
                    "Conversation:\n{transcript}\nCorrections in the learner's messages:\n{corrections_text}"
                ),
            },
        ],
        temperature: Some(TEMPERATURE),
        // MAX_SUMMARY_CHARS is ~300 tokens; leave room, but never run away.
        max_tokens: Some(600),
    };
    let deltas: Vec<ChatDelta> = llm.chat_stream(req).await?.try_collect().await?;
    let raw: String = deltas.into_iter().map(|d| d.text).collect();
    let summary = clip(&sanitize::plain_text(&raw), MAX_SUMMARY_CHARS);
    if summary.is_empty() {
        return Err(AppError::Engine {
            engine: llm.id().into(),
            message: "the model returned an empty summary".into(),
        });
    }

    sessions::set_summary(db, session_id, &summary).await?;
    tracing::debug!(
        session_id,
        chars = summary.len(),
        prompt = prompt::SUMMARY_PROMPT_VERSION,
        "session summary saved"
    );
    Ok(summary)
}

/// At most `max` characters, cut at a character boundary.
fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", text[..i].trim_end()),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use futures::stream;

    use super::*;
    use crate::db::messages::NewMessage;
    use crate::db::sessions::tests::setup;
    use crate::llm::{ChatStream, ModelInfo};

    /// Records the request and replies with a fixed (markdown-y) summary.
    struct Recorder(Mutex<Option<ChatRequest>>);

    #[async_trait]
    impl LlmProvider for Recorder {
        fn id(&self) -> &'static str {
            "recorder"
        }
        async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat_stream(&self, req: ChatRequest) -> AppResult<ChatStream> {
            *self.0.lock().unwrap() = Some(req);
            let parts = ["**Great** chat ", "about movies! 🎬"];
            Ok(Box::pin(stream::iter(
                parts.map(|t| Ok(ChatDelta { text: t.into() })),
            )))
        }
        async fn chat_json(
            &self,
            _: ChatRequest,
            _: serde_json::Value,
        ) -> AppResult<serde_json::Value> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn sends_transcript_and_saves_plain_summary() {
        let (pool, s) = setup().await;
        for (role, text) in [
            (Role::Tutor, "What did you watch?"),
            (Role::User, "I watched a movie yesterday."),
        ] {
            messages::append(&pool, NewMessage::text(&s.id, role, text))
                .await
                .unwrap();
        }
        let llm = Recorder(Mutex::new(None));
        let summary = summarize_session(&pool, &llm, &s.id).await.unwrap();
        assert_eq!(summary, "Great chat about movies!");
        assert_eq!(
            sessions::get(&pool, &s.id)
                .await
                .unwrap()
                .summary
                .as_deref(),
            Some("Great chat about movies!")
        );

        let req = llm.0.lock().unwrap().take().unwrap();
        assert_eq!(req.model, "stub", "the session's model");
        assert!(req.messages[0].content.contains("summary"));
        let user = &req.messages[1].content;
        assert!(user.contains("Tutor: What did you watch?\nLearner: I watched a movie yesterday."));
        assert!(user.ends_with("Corrections in the learner's messages:\nNone."));
    }

    #[test]
    fn clips_long_text() {
        assert_eq!(clip("hello", 10), "hello");
        assert_eq!(clip("héllo world", 5), "héllo…");
    }

    /// A real summary from local Ollama:
    /// `YAPPA_TEST_MODEL=ornith:9b cargo test live_summary -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_summary() {
        use crate::db::{analysis, connect_in_memory};
        use crate::llm::ollama::OllamaProvider;
        use crate::tutor::analysis::{Analysis, Correction, CorrectionKind};
        use crate::tutor::patterns::PatternRule;

        let model = std::env::var("YAPPA_TEST_MODEL").unwrap_or_else(|_| "ornith:9b".into());
        let pool = connect_in_memory().await.unwrap();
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
        let turns = [
            (Role::Tutor, "Hi! What did you do last weekend?"),
            (Role::User, "Last weekend I go to the beach with my sister."),
            (Role::Tutor, "That sounds lovely! Did you swim?"),
            (
                Role::User,
                "Yes, we swam a lot, but she don't like cold water.",
            ),
            (
                Role::Tutor,
                "Ha, cold water can be a shock! What else did you do there?",
            ),
            (
                Role::User,
                "We ate fish in a small restaurant near the sea. It was delicious.",
            ),
        ];
        let mut user_ids = vec![];
        for (role, text) in turns {
            let m = messages::append(&pool, NewMessage::text(&s.id, role, text))
                .await
                .unwrap();
            if role == Role::User {
                user_ids.push(m.id);
            }
        }
        let fix = |original: &str, suggestion: &str, key: &str, why: &str| Analysis {
            corrections: vec![Correction {
                kind: CorrectionKind::Grammar,
                original: original.into(),
                suggestion: suggestion.into(),
                explanation: why.into(),
                severity: 2,
                pattern_key: key.into(),
                pattern_description: key.into(),
            }],
            ..Analysis::default()
        };
        let rule = PatternRule::default();
        analysis::save(
            &pool,
            &user_ids[0],
            &fix(
                "Last weekend I go",
                "Last weekend I went",
                "verb_tense",
                "Use the past simple for last weekend.",
            ),
            &rule,
        )
        .await
        .unwrap();
        analysis::save(
            &pool,
            &user_ids[1],
            &fix(
                "she don't like",
                "she doesn't like",
                "third_person_s",
                "Use doesn't with she.",
            ),
            &rule,
        )
        .await
        .unwrap();
        analysis::save(&pool, &user_ids[2], &Analysis::default(), &rule)
            .await
            .unwrap();
        sessions::end(&pool, &s.id).await.unwrap();

        let llm = OllamaProvider::new("http://localhost:11434").unwrap();
        let summary = summarize_session(&pool, &llm, &s.id).await.unwrap();
        println!("\n{summary}\n");
        assert!(summary.len() > 40);
    }
}
