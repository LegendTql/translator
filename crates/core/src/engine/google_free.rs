//! Google Translate's free web endpoint (`translate_a/single?client=gtx`), as Zotero uses it.
//! Unofficial and keyless: it takes plain text only, so segments go through [`tokens`].
//!
//! [`tokens`]: super::tokens

use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use super::tokens::{detokenize, tokenize};
use super::{map_reqwest_error, EngineError, SegmentTranslator};
use crate::{SourceChoice, TargetLang};

const NAME: &str = "Google Translate (free)";

/// Most chars of joined text in one request.
const MAX_CHARS: usize = 4_500;

/// Wait before the one retry after a 429.
pub const RETRY_DELAY: Duration = Duration::from_secs(1);

pub struct GoogleFreeEngine {
    /// `https://translate.googleapis.com` in the app.
    pub base_url: String,
    pub client: reqwest::Client,
    /// [`RETRY_DELAY`] in the app.
    pub retry_delay: Duration,
}

#[async_trait]
impl SegmentTranslator for GoogleFreeEngine {
    fn display_name(&self) -> String {
        NAME.to_string()
    }

    fn max_segments(&self) -> usize {
        128
    }

    fn max_batch_bytes(&self) -> usize {
        MAX_CHARS
    }

    /// Tokenized segments are joined with `'\n'` and sent as one text; the reply is split on
    /// `'\n'` again. Segments with nothing to translate are not sent.
    async fn translate_html(
        &self,
        segments: Vec<String>,
        source: SourceChoice,
        target: TargetLang,
    ) -> Result<Vec<String>, EngineError> {
        let sl = match source {
            SourceChoice::Auto => "auto",
            SourceChoice::Lang(l) => l.google_code(),
        };
        let tl = target.google_code();
        let tokenized: Vec<_> = segments.iter().map(|s| tokenize(s)).collect();
        let mut out = segments;
        let todo: Vec<usize> = (0..tokenized.len()).filter(|&i| tokenized[i].has_text()).collect();
        for group in char_batches(&todo, |i| tokenized[i].text.chars().count()) {
            let q = group.iter().map(|&i| tokenized[i].text.as_str()).collect::<Vec<_>>().join("\n");
            let translated = self.post(&q, sl, tl).await?;
            let lines: Vec<&str> = translated.split('\n').collect();
            if lines.len() != group.len() {
                return Err(EngineError::Api(NAME.into(), "unexpected response".into()));
            }
            for (&i, line) in group.iter().zip(lines) {
                out[i] = detokenize(line, &tokenized[i].tags);
            }
        }
        Ok(out)
    }
}

impl GoogleFreeEngine {
    /// One request, retried once after [`Self::retry_delay`] on 429. 403, a second 429 or a
    /// body that is not the expected JSON (Google's "Sorry…" page) mean the endpoint is
    /// blocking us: [`EngineError::Unavailable`].
    async fn post(&self, q: &str, sl: &str, tl: &str) -> Result<String, EngineError> {
        let url = format!("{}/translate_a/single", self.base_url.trim_end_matches('/'));
        let unavailable = || EngineError::Unavailable(NAME.into());
        let mut retried = false;
        loop {
            let resp = self
                .client
                .post(&url)
                .query(&[("client", "gtx"), ("sl", sl), ("tl", tl), ("dt", "t")])
                .form(&[("q", q)])
                .send()
                .await
                .map_err(|e| map_reqwest_error(NAME, &self.base_url, &e))?;
            let status = resp.status().as_u16();
            match status {
                429 if !retried => {
                    retried = true;
                    tokio::time::sleep(self.retry_delay).await;
                    continue;
                }
                403 | 429 => return Err(unavailable()),
                _ => {}
            }
            let body = resp.text().await.map_err(|e| map_reqwest_error(NAME, &self.base_url, &e))?;
            if !(200..300).contains(&status) {
                return Err(EngineError::Api(NAME.into(), format!("HTTP {status}")));
            }
            return serde_json::from_str::<Value>(&body).ok().and_then(|v| sentences(&v)).ok_or_else(unavailable);
        }
    }
}

/// The translation: `v[0][i][0]` concatenated over all sentences `i`.
fn sentences(v: &Value) -> Option<String> {
    let items = v.get(0)?.as_array()?;
    Some(items.iter().filter_map(|s| s.get(0)?.as_str()).collect())
}

/// Splits `items`, in order, into groups whose joined text (lengths plus one `'\n'` between
/// entries) is at most [`MAX_CHARS`]; a single longer item goes alone.
fn char_batches(items: &[usize], len: impl Fn(usize) -> usize) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    let mut chars = 0;
    for &i in items {
        let n = len(i);
        match out.last_mut() {
            Some(g) if chars + 1 + n <= MAX_CHARS => {
                chars += 1 + n;
                g.push(i);
            }
            _ => {
                chars = n;
                out.push(vec![i]);
            }
        }
    }
    out
}
