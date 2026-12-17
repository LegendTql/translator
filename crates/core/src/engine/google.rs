//! Google Cloud Translation (v2, basic) in HTML mode.

use async_trait::async_trait;
use serde_json::{json, Value};

use super::mt::texts_at;
use super::{map_http_status, map_reqwest_error, EngineError, SegmentTranslator};
use crate::i18n::Msg;
use crate::{SourceChoice, TargetLang};

const NAME: &str = "Google Cloud";

pub struct GoogleEngine {
    pub base_url: String,
    pub api_key: Option<String>,
    pub client: reqwest::Client,
}

#[async_trait]
impl SegmentTranslator for GoogleEngine {
    fn display_name(&self) -> String {
        NAME.to_string()
    }

    /// Google v2 takes at most 128 `q` entries per request.
    fn max_segments(&self) -> usize {
        128
    }

    async fn translate_html(
        &self,
        segments: Vec<String>,
        source: SourceChoice,
        target: TargetLang,
    ) -> Result<Vec<String>, EngineError> {
        let key = self
            .api_key
            .as_deref()
            .filter(|k| !k.is_empty())
            .ok_or_else(|| EngineError::MissingKey(NAME.into()))?;
        let mut body = json!({ "q": segments, "target": target.google_code(), "format": "html" });
        if let SourceChoice::Lang(l) = source {
            body["source"] = json!(l.google_code());
        }
        let url = format!("{}/language/translate/v2", self.base_url.trim_end_matches('/'));
        let resp = self
            .client
            .post(url)
            .query(&[("key", key)])
            .json(&body)
            .send()
            .await
            // Not `e` itself: reqwest errors can embed the URL, which carries the key.
            .map_err(|e| map_reqwest_error(NAME, &self.base_url, &e.without_url()))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| map_reqwest_error(NAME, &self.base_url, &e))?;
        if !status.is_success() {
            return Err(map_http_status(NAME, status.as_u16(), &text));
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|_| EngineError::Api(NAME.into(), Msg::UnexpectedResponse.text().into()))?;
        texts_at(NAME, v.pointer("/data/translations"), "translatedText")
    }
}
