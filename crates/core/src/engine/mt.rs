//! Adapter turning a segment-based MT service into a markdown `Translator`.

use async_trait::async_trait;
use futures::stream;
use html_escape::encode_text;
use scraper::Html;

use super::segments::{segment_to_markdown, splice, to_segments};
use crate::i18n::Msg;
use crate::{SourceChoice, TargetLang};
use super::{Chunk, ChunkStream, EngineError, SegmentTranslator, TranslateRequest, Translator};

pub struct MtTranslator<S: SegmentTranslator>(pub S);

#[async_trait]
impl<S: SegmentTranslator> Translator for MtTranslator<S> {
    fn display_name(&self) -> String {
        self.0.display_name()
    }

    fn needs_code_protection(&self) -> bool {
        false
    }

    async fn translate(&self, req: TranslateRequest) -> Result<ChunkStream, EngineError> {
        super::check_input(&req.text)?;
        let segments = to_segments(&req.text);
        let out = if segments.is_empty() {
            req.text
        } else {
            let htmls = segments.iter().map(|s| s.html.clone()).collect::<Vec<_>>();
            let mut translated = Vec::with_capacity(htmls.len());
            for batch in batches(htmls, self.0.max_segments(), self.0.max_batch_bytes()) {
                let n = batch.len();
                let out = self.0.translate_html(batch, req.source, req.target).await?;
                if out.len() != n {
                    return Err(EngineError::Api(self.0.display_name(), Msg::UnexpectedResponse.text().into()));
                }
                translated.extend(out);
            }
            let md: Vec<String> = segments
                .iter()
                .zip(&translated)
                .map(|(seg, html)| segment_to_markdown(seg, html))
                .collect();
            splice(&req.text, &segments, &md)
        };
        Ok(Box::pin(stream::iter([Ok(Chunk::Text { text: out })])))
    }

    async fn translate_list(
        &self,
        items: Vec<String>,
        source: SourceChoice,
        target: TargetLang,
    ) -> Result<Vec<String>, EngineError> {
        let htmls = items.iter().map(|s| encode_text(s).into_owned()).collect::<Vec<_>>();
        let mut out = Vec::with_capacity(htmls.len());
        for batch in batches(htmls, self.0.max_segments(), self.0.max_batch_bytes()) {
            let n = batch.len();
            let translated = self.0.translate_html(batch, source, target).await?;
            if translated.len() != n {
                return Err(EngineError::Api(self.0.display_name(), Msg::UnexpectedResponse.text().into()));
            }
            out.extend(translated.iter().map(|h| html_to_text(h)));
        }
        Ok(out)
    }
}

/// Splits segments, in order, into requests of at most `max_segments` entries and
/// `max_bytes` bytes; a single segment over `max_bytes` goes alone.
fn batches(htmls: Vec<String>, max_segments: usize, max_bytes: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = vec![];
    let mut bytes = 0;
    for h in htmls {
        match out.last_mut() {
            Some(b) if b.len() < max_segments && bytes + h.len() <= max_bytes => {
                bytes += h.len();
                b.push(h);
            }
            _ => {
                bytes = h.len();
                out.push(vec![h]);
            }
        }
    }
    out
}

/// Reads `items[*][field]` strings in order; any other shape is an "unexpected response".
pub(super) fn texts_at(
    name: &str,
    items: Option<&serde_json::Value>,
    field: &str,
) -> Result<Vec<String>, EngineError> {
    let bad = || EngineError::Api(name.to_string(), Msg::UnexpectedResponse.text().into());
    items
        .and_then(|v| v.as_array())
        .ok_or_else(bad)?
        .iter()
        .map(|t| t[field].as_str().map(str::to_string).ok_or_else(bad))
        .collect()
}

/// Plain text of a translated segment: tags dropped, entities decoded.
fn html_to_text(html: &str) -> String {
    Html::parse_fragment(html).root_element().text().collect()
}
