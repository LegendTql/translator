//! Code-block and formula protection: code blocks are swapped for `@@CODE_BLOCK_n@@` and LaTeX
//! formulas for `@@MATH_n@@` placeholders before translation, and restored byte-for-byte from
//! the (streamed) engine output.

use std::ops::Range;

use crate::{math, md};

const SUFFIX: &str = "@@";
/// Longest digit run held back while waiting for a placeholder's closing `@@`.
const MAX_DIGITS: usize = 10;

/// What a placeholder stands for. Each kind is numbered from 1 on its own; the discriminant
/// is the kind's index in `KINDS` and in `StreamRestorer`'s lists.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Code = 0,
    Math = 1,
}

const KINDS: [Kind; 2] = [Kind::Code, Kind::Math];

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Kind::Code => "@@CODE_BLOCK_",
            Kind::Math => "@@MATH_",
        }
    }

    fn moved_notice(self) -> &'static str {
        match self {
            Kind::Code => "A code block was moved to the end",
            Kind::Math => "A formula was moved to the end",
        }
    }
}

fn placeholder(kind: Kind, n: usize) -> String {
    format!("{}{n}{SUFFIX}", kind.prefix())
}

pub struct Protected {
    pub text: String,
    /// `blocks[i]` is the original source slice behind `@@CODE_BLOCK_{i+1}@@`.
    pub blocks: Vec<String>,
    /// `math[i]` is the original formula (delimiters included) behind `@@MATH_{i+1}@@`.
    pub math: Vec<String>,
}

/// Replaces each code block range with `@@CODE_BLOCK_{i+1}@@` and each formula with
/// `@@MATH_{i+1}@@`, numbering each kind in source order. A formula's placeholder stays inline.
pub fn protect(md: &str) -> Protected {
    let mut items: Vec<(Range<usize>, Kind)> = md::code_block_ranges(md)
        .into_iter()
        .map(|r| (r, Kind::Code))
        .chain(math::math_spans(md).into_iter().map(|s| (s.range, Kind::Math)))
        .collect();
    items.sort_by_key(|(r, _)| r.start);
    let mut text = String::with_capacity(md.len());
    let mut blocks = Vec::new();
    let mut formulas = Vec::new();
    let mut last = 0;
    for (range, kind) in items {
        text.push_str(&md[last..range.start]);
        let list = if kind == Kind::Code { &mut blocks } else { &mut formulas };
        list.push(md[range.clone()].to_string());
        text.push_str(&placeholder(kind, list.len()));
        last = range.end;
    }
    text.push_str(&md[last..]);
    Protected { text, blocks, math: formulas }
}

/// True when there is at least one block or formula and only whitespace remains without the placeholders.
pub fn is_only_placeholders(p: &Protected) -> bool {
    let mut rest = p.text.clone();
    for (kind, len) in [(Kind::Code, p.blocks.len()), (Kind::Math, p.math.len())] {
        for n in 1..=len {
            rest = rest.replace(&placeholder(kind, n), "");
        }
    }
    !(p.blocks.is_empty() && p.math.is_empty()) && rest.trim().is_empty()
}

/// What the text at an `@` can still turn into.
enum Match {
    /// A complete placeholder: its kind, number and byte length.
    Full(Kind, usize, usize),
    /// Could still become a placeholder once more text arrives.
    Partial,
    None,
}

fn match_placeholder(s: &str) -> Match {
    let mut partial = false;
    for kind in KINDS {
        match match_kind(s, kind) {
            full @ Match::Full(..) => return full,
            Match::Partial => partial = true,
            Match::None => {}
        }
    }
    if partial { Match::Partial } else { Match::None }
}

fn match_kind(s: &str, kind: Kind) -> Match {
    let bytes = s.as_bytes();
    let prefix = kind.prefix().as_bytes();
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
        Ok(n) => Match::Full(kind, n, prefix.len() + digits + suffix.len()),
        Err(_) => Match::None,
    }
}

/// Restores placeholders in streamed engine output, holding back only text that could still
/// be the start of a placeholder.
pub struct StreamRestorer {
    /// Originals per kind, indexed like `KINDS`.
    items: [Vec<String>; 2],
    used: [Vec<bool>; 2],
    pending: String,
}

impl StreamRestorer {
    /// A restorer for code blocks only.
    pub fn new(blocks: Vec<String>) -> Self {
        Self::with_math(blocks, Vec::new())
    }

    /// A restorer for code blocks and formulas, as [`protect`] returns them.
    pub fn with_math(blocks: Vec<String>, math: Vec<String>) -> Self {
        let used = [vec![false; blocks.len()], vec![false; math.len()]];
        Self { items: [blocks, math], used, pending: String::new() }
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
                Match::Full(kind, n, len) if (1..=self.items[kind as usize].len()).contains(&n) => {
                    out.push_str(&self.items[kind as usize][n - 1]);
                    self.used[kind as usize][n - 1] = true;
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

    /// Returns the held-back text followed by every block, then every formula, whose
    /// placeholder never appeared (each preceded by a blank line), plus a notice per kind
    /// that had to be moved.
    pub fn finish(self) -> (String, Vec<String>) {
        let mut out = self.pending;
        let mut notices = Vec::new();
        for kind in KINDS {
            let (items, used) = (&self.items[kind as usize], &self.used[kind as usize]);
            for (item, used) in items.iter().zip(used) {
                if !used {
                    out.push_str("\n\n");
                    out.push_str(item);
                }
            }
            if used.contains(&false) {
                notices.push(kind.moved_notice().to_string());
            }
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
