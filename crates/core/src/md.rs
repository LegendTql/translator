//! Markdown analysis: inline runs (translatable inline content per block),
//! code block ranges, prose text for detection (without formulas), inline code spans and bare URLs.

use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;

/// Parser options shared by every Markdown consumer: GFM tables, strikethrough, task lists.
pub fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// A maximal stretch of inline content inside one block. `range` is a byte range of the
/// source that excludes block syntax; `cont_prefix` is the container prefix (e.g. `"> "`)
/// that precedes continuation lines inside the range (empty for single-line runs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineRun {
    pub range: Range<usize>,
    pub cont_prefix: String,
}

fn is_inline(event: &Event) -> bool {
    match event {
        Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak | Event::InlineHtml(_) => true,
        Event::Start(tag) => matches!(
            tag,
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ),
        Event::End(tag) => matches!(
            tag,
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image
        ),
        _ => false,
    }
}

/// Iterates the parser with offsets, dropping everything inside code blocks and HTML
/// blocks (their Start event is kept, their contents and End event are not).
fn events_outside_opaque_blocks(md: &str) -> impl Iterator<Item = (Event<'_>, Range<usize>)> {
    let mut opaque = false;
    Parser::new_ext(md, options()).into_offset_iter().filter(move |(event, _)| match event {
        Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) => {
            opaque = true;
            true
        }
        Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock) => {
            opaque = false;
            false
        }
        _ => !opaque,
    })
}

/// Inline runs in source order. A run is the inline content between two block-level events;
/// nothing inside code blocks or HTML blocks forms a run, and whitespace-only runs are skipped.
pub fn inline_runs(md: &str) -> Vec<InlineRun> {
    let mut runs = Vec::new();
    let mut current: Vec<Range<usize>> = Vec::new();
    for (event, range) in events_outside_opaque_blocks(md) {
        if is_inline(&event) {
            current.push(range);
        } else {
            flush_run(md, &mut current, &mut runs);
        }
    }
    flush_run(md, &mut current, &mut runs);
    runs
}

fn flush_run(md: &str, events: &mut Vec<Range<usize>>, runs: &mut Vec<InlineRun>) {
    if events.is_empty() {
        return;
    }
    let start = events.iter().map(|r| r.start).min().unwrap_or(0);
    let end = events.iter().map(|r| r.end).max().unwrap_or(0);
    if !md[start..end].trim().is_empty() {
        let cont_prefix = cont_prefix(md, start..end, events);
        runs.push(InlineRun { range: start..end, cont_prefix });
    }
    events.clear();
}

/// Source text from the start of the run's second line to the first inline event on that
/// line, limited to container-prefix characters (spaces, tabs, `>`), so a code span or
/// escape that crosses the line break cannot leak content into the prefix.
fn cont_prefix(md: &str, range: Range<usize>, events: &[Range<usize>]) -> String {
    let Some(newline) = md[range.clone()].find('\n') else {
        return String::new();
    };
    let line_start = range.start + newline + 1;
    let line_end = md[line_start..].find('\n').map_or(md.len(), |i| line_start + i);
    let first_inline = events
        .iter()
        .map(|r| r.start)
        .filter(|&s| s >= line_start)
        .min()
        .unwrap_or(line_end)
        .min(line_end);
    let text = &md[line_start..first_inline];
    let prefix_len = text.find(|c: char| !matches!(c, ' ' | '\t' | '>')).unwrap_or(text.len());
    text[..prefix_len].to_string()
}

/// Byte ranges of fenced and indented code blocks, in source order. The parser starts a
/// block after its first line's indentation; when nothing but spaces/tabs precedes the block
/// on that line, the indentation is included so the range covers the block as written
/// (list markers and `>` stay outside; later lines' indentation is inside the range already).
pub fn code_block_ranges(md: &str) -> Vec<Range<usize>> {
    Parser::new_ext(md, options())
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::CodeBlock(_)) => {
                let before = &md[..range.start];
                let line_start = before.rfind('\n').map_or(0, |i| i + 1);
                let indented_line = before[line_start..].chars().all(|c| c == ' ' || c == '\t');
                Some(if indented_line { line_start } else { range.start }..range.end)
            }
            _ => None,
        })
        .collect()
}

/// Plain prose for language detection: text outside code (blocks and spans) and formulas, with
/// bare URLs removed.
pub fn prose_text(md: &str) -> String {
    let md = &blank_math(md);
    events_outside_opaque_blocks(md)
        .filter_map(|(event, _)| match event {
            Event::Text(text) => Some(remove_bare_urls(&text)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `md` with each formula replaced by spaces of the same byte length: LaTeX commands are English
/// words to the detector, and would outweigh the prose around them.
fn blank_math(md: &str) -> String {
    let mut bytes = md.as_bytes().to_vec();
    for span in crate::math::math_spans(md) {
        bytes[span.range].fill(b' ');
    }
    // Formulas start and end at ASCII delimiters, so only whole characters were replaced.
    String::from_utf8(bytes).unwrap_or_else(|_| md.to_string())
}

fn remove_bare_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for url in bare_urls(text) {
        out.push_str(&text[last..url.start]);
        last = url.end;
    }
    out.push_str(&text[last..]);
    out
}

/// Contents of inline `code` spans, in source order.
pub fn inline_code_spans(md: &str) -> Vec<String> {
    Parser::new_ext(md, options())
        .filter_map(|event| match event {
            Event::Code(code) => Some(code.into_string()),
            _ => None,
        })
        .collect()
}

/// URL characters: printable ASCII except `< > ( ) [ ] " '` and backtick, so a URL stops at
/// whitespace and at non-ASCII text (e.g. `，` or Chinese directly after it).
static BARE_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://[!-~&&[^<>()\[\]"'`]]+"#).expect("valid bare URL regex")
});

/// Byte ranges of bare `http(s)://` URLs; trailing `.,;:!?` are not part of the URL.
pub fn bare_urls(text: &str) -> Vec<Range<usize>> {
    BARE_URL
        .find_iter(text)
        .map(|m| {
            let trimmed = m.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?']);
            m.start()..m.start() + trimmed.len()
        })
        .collect()
}
