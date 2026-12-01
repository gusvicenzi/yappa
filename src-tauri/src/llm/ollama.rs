//! Local Ollama provider (`http://localhost:11434` by default).
//!
//! API reference: https://github.com/ollama/ollama/blob/main/docs/api.md

use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;

use super::{ChatRequest, ChatStream, LlmProvider, ModelInfo};
use crate::error::{AppError, AppResult};

pub const ID: &str = "ollama";

pub struct OllamaProvider {
    client: reqwest::Client,
    base_url: String,
}

impl OllamaProvider {
    pub fn new(base_url: &str) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .build()
            .map_err(|e| engine_err(format!("could not create HTTP client: {e}")))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    /// Turn a transport error into a friendly message (the common case is
    /// simply that Ollama isn't running).
    fn transport_err(&self, e: reqwest::Error) -> AppError {
        if e.is_connect() {
            engine_err(format!(
                "Ollama isn't running at {}. Open the Ollama app or run `ollama serve`.",
                self.base_url
            ))
        } else if e.is_timeout() {
            engine_err(format!("request to Ollama timed out: {e}"))
        } else {
            engine_err(format!("request to Ollama failed: {e}"))
        }
    }
}

/// Non-2xx responses carry `{"error": "..."}`; surface that text.
async fn error_from_response(resp: reqwest::Response) -> AppError {
    #[derive(Deserialize)]
    struct ErrorBody {
        error: String,
    }
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let message = serde_json::from_str::<ErrorBody>(&text)
        .map(|b| b.error)
        .unwrap_or_else(|_| format!("HTTP {status}: {text}"));
    engine_err(message)
}

pub(crate) fn engine_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: ID.into(),
        message: message.into(),
    }
}

// ----- /api/tags ---------------------------------------------------------

#[derive(Deserialize)]
struct TagsResponse {
    models: Vec<TagModel>,
}

#[derive(Deserialize)]
struct TagModel {
    name: String,
    size: Option<u64>,
    #[serde(default)]
    details: TagDetails,
    /// Newer Ollama versions list what a model can do ("completion",
    /// "embedding", "audio", ...). Absent on older versions.
    capabilities: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
struct TagDetails {
    family: Option<String>,
    parameter_size: Option<String>,
}

/// Keep only models that can chat (drops embedding-only and speech models).
fn chat_models(tags: TagsResponse) -> Vec<ModelInfo> {
    let mut models: Vec<ModelInfo> = tags
        .models
        .into_iter()
        .filter(|m| match &m.capabilities {
            Some(caps) => caps.iter().any(|c| c == "completion"),
            None => true,
        })
        .map(|m| ModelInfo {
            name: m.name,
            size_bytes: m.size,
            family: m.details.family.filter(|f| !f.is_empty()),
            parameter_size: m.details.parameter_size.filter(|p| !p.is_empty()),
        })
        .collect();
    models.sort_by(|a, b| a.name.cmp(&b.name));
    models
}

#[async_trait]
impl LlmProvider for OllamaProvider {
    fn id(&self) -> &'static str {
        ID
    }

    async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
        let resp = self
            .client
            .get(self.url("/api/tags"))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| self.transport_err(e))?;
        if !resp.status().is_success() {
            return Err(error_from_response(resp).await);
        }
        let tags: TagsResponse = resp.json().await.map_err(|e| self.transport_err(e))?;
        Ok(chat_models(tags))
    }

    async fn chat_stream(&self, _req: ChatRequest) -> AppResult<ChatStream> {
        Err(engine_err("chat is not implemented yet"))
    }

    async fn chat_json(
        &self,
        _req: ChatRequest,
        _schema: serde_json::Value,
    ) -> AppResult<serde_json::Value> {
        Err(engine_err("structured chat is not implemented yet"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAGS_FIXTURE: &str = r#"{"models":[
      {"name":"qwen3-embedding:0.6b","size":639150858,"details":{"family":"qwen3","parameter_size":"595.78M"},"capabilities":["tools","thinking","embedding"]},
      {"name":"ornith:9b","size":6000000000,"details":{"family":"ornith","parameter_size":"9B"},"capabilities":["completion","tools","thinking"]},
      {"name":"old-model:latest","size":1,"details":{"family":"","parameter_size":""}}
    ]}"#;

    #[test]
    fn keeps_only_chat_models_sorted() {
        let tags: TagsResponse = serde_json::from_str(TAGS_FIXTURE).unwrap();
        let models = chat_models(tags);
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["old-model:latest", "ornith:9b"]);
        assert_eq!(models[0].family, None, "empty strings become None");
        assert_eq!(models[1].parameter_size.as_deref(), Some("9B"));
    }

    #[tokio::test]
    async fn unreachable_server_gives_friendly_error() {
        // Port 9 ("discard") is closed on normal machines.
        let p = OllamaProvider::new("http://127.0.0.1:9").unwrap();
        let err = p.list_models().await.unwrap_err();
        assert_eq!(err.kind(), "engine");
        assert!(err.to_string().contains("isn't running"), "{err}");
    }

    /// Runs against a real local Ollama: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_list_models() {
        let p = OllamaProvider::new("http://localhost:11434").unwrap();
        let models = p.list_models().await.unwrap();
        assert!(!models.is_empty());
    }
}
