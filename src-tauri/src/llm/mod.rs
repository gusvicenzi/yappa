//! LLM providers behind the `LlmProvider` trait.
//!
//! Rust note: we store providers as `Arc<dyn LlmProvider>` (a shared pointer to
//! "any type implementing this trait", like holding an interface in TS). Plain
//! `async fn` in a trait can't be used through `dyn` yet, so `#[async_trait]`
//! rewrites each async method to return a boxed future, which makes it work.

pub mod ollama;
pub mod stub;

use async_trait::async_trait;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorPayload};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    /// Stop after this many tokens (Ollama's `num_predict`). A cap keeps a
    /// runaway generation from holding the local model, which serves one
    /// request at a time, so the tutor's next reply would wait behind it.
    pub max_tokens: Option<u32>,
}

/// One streamed chunk of the model's reply.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatDelta {
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub name: String,
    pub size_bytes: Option<u64>,
    pub family: Option<String>,
    /// e.g. "9B"
    pub parameter_size: Option<String>,
}

/// A stream of deltas, like `AsyncIterable<Result<ChatDelta>>` in TS.
/// `'static` means the stream owns everything it needs (no borrowed data),
/// so it can be moved into a background task.
pub type ChatStream = BoxStream<'static, AppResult<ChatDelta>>;

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Stable id stored in settings and in `sessions.llm_provider`.
    fn id(&self) -> &'static str;

    async fn list_models(&self) -> AppResult<Vec<ModelInfo>>;

    /// Stream the assistant reply token by token.
    async fn chat_stream(&self, req: ChatRequest) -> AppResult<ChatStream>;

    /// Ask for JSON that matches `schema` (used by correction analysis, M4).
    async fn chat_json(
        &self,
        req: ChatRequest,
        schema: serde_json::Value,
    ) -> AppResult<serde_json::Value>;
}

/// Whether the active LLM provider answers (M5.6). The UI shows a
/// "not running" banner with a Retry button while `reachable` is false.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmStatus {
    pub provider: String,
    pub reachable: bool,
    /// Chat models the provider offers (0 when unreachable).
    pub model_count: usize,
    /// Why it's unreachable, e.g. Ollama isn't running at that address.
    pub error: Option<ErrorPayload>,
}

/// Probe the provider by listing its models. Any failure counts as
/// unreachable: the app can't chat either way.
///
/// Rust note: `&dyn LlmProvider` borrows "some provider" without owning it;
/// an `Arc<dyn LlmProvider>` turns into one automatically with `&*arc`.
pub async fn check_status(llm: &dyn LlmProvider) -> LlmStatus {
    let provider = llm.id().to_string();
    match llm.list_models().await {
        Ok(models) => LlmStatus {
            provider,
            reachable: true,
            model_count: models.len(),
            error: None,
        },
        Err(e) => LlmStatus {
            provider,
            reachable: false,
            model_count: 0,
            error: Some({
                let mut payload = ErrorPayload::from(&e);
                // Show the provider's own message, without the "engine:" prefix.
                if let AppError::Engine { message, .. } = e {
                    payload.message = message;
                }
                payload
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::ollama::OllamaProvider;
    use crate::llm::stub::StubLlm;

    #[tokio::test]
    async fn stub_is_reachable() {
        let status = check_status(&StubLlm).await;
        assert!(status.reachable);
        assert_eq!(status.provider, "stub");
        assert_eq!(status.model_count, 1);
        assert!(status.error.is_none());
    }

    #[tokio::test]
    async fn closed_port_is_unreachable() {
        // Port 9 ("discard") is closed on normal machines.
        let p = OllamaProvider::new("http://127.0.0.1:9").unwrap();
        let status = check_status(&p).await;
        assert!(!status.reachable);
        assert_eq!(status.provider, "ollama");
        assert!(status.error.unwrap().message.contains("isn't running"));
    }
}
