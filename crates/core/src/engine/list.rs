//! Translating a list of independent paragraphs (picture translate) with any engine.

use futures::StreamExt;
use regex::Regex;

use super::{Chunk, EngineError, TranslateRequest, Translator};
use crate::{SourceChoice, TargetLang};

/// Most items translated one request each when the marker reply can't be split.
const MAX_FALLBACK_ITEMS: usize = 40;
/// The error when the reply can't be split and there are too many items to send one by one.
pub const SPLIT_FAILED: &str =
    "Couldn't keep the picture's paragraphs apart in the translation. Try again or use another engine.";

/// Translates `items` for an LLM engine in one request, each item behind an `@@P<n>@@` marker.
/// If the reply's markers are not exactly 1..=N in order, every item is translated alone.
pub async fn via_markers<T: Translator + ?Sized>(
    t: &T,
    items: Vec<String>,
    source: SourceChoice,
    target: TargetLang,
) -> Result<Vec<String>, EngineError> {
    if items.is_empty() {
        return Ok(vec![]);
    }
    let text = items
        .iter()
        .enumerate()
        .map(|(i, item)| format!("@@P{}@@\n{item}", i + 1))
        .collect::<Vec<_>>()
        .join("\n\n");
    let reply = collect(t, TranslateRequest { text, source, target }).await?;
    if let Some(parts) = split_markers(&reply, items.len()) {
        return Ok(parts);
    }
    if items.len() > MAX_FALLBACK_ITEMS {
        return Err(EngineError::Api(t.display_name(), SPLIT_FAILED.into()));
    }
    let mut out = Vec::with_capacity(items.len());
    for text in items {
        out.push(collect(t, TranslateRequest { text, source, target }).await?.trim().to_string());
    }
    Ok(out)
}

async fn collect<T: Translator + ?Sized>(t: &T, req: TranslateRequest) -> Result<String, EngineError> {
    let mut stream = t.translate(req).await?;
    let mut out = String::new();
    while let Some(chunk) = stream.next().await {
        match chunk? {
            Chunk::Text { text } => out.push_str(&text),
            Chunk::Truncated => {
                return Err(EngineError::Api(t.display_name(), "the translation was cut off".into()))
            }
        }
    }
    Ok(out)
}

/// The text after each marker, if the markers are exactly 1..=n in order and nothing precedes the first.
fn split_markers(reply: &str, n: usize) -> Option<Vec<String>> {
    let re = Regex::new(r"@@P(\d+)@@").expect("marker pattern");
    let marks: Vec<_> = re.captures_iter(reply).map(|c| (c.get(0).unwrap(), c[1].parse::<usize>().ok())).collect();
    if marks.len() != n || marks.iter().enumerate().any(|(i, (_, k))| *k != Some(i + 1)) {
        return None;
    }
    if !reply[..marks[0].0.start()].trim().is_empty() {
        return None;
    }
    Some(
        (0..n)
            .map(|i| {
                let end = marks.get(i + 1).map_or(reply.len(), |(m, _)| m.start());
                reply[marks[i].0.end()..end].trim().to_string()
            })
            .collect(),
    )
}
