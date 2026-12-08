//! Adapter turning a segment-based MT service into a markdown `Translator`.

use async_trait::async_trait;
use futures::stream;

use super::segments::{segment_to_markdown, splice, to_segments};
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
            let translated = self.0.translate_html(htmls, req.source, req.target).await?;
            if translated.len() != segments.len() {
                return Err(EngineError::Api(self.0.display_name(), "unexpected response".into()));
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
}

/// Reads `items[*][field]` strings in order; any other shape is an "unexpected response".
pub(super) fn texts_at(
    name: &str,
    items: Option<&serde_json::Value>,
    field: &str,
) -> Result<Vec<String>, EngineError> {
    let bad = || EngineError::Api(name.to_string(), "unexpected response".into());
    items
        .and_then(|v| v.as_array())
        .ok_or_else(bad)?
        .iter()
        .map(|t| t[field].as_str().map(str::to_string).ok_or_else(bad))
        .collect()
}
