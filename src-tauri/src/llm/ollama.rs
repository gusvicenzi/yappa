//! Local Ollama provider (`http://localhost:11434` by default).
//!
//! API reference: https://github.com/ollama/ollama/blob/main/docs/api.md

use std::io;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use futures::{Stream, StreamExt, TryStreamExt};
use serde::{Deserialize, Serialize};
use tokio_util::codec::{FramedRead, LinesCodec};
use tokio_util::io::StreamReader;

use super::{ChatDelta, ChatMessage, ChatRequest, ChatStream, LlmProvider, ModelInfo};
use crate::error::{AppError, AppResult};

pub const ID: &str = "ollama";

/// How long Ollama keeps the model in memory after a request. A practice
/// session has pauses between turns, so keep it warm longer than the 5m default.
const KEEP_ALIVE: &str = "30m";

pub struct OllamaProvider {
    client: reqwest::Client,
    base_url: String,
}

impl OllamaProvider {
    pub fn new(base_url: &str) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            // Max gap between two reads. Generous because the first token can
            // wait for a large model to load into memory.
            .read_timeout(Duration::from_secs(120))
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

// ----- /api/chat (streaming NDJSON) -------------------------------------

#[derive(Serialize)]
struct ChatBody<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    stream: bool,
    /// Disable "thinking" so reasoning never reaches the UI or TTS, and the
    /// first token arrives sooner. Ignored by non-thinking models.
    think: bool,
    keep_alive: &'a str,
    /// A JSON Schema the reply must match (structured outputs). Ollama turns
    /// it into a grammar, so the model can only emit matching JSON.
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<&'a serde_json::Value>,
    options: ChatOptions,
}

#[derive(Serialize)]
struct ChatOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    num_predict: Option<u32>,
}

/// One NDJSON line. Content lines carry `message.content`; the last line has
/// `done: true`; a mid-stream failure is a line with only `error`.
#[derive(Deserialize)]
struct ChatChunk {
    message: Option<ChunkMessage>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct ChunkMessage {
    #[serde(default)]
    content: String,
}

/// Parse one line. `None` means "nothing to emit" (blank line, empty delta,
/// or the final stats line).
fn parse_chat_line(line: &str) -> Option<AppResult<ChatDelta>> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    match serde_json::from_str::<ChatChunk>(line) {
        Err(e) => Some(Err(engine_err(format!("unexpected response line: {e}")))),
        Ok(ChatChunk {
            error: Some(error), ..
        }) => Some(Err(engine_err(error))),
        Ok(chunk) => {
            let text = chunk.message.map(|m| m.content).unwrap_or_default();
            (!text.is_empty()).then(|| Ok(ChatDelta { text }))
        }
    }
}

/// Turn a byte stream (HTTP body chunks, which can split a line anywhere)
/// into a stream of deltas, one JSON line at a time.
///
/// Rust note: the `where` bounds say the input must be a stream of byte
/// chunks that can move to another thread (`Send`) and owns its data
/// (`'static`). `StreamReader` adapts it to an async reader, and
/// `FramedRead` + `LinesCodec` split that reader into lines.
fn decode_chat_stream<S>(bytes: S) -> ChatStream
where
    S: Stream<Item = io::Result<Bytes>> + Send + 'static,
{
    let lines = FramedRead::new(
        StreamReader::new(bytes),
        LinesCodec::new_with_max_length(1 << 20),
    );
    Box::pin(lines.filter_map(|line| async move {
        match line {
            Ok(line) => parse_chat_line(&line),
            Err(e) => Some(Err(engine_err(format!("reading the stream failed: {e}")))),
        }
    }))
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

    async fn chat_stream(&self, req: ChatRequest) -> AppResult<ChatStream> {
        self.post_chat(&req, None).await
    }

    /// Structured output: stream the reply (so the per-read timeout still
    /// guards a slow model), join it, and parse it as JSON. A reply that isn't
    /// valid JSON (e.g. cut off) is an `AppError::Json`, which callers may retry.
    async fn chat_json(
        &self,
        req: ChatRequest,
        schema: serde_json::Value,
    ) -> AppResult<serde_json::Value> {
        let deltas: Vec<ChatDelta> = self
            .post_chat(&req, Some(&schema))
            .await?
            .try_collect()
            .await?;
        let text: String = deltas.into_iter().map(|d| d.text).collect();
        Ok(serde_json::from_str(strip_code_fence(&text))?)
    }
}

impl OllamaProvider {
    /// POST /api/chat with streaming on, optionally constrained to `format`.
    async fn post_chat(
        &self,
        req: &ChatRequest,
        format: Option<&serde_json::Value>,
    ) -> AppResult<ChatStream> {
        let body = ChatBody {
            model: &req.model,
            messages: &req.messages,
            stream: true,
            think: false,
            keep_alive: KEEP_ALIVE,
            format,
            options: ChatOptions {
                temperature: req.temperature,
                num_predict: req.max_tokens,
            },
        };
        let resp = self
            .client
            .post(self.url("/api/chat"))
            .json(&body)
            .send()
            .await
            .map_err(|e| self.transport_err(e))?;
        if !resp.status().is_success() {
            return Err(error_from_response(resp).await);
        }
        Ok(decode_chat_stream(
            resp.bytes_stream().map_err(io::Error::other),
        ))
    }
}

