//! LaTeX formulas in Markdown: inline `$…$` and `\(…\)`, display `$$…$$` and `\[…\]`.
//!
//! One left-to-right scan over the text outside code. `$…$` follows Pandoc's price rule: the
//! opening `$` is not followed by whitespace, the closing `$` is not preceded by whitespace and
//! not followed by an ASCII digit. A backslash escapes the next character, so `\$` is a
//! literal dollar sign. No formula crosses a blank line, a backtick or a code block, and none
//! is empty. A `\[…\]` holding only a citation (`\[1\]`, `\[2, 4–6\]`) is not a formula.
//! The UI's tokenizer (`ui/src/math.ts`) applies the same rules.

use std::ops::Range;

use pulldown_cmark::{Event, Parser};

use crate::md;

/// One formula. `range` is a byte range of the source that includes its delimiters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathSpan {
    pub range: Range<usize>,
    pub display: bool,
}

/// Formulas outside code, in source order and without overlap.
pub fn math_spans(md: &str) -> Vec<MathSpan> {
    let code = code_ranges(md);
    let bytes = md.as_bytes();
    let mut spans = Vec::new();
    let mut next_code = 0;
    let mut i = 0;
    while i < bytes.len() {
        while code.get(next_code).is_some_and(|r| r.end <= i) {
            next_code += 1;
        }
        let limit = match code.get(next_code) {
            Some(r) if r.start <= i => {
                i = r.end;
                continue;
            }
            Some(r) => r.start,
            None => bytes.len(),
        };
        let (open_len, close, display): (usize, &[u8], bool) = match (bytes[i], bytes.get(i + 1)) {
            (b'\\', Some(b'(')) => (2, b"\\)", false),
            (b'\\', Some(b'[')) => (2, b"\\]", true),
            (b'\\', _) => {
                i += 2;
                continue;
            }
            (b'$', Some(b'$')) => (2, b"$$", true),
            (b'$', Some(c)) if !c.is_ascii_whitespace() => (1, b"$", false),
            _ => {
                i += 1;
                continue;
            }
        };
        match find_close(bytes, i + open_len, limit, close) {
            Some(end) => {
                spans.push(MathSpan { range: i..end, display });
                i = end;
            }
            None => i += open_len,
        }
    }
    spans
}

/// End of the formula whose content starts at `from` (just past the closing delimiter), or
/// `None` when a backtick, a blank line, `limit` or the end comes first, or the content is blank.
fn find_close(bytes: &[u8], from: usize, limit: usize, close: &[u8]) -> Option<usize> {
    let mut j = from;
    while j < limit {
        if bytes[j..limit].starts_with(close) {
            let closes = if close == b"$" {
                !bytes[j - 1].is_ascii_whitespace() && !bytes.get(j + 1).is_some_and(u8::is_ascii_digit)
            } else {
                true
            };
            if closes {
                let content = &bytes[from..j];
                let blank = content.iter().all(u8::is_ascii_whitespace);
                return (!blank && !(close == b"\\]" && is_citation(content))).then_some(j + close.len());
            }
        }
        match bytes[j] {
            b'`' => return None,
            b'\n' if starts_blank_line(&bytes[j + 1..]) => return None,
            b'\\' => j += 2,
            _ => j += 1,
        }
    }
    None
}

/// True for the content of an escaped citation such as `\[1\]` or `\[2, 4–6\]`: only digits,
/// commas, hyphens, en dashes and spaces.
fn is_citation(content: &[u8]) -> bool {
    std::str::from_utf8(content)
        .is_ok_and(|s| s.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | '–' | ' ')))
}

/// True when `rest` (the text after a line break) is a line of only spaces and tabs.
fn starts_blank_line(rest: &[u8]) -> bool {
    rest.iter().find(|b| !matches!(b, b' ' | b'\t' | b'\r')).is_none_or(|&b| b == b'\n')
}

/// Code blocks and inline code spans, sorted by start.
fn code_ranges(md: &str) -> Vec<Range<usize>> {
    let mut ranges = md::code_block_ranges(md);
    ranges.extend(
        Parser::new_ext(md, md::options())
            .into_offset_iter()
            .filter_map(|(event, range)| matches!(event, Event::Code(_)).then_some(range)),
    );
    ranges.sort_by_key(|r| r.start);
    ranges
}
