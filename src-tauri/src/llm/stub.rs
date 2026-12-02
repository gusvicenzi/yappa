//! Offline stand-in for an LLM: returns a canned reply word by word.

use async_trait::async_trait;
use futures::stream;

use super::{ChatDelta, ChatRequest, ChatStream, LlmProvider, ModelInfo};
use crate::error::AppResult;

pub struct StubLlm;

pub const STUB_REPLY: &str = "That sounds great! What did you do next?";

#[async_trait]
impl LlmProvider for StubLlm {
    fn id(&self) -> &'static str {
        "stub"
    }

    async fn list_models(&self) -> AppResult<Vec<ModelInfo>> {
        Ok(vec![ModelInfo {
            name: "stub".into(),
            size_bytes: None,
            family: None,
            parameter_size: None,
        }])
    }

    async fn chat_stream(&self, _req: ChatRequest) -> AppResult<ChatStream> {
        // `split_inclusive` keeps the trailing space on each word, so joining
        // the deltas reproduces the original text exactly.
        let deltas: Vec<AppResult<ChatDelta>> = STUB_REPLY
            .split_inclusive(' ')
            .map(|w| {
                Ok(ChatDelta {
                    text: w.to_string(),
                })
            })
            .collect();
        Ok(Box::pin(stream::iter(deltas)))
    }

    async fn chat_json(
        &self,
        _req: ChatRequest,
        _schema: serde_json::Value,
    ) -> AppResult<serde_json::Value> {
        Ok(serde_json::json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    #[tokio::test]
    async fn streams_the_canned_reply() {
        let req = ChatRequest {
            model: "stub".into(),
            messages: vec![],
            temperature: None,
            max_tokens: None,
        };
        let stream = StubLlm.chat_stream(req).await.unwrap();
        let text: String = stream
            .map(|d| d.unwrap().text)
            .collect::<Vec<_>>()
            .await
            .concat();
        assert_eq!(text, STUB_REPLY);
    }
}
