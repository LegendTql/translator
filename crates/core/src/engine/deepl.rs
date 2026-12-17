//! DeepL API v2 with `tag_handling: html`.

use async_trait::async_trait;
use serde_json::{json, Value};

use super::mt::texts_at;
use super::{map_http_status, map_reqwest_error, EngineError, SegmentTranslator};
use crate::i18n::Msg;
use crate::{SourceChoice, TargetLang};

const NAME: &str = "DeepL";

pub struct DeeplEngine {
    /// Replaces the endpoint host (tests).
    pub base_url_override: Option<String>,
    pub api_key: Option<String>,
    pub client: reqwest::Client,
}

/// Free-plan keys end in `:fx` and use a different host.
pub fn endpoint(key: &str) -> &'static str {
    if key.ends_with(":fx") {
        "https://api-free.deepl.com"
    } else {
        "https://api.deepl.com"
    }
}

#[async_trait]
impl SegmentTranslator for DeeplEngine {
    fn display_name(&self) -> String {
        NAME.to_string()
    }

    /// DeepL takes at most 50 `text` entries per request.
    fn max_segments(&self) -> usize {
        50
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
        let mut body =
            json!({ "text": segments, "target_lang": target.deepl_code(), "tag_handling": "html" });
        if let SourceChoice::Lang(l) = source {
            body["source_lang"] = json!(l.deepl_code());
        }
        let base = self.base_url_override.as_deref().unwrap_or_else(|| endpoint(key));
        let resp = self
            .client
            .post(format!("{}/v2/translate", base.trim_end_matches('/')))
            .header("Authorization", format!("DeepL-Auth-Key {key}"))
            .json(&body)
            .send()
            .await
            .map_err(|e| map_reqwest_error(NAME, base, &e))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| map_reqwest_error(NAME, base, &e))?;
        if status.as_u16() == 456 {
            return Err(EngineError::Api(NAME.into(), Msg::QuotaUsedUp.text().into()));
        }
        if !status.is_success() {
            return Err(map_http_status(NAME, status.as_u16(), &text));
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|_| EngineError::Api(NAME.into(), Msg::UnexpectedResponse.text().into()))?;
        texts_at(NAME, v.get("translations"), "text")
    }
}
