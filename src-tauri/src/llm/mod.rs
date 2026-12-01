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

use crate::error::AppResult;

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
    #[allow(dead_code)] // first caller in M4
    async fn chat_json(
        &self,
        req: ChatRequest,
        schema: serde_json::Value,
    ) -> AppResult<serde_json::Value>;
}