/// Some models wrap JSON in a Markdown fence even under a grammar; unwrap it.
fn strip_code_fence(text: &str) -> &str {
    let t = text.trim();
    let Some(rest) = t.strip_prefix("```") else {
        return t;
    };
    let rest = rest.strip_prefix("json").unwrap_or(rest);
    rest.strip_suffix("```").unwrap_or(rest).trim()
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

    async fn decode(chunks: &[&'static str]) -> Vec<AppResult<ChatDelta>> {
        let bytes = futures::stream::iter(
            chunks
                .iter()
                .map(|c| Ok::<_, io::Error>(Bytes::from_static(c.as_bytes())))
                .collect::<Vec<_>>(),
        );
        decode_chat_stream(bytes).collect().await
    }

    #[tokio::test]
    async fn decodes_deltas_split_across_chunks() {
        // Recorded from Ollama 0.40, then split at awkward byte offsets.
        let out = decode(&[
            r#"{"model":"m","message":{"role":"assistant","content":"Hel"#,
            r#"lo"},"done":false}
{"model":"m","message":{"role":"assistant","content":" there"},"done":false}
{"model":"m","message":{"role":"assistant","content":""},"done":false}

{"model":"m","message":{"role":"assistant","content":"!"},"done":false}
{"model":"m","message":{"role":"assistant","content":""},"done":true,"done_reason":"stop","eval_count":3}
"#,
        ])
        .await;
        let text: Vec<String> = out.into_iter().map(|d| d.unwrap().text).collect();
        assert_eq!(text, ["Hello", " there", "!"]);
    }

    #[tokio::test]
    async fn surfaces_mid_stream_errors() {
        let out = decode(&[
            "{\"message\":{\"content\":\"Hi\"},\"done\":false}\n",
            "{\"error\":\"an error was encountered while running the model\"}\n",
        ])
        .await;
        assert_eq!(out.len(), 2);
        let err = out[1].as_ref().unwrap_err();
        assert!(err.to_string().contains("running the model"));
    }

    #[test]
    fn request_body_disables_thinking() {
        let messages = [ChatMessage {
            role: super::super::ChatRole::User,
            content: "hi".into(),
        }];
        let body = ChatBody {
            model: "m",
            messages: &messages,
            stream: true,
            think: false,
            keep_alive: KEEP_ALIVE,
            format: None,
            options: ChatOptions {
                temperature: None,
                num_predict: None,
            },
        };
        let json = serde_json::to_value(&body).unwrap();
        assert_eq!(json["think"], false);
        assert!(json.get("format").is_none(), "no format unless asked");
        assert_eq!(json["messages"][0]["role"], "user");
        assert!(json["options"].get("temperature").is_none());
        assert!(json["options"].get("num_predict").is_none());

        let capped = ChatOptions {
            temperature: Some(0.0),
            num_predict: Some(2_048),
        };
        assert_eq!(serde_json::to_value(&capped).unwrap()["num_predict"], 2_048);
    }

    #[test]
    fn strips_markdown_fences() {
        assert_eq!(strip_code_fence(" {\"a\":1} "), "{\"a\":1}");
        assert_eq!(strip_code_fence("```json\n{\"a\":1}\n```"), "{\"a\":1}");
        assert_eq!(strip_code_fence("```\n[]\n```"), "[]");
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

    /// Streams a short reply from the first local chat model.
    #[tokio::test]
    #[ignore]
    async fn live_chat_stream() {
        let p = OllamaProvider::new("http://localhost:11434").unwrap();
        let model = p.list_models().await.unwrap().remove(0).name;
        let req = ChatRequest {
            model,
            messages: vec![ChatMessage {
                role: super::super::ChatRole::User,
                content: "Reply with exactly: hello world".into(),
            }],
            temperature: Some(0.0),
            max_tokens: None,
        };
        let deltas: Vec<_> = p.chat_stream(req).await.unwrap().collect().await;
        let text: String = deltas.into_iter().map(|d| d.unwrap().text).collect();
        assert!(text.to_lowercase().contains("hello"), "{text}");
    }

    /// Structured output against the first local chat model.
    #[tokio::test]
    #[ignore]
    async fn live_chat_json() {
        let p = OllamaProvider::new("http://localhost:11434").unwrap();
        let model = p.list_models().await.unwrap().remove(0).name;
        let req = ChatRequest {
            model,
            messages: vec![ChatMessage {
                role: super::super::ChatRole::User,
                content: "Ollama is 22 years old. Return its age as JSON.".into(),
            }],
            temperature: Some(0.0),
            max_tokens: None,
        };
        let schema = serde_json::json!({
            "type": "object",
            "properties": { "age": { "type": "integer" } },
            "required": ["age"]
        });
        let v = p.chat_json(req, schema).await.unwrap();
        // Check the shape, not the answer: small models may get the fact wrong.
        assert!(v["age"].is_i64(), "{v}");
    }
}
