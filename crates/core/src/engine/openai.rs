//! OpenAI-compatible chat completions (streaming), for any configured base URL.

use async_trait::async_trait;
use serde_json::{json, Value};

use super::sse::{chunk_stream, Step};
use super::{
    body_message, check_input, map_http_status, map_reqwest_error, system_prompt, Chunk,
    ChunkStream, EngineError, TranslateRequest, Translator,
};

pub struct OpenAiEngine {
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    pub client: reqwest::Client,
}

impl OpenAiEngine {
    async fn post(&self, body: &Value) -> Result<reqwest::Response, EngineError> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let mut builder = self.client.post(url).json(body);
        if let Some(key) = self.api_key.as_deref().filter(|k| !k.is_empty()) {
            builder = builder.bearer_auth(key);
        }
        builder
            .send()
            .await
            .map_err(|e| map_reqwest_error(&self.name, &self.base_url, &e))
    }
}

#[async_trait]
impl Translator for OpenAiEngine {
    fn display_name(&self) -> String {
        self.name.clone()
    }

    fn needs_code_protection(&self) -> bool {
        true
    }

    async fn translate(&self, req: TranslateRequest) -> Result<ChunkStream, EngineError> {
        check_input(&req.text)?;
        // No `max_tokens`: reasoning models reject it; finish_reason "length" still flags truncation.
        let mut body = json!({
            "model": self.model,
            "stream": true,
            "temperature": 0.2,
            "messages": [
                { "role": "system", "content": system_prompt(req.source, req.target) },
                { "role": "user", "content": req.text },
            ],
        });
        let mut resp = self.post(&body).await?;
        if resp.status().as_u16() == 400 {
            let text = resp.text().await.unwrap_or_default();
            // Some models (e.g. OpenAI reasoning models) only accept the default temperature.
            if !body_message(&text).to_lowercase().contains("temperature") {
                return Err(map_http_status(&self.name, 400, &text));
            }
            body.as_object_mut().expect("object").remove("temperature");
            resp = self.post(&body).await?;
        }
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(map_http_status(&self.name, status.as_u16(), &text));
        }
        let name = self.name.clone();
        Ok(chunk_stream(resp, &self.name, move |data| {
            let data = data.trim();
            if data == "[DONE]" {
                return Step::Finish(vec![]);
            }
            let Ok(v) = serde_json::from_str::<Value>(data) else {
                return Step::Emit(vec![]);
            };
            if let Some(msg) = v["error"]["message"].as_str() {
                return Step::Fail(EngineError::Api(name.clone(), msg.into()));
            }
            let choice = &v["choices"][0];
            let mut out = vec![];
            if let Some(t) = choice["delta"]["content"].as_str().filter(|t| !t.is_empty()) {
                out.push(Chunk::Text { text: t.into() });
            }
            if choice["finish_reason"] == "length" {
                out.push(Chunk::Truncated);
            }
            Step::Emit(out)
        }))
    }
}
