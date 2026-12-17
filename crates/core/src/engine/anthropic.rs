//! Claude via the Anthropic Messages API (streaming).

use async_trait::async_trait;
use serde_json::{json, Value};

use super::sse::{chunk_stream, Step};
use super::{
    check_input, map_http_status, map_reqwest_error, system_prompt, Chunk, ChunkStream,
    EngineError, TranslateRequest, Translator,
};
use crate::i18n::Msg;

const NAME: &str = "Claude";
const API_VERSION: &str = "2023-06-01";
/// Room for a full 20,000-character input; claude-haiku-5-5 allows up to 128K output tokens.
const MAX_TOKENS: u32 = 32_000;

pub struct ClaudeEngine {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    pub client: reqwest::Client,
}

#[async_trait]
impl Translator for ClaudeEngine {
    fn display_name(&self) -> String {
        NAME.to_string()
    }

    fn needs_code_protection(&self) -> bool {
        true
    }

    async fn translate(&self, req: TranslateRequest) -> Result<ChunkStream, EngineError> {
        check_input(&req.text)?;
        let key = self
            .api_key
            .as_deref()
            .filter(|k| !k.is_empty())
            .ok_or_else(|| EngineError::MissingKey(NAME.into()))?;
        // No `temperature`: current Claude models reject non-default sampling values.
        let body = json!({
            "model": self.model,
            "max_tokens": MAX_TOKENS,
            "stream": true,
            "system": system_prompt(req.source, req.target),
            "messages": [{ "role": "user", "content": req.text }],
        });
        let url = format!("{}/v1/messages", self.base_url.trim_end_matches('/'));
        let resp = self
            .client
            .post(url)
            .header("x-api-key", key)
            .header("anthropic-version", API_VERSION)
            .json(&body)
            .send()
            .await
            .map_err(|e| map_reqwest_error(NAME, &self.base_url, &e))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(map_http_status(NAME, status.as_u16(), &text));
        }
        let mut truncated = false;
        Ok(chunk_stream(resp, NAME, move |data| {
            let Ok(v) = serde_json::from_str::<Value>(data) else {
                return Step::Emit(vec![]);
            };
            match v["type"].as_str() {
                Some("content_block_delta") if v["delta"]["type"] == "text_delta" => {
                    match v["delta"]["text"].as_str() {
                        Some(t) if !t.is_empty() => Step::Emit(vec![Chunk::Text { text: t.into() }]),
                        _ => Step::Emit(vec![]),
                    }
                }
                Some("message_delta") => {
                    truncated |= v["delta"]["stop_reason"] == "max_tokens";
                    Step::Emit(vec![])
                }
                Some("message_stop") => {
                    Step::Finish(if truncated { vec![Chunk::Truncated] } else { vec![] })
                }
                Some("error") => {
                    let msg = v["error"]["message"].as_str().unwrap_or(Msg::UnknownError.text());
                    Step::Fail(EngineError::Api(NAME.into(), msg.into()))
                }
                _ => Step::Emit(vec![]),
            }
        }))
    }
}
