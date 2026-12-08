//! Code-block protection: code blocks are swapped for `@@CODE_BLOCK_n@@` placeholders before
//! translation and restored byte-for-byte from the (streamed) engine output.

use crate::md;

const PREFIX: &str = "@@CODE_BLOCK_";
const SUFFIX: &str = "@@";
/// Longest digit run held back while waiting for a placeholder's closing `@@`.
const MAX_DIGITS: usize = 10;
const MOVED_NOTICE: &str = "A code block was moved to the end";

fn placeholder(n: usize) -> String {
    format!("{PREFIX}{n}{SUFFIX}")
}

pub struct Protected {
    pub text: String,
    /// `blocks[i]` is the original source slice behind `@@CODE_BLOCK_{i+1}@@`.
    pub blocks: Vec<String>,
}

/// Replaces each code block range with `@@CODE_BLOCK_{i+1}@@`, numbering in source order.
pub fn protect(md: &str) -> Protected {
    let mut text = String::with_capacity(md.len());
    let mut blocks = Vec::new();
    let mut last = 0;
    for range in md::code_block_ranges(md) {
        text.push_str(&md[last..range.start]);
        blocks.push(md[range.clone()].to_string());
        text.push_str(&placeholder(blocks.len()));
        last = range.end;
    }
    text.push_str(&md[last..]);
    Protected { text, blocks }
}

/// True when there is at least one block and only whitespace remains without the placeholders.
pub fn is_only_placeholders(p: &Protected) -> bool {
    let rest = (1..=p.blocks.len()).fold(p.text.clone(), |text, n| text.replace(&placeholder(n), ""));
    !p.blocks.is_empty() && rest.trim().is_empty()
}

/// What the text at an `@` can still turn into.
enum Match {
    /// A complete placeholder: its number and byte length.
    Full(usize, usize),
    /// Could still become a placeholder once more text arrives.
    Partial,
    None,
}

fn match_placeholder(s: &str) -> Match {
    let bytes = s.as_bytes();
    let prefix = PREFIX.as_bytes();
    if bytes.len() < prefix.len() {
        return if prefix.starts_with(bytes) { Match::Partial } else { Match::None };
    }
    if !bytes.starts_with(prefix) {
        return Match::None;
    }
    let digits = bytes[prefix.len()..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > MAX_DIGITS {
        return Match::None;
    }
    let after = &bytes[prefix.len() + digits..];
    let suffix = SUFFIX.as_bytes();
    if after.len() < suffix.len() && suffix.starts_with(after) {
        return Match::Partial;
    }
    if digits == 0 || !after.starts_with(suffix) {
        return Match::None;
    }
    match s[prefix.len()..prefix.len() + digits].parse() {
        Ok(n) => Match::Full(n, prefix.len() + digits + suffix.len()),
        Err(_) => Match::None,
    }
}

/// Restores placeholders in streamed engine output, holding back only text that could still
/// be the start of a placeholder.
pub struct StreamRestorer {
    blocks: Vec<String>,
    pending: String,
    used: Vec<bool>,
}

impl StreamRestorer {
    pub fn new(blocks: Vec<String>) -> Self {
        let used = vec![false; blocks.len()];
        Self { blocks, pending: String::new(), used }
    }

    /// Returns the restored text that is safe to emit now.
    pub fn push(&mut self, chunk: &str) -> String {
        self.pending.push_str(chunk);
        let mut out = String::with_capacity(self.pending.len());
        let mut i = 0;
        while let Some(offset) = self.pending[i..].find('@') {
            let at = i + offset;
            out.push_str(&self.pending[i..at]);
            match match_placeholder(&self.pending[at..]) {
                Match::Full(n, len) if (1..=self.blocks.len()).contains(&n) => {
                    out.push_str(&self.blocks[n - 1]);
                    self.used[n - 1] = true;
                    i = at + len;
                }
                Match::Partial => {
                    self.pending.drain(..at);
                    return out;
                }
                Match::Full(..) | Match::None => {
                    out.push('@');
                    i = at + 1;
                }
            }
        }
        out.push_str(&self.pending[i..]);
        self.pending.clear();
        out
    }

    /// Returns the held-back text followed by every block whose placeholder never appeared
    /// (each preceded by a blank line), plus a notice if any block had to be moved.
    pub fn finish(self) -> (String, Vec<String>) {
        let mut out = self.pending;
        let mut notices = Vec::new();
        for (block, used) in self.blocks.iter().zip(&self.used) {
            if !used {
                out.push_str("\n\n");
                out.push_str(block);
            }
        }
        if self.used.contains(&false) {
            notices.push(MOVED_NOTICE.to_string());
        }
        (out, notices)
    }
}

/// Names the input's inline code spans that are missing from the output (multiset difference).
pub fn check_inline_code(input_md: &str, output_md: &str) -> Option<String> {
    let mut remaining = md::inline_code_spans(output_md);
    let missing: Vec<String> = md::inline_code_spans(input_md)
        .into_iter()
        .filter(|span| match remaining.iter().position(|o| o == span) {
            Some(pos) => {
                remaining.swap_remove(pos);
                false
            }
            None => true,
        })
        .map(|span| format!("`{span}`"))
        .collect();
    (!missing.is_empty()).then(|| format!("Some inline code may have changed: {}", missing.join(", ")))
}
