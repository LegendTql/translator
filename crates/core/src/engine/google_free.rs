//! Google Translate's free web endpoint (`translate_a/single?client=gtx`), as Zotero uses it.
//! Unofficial and keyless: it takes plain text only, so segments go through [`tokens`].
//!
//! [`tokens`]: super::tokens

use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use super::tokens::{detokenize, tokenize};
use super::{map_reqwest_error, EngineError, SegmentTranslator};
use crate::i18n::Msg;
use crate::{SourceChoice, TargetLang};

/// "Google Translate (free)", in the interface language.
fn name() -> String {
    Msg::GoogleFreeName.text().into()
}

/// Most chars of joined text in one request.
const MAX_CHARS: usize = 4_500;

/// Largest group retried one segment per request after its reply had the wrong line count.
const MAX_SPLIT_RETRY: usize = 8;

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
        name()
    }

    fn max_segments(&self) -> usize {
        128
    }

    fn max_batch_bytes(&self) -> usize {
        MAX_CHARS
    }

    /// Tokenized segments are joined with `'\n'` and sent as one text; the reply is split on
    /// `'\n'` again. Segments with nothing to translate are not sent. When a reply has the wrong
    /// number of lines, a group of 2 to [`MAX_SPLIT_RETRY`] segments is sent again one segment
    /// per request; otherwise, or if a retry fails too, the endpoint is
    /// [`EngineError::Unavailable`].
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
            let texts: Vec<&str> = group.iter().map(|&i| tokenized[i].text.as_str()).collect();
            let lines = match self.post_lines(&texts, sl, tl).await? {
                Some(lines) => lines,
                None if (2..=MAX_SPLIT_RETRY).contains(&group.len()) => {
                    let mut lines = Vec::with_capacity(texts.len());
                    for t in &texts {
                        match self.post_lines(&[t], sl, tl).await {
                            Ok(Some(mut l)) => lines.append(&mut l),
                            Ok(None) | Err(_) => return Err(EngineError::Unavailable(name())),
                        }
                    }
                    lines
                }
                None => return Err(EngineError::Unavailable(name())),
            };
            for (&i, line) in group.iter().zip(lines) {
                out[i] = detokenize(&line, &tokenized[i].tags);
            }
        }
        Ok(out)
    }
}

impl GoogleFreeEngine {
    /// Sends `texts` joined with `'\n'`; the reply's lines, or `None` if their count differs.
    async fn post_lines(&self, texts: &[&str], sl: &str, tl: &str) -> Result<Option<Vec<String>>, EngineError> {
        let translated = self.post(&texts.join("\n"), sl, tl).await?;
        let lines: Vec<String> = translated.split('\n').map(str::to_string).collect();
        Ok((lines.len() == texts.len()).then_some(lines))
    }

    /// One request, retried once after [`Self::retry_delay`] on 429. 403, a second 429 or a
    /// body that is not JSON (Google's "Sorry…" page, also with a 503) mean the endpoint is
    /// blocking us: [`EngineError::Unavailable`]. Other non-2xx replies with a JSON body are
    /// [`EngineError::Api`].
    async fn post(&self, q: &str, sl: &str, tl: &str) -> Result<String, EngineError> {
        let url = format!("{}/translate_a/single", self.base_url.trim_end_matches('/'));
        let unavailable = || EngineError::Unavailable(name());
        let mut retried = false;
        loop {
            let resp = self
                .client
                .post(&url)
                .query(&[("client", "gtx"), ("sl", sl), ("tl", tl), ("dt", "t")])
                .form(&[("q", q)])
                .send()
                .await
                .map_err(|e| map_reqwest_error(&name(), &self.base_url, &e))?;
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
            let body = resp.text().await.map_err(|e| map_reqwest_error(&name(), &self.base_url, &e))?;
            let json = serde_json::from_str::<Value>(&body).ok();
            if !(200..300).contains(&status) {
                return match json {
                    Some(_) => Err(EngineError::Api(name(), format!("HTTP {status}"))),
                    None => Err(unavailable()),
                };
            }
            return json.and_then(|v| sentences(&v)).ok_or_else(unavailable);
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
