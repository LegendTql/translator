//! Markdown ⇄ HTML segments for HTML-aware machine translation (Google, DeepL).
//!
//! Only the inline content of each leaf block (paragraph, heading, list item text, table
//! cell) is sent, as HTML; block syntax and code blocks never leave the source. Everything
//! that must survive untouched (inline code, link destinations, images, inline HTML,
//! autolinks, bare URLs, backslash escapes, entities, LaTeX formulas) is a numbered [`Keep`]
//! restored from the source text, so an engine that returns the HTML unchanged reproduces the
//! input byte-for-byte.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use html_escape::encode_text;
use pulldown_cmark::{BrokenLink, CowStr, Event, LinkType, Parser, Tag, TagEnd};
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};

use crate::math::{self, MathSpan};
use crate::md::{self, InlineRun};

/// An opaque inline item (or delimiter) restored verbatim from the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keep {
    pub original: String,
}

/// One inline run as HTML for the engine, plus the keeps its `data-k` / `data-d` attributes index.
/// `line_prefixes[i]` is the container prefix (e.g. `"> "`, `"  "`) of the run's source line
/// `i + 1`; it is empty for a lazy continuation line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub run: InlineRun,
    pub html: String,
    pub keeps: Vec<Keep>,
    pub line_prefixes: Vec<String>,
}

/// Segments for every inline run of `md`, in source order.
pub fn to_segments(md: &str) -> Vec<Segment> {
    let labels = reference_labels(md);
    // Runs come from the masked text, so a multi-line formula is never split into blocks.
    md::inline_runs(&mask_math(md, &math::math_spans(md)))
        .into_iter()
        .map(|run| {
            let (source, line_prefixes) = split_line_prefixes(&md[run.range.clone()]);
            let (html, keeps) = build_html(&source, &labels);
            Segment { run, html, keeps, line_prefixes }
        })
        .collect()
}

/// Markdown for one segment from the engine's HTML. Keeps whose `data-k` element the engine
/// dropped are appended at the end so no inline code or link destination is lost.
pub fn segment_to_markdown(seg: &Segment, translated_html: &str) -> String {
    let mut conv = Converter { keeps: &seg.keeps, used: HashSet::new(), out: String::new() };
    conv.children(Html::parse_fragment(translated_html).root_element());
    let Converter { mut used, out, .. } = conv;
    let mut out = resolve_underscores(&out);
    for (k, is_link) in content_keeps(seg) {
        if used.insert(k) {
            if is_link {
                out.push('[');
            }
            out.push_str(&seg.keeps[k].original);
        }
    }
    out
}

/// Replaces each segment's run with its translation, back to front. After the k-th `'\n'` of
/// a translation the container prefix of source line k is inserted again; lines beyond the
/// source's get the last line's prefix (or `run.cont_prefix` for a single-line run).
pub fn splice(md: &str, segs: &[Segment], translated_md: &[String]) -> String {
    let mut out = md.to_string();
    for (seg, text) in segs.iter().zip(translated_md).rev() {
        let mut prefixed = String::with_capacity(text.len());
        for (k, line) in text.split('\n').enumerate() {
            if k > 0 {
                let prefix = seg.line_prefixes.get(k - 1).or(seg.line_prefixes.last()).unwrap_or(&seg.run.cont_prefix);
                prefixed.push('\n');
                prefixed.push_str(prefix);
            }
            prefixed.push_str(line);
        }
        out.replace_range(seg.run.range.clone(), &prefixed);
    }
    out
}

/// Splits each continuation line's container prefix off the run's source: the leading `>`,
/// spaces and tabs. Inside a run this never takes content: a continuation line starting with
/// `>` would open a block quote and end the run, and leading whitespace of a paragraph line is
/// not content. Returns the stripped source and the prefix of each continuation line.
fn split_line_prefixes(slice: &str) -> (String, Vec<String>) {
    let mut lines = slice.split('\n');
    let mut source = lines.next().unwrap_or_default().to_string();
    let mut prefixes = Vec::new();
    for line in lines {
        let len = line.find(|c: char| !matches!(c, '>' | ' ' | '\t')).unwrap_or(line.len());
        prefixes.push(line[..len].to_string());
        source.push('\n');
        source.push_str(&line[len..]);
    }
    (source, prefixes)
}

/// `src` with each formula replaced by `$x…x$` of the same byte length, so the parser sees one
/// plain word there: no emphasis, link, line break or block can start or end inside a formula.
fn mask_math(src: &str, spans: &[MathSpan]) -> String {
    let mut bytes = src.as_bytes().to_vec();
    for span in spans {
        bytes[span.range.clone()].fill(b'x');
        bytes[span.range.start] = b'$';
        bytes[span.range.end - 1] = b'$';
    }
    // Formulas start and end at ASCII delimiters, so only whole characters were replaced.
    String::from_utf8(bytes).unwrap_or_else(|_| src.to_string())
}

/// Normalized labels of the document's link reference definitions, so `[text][ref]` in a run
/// parsed on its own is still recognized as a link.
fn reference_labels(md: &str) -> HashSet<String> {
    Parser::new_ext(md, md::options())
        .reference_definitions()
        .iter()
        .map(|(label, _)| normalize_label(label))
        .collect()
}

fn normalize_label(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Backslash escapes and character references, which the parser decodes.
static ESCAPE_OR_ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\[!-/:-@\[-`{-~]|&(?:#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[A-Za-z][A-Za-z0-9]{1,31});")
        .expect("valid escape regex")
});

enum Frame {
    /// Emphasis, strong or strikethrough with its delimiter length.
    Delim(usize),
    /// Inline link: keep index of its `](dest "title")` suffix and where its text starts.
    Link { keep: usize, text_start: usize },
}

/// Walks the parsed run with offsets. Source text between structural events is a text region
/// (emitted from the source itself, so nothing the parser decoded is lost); structural events
/// become tags or keeps. The run is parsed with its formulas masked, so each formula lies
/// inside one text region.
struct Builder<'a> {
    src: &'a str,
    html: String,
    keeps: Vec<Keep>,
    cursor: usize,
    math: Vec<MathSpan>,
}

fn build_html(src: &str, labels: &HashSet<String>) -> (String, Vec<Keep>) {
    let known = |link: BrokenLink<'_>| {
        labels
            .contains(&normalize_label(&link.reference))
            .then(|| (CowStr::from(""), CowStr::from("")))
    };
    let math = math::math_spans(src);
    let masked = mask_math(src, &math);
    let parser = Parser::new_with_broken_link_callback(&masked, md::options(), Some(known));
    let mut b = Builder { src, html: String::new(), keeps: Vec::new(), cursor: 0, math };
    let mut stack: Vec<Frame> = Vec::new();
    let mut opaque_depth = 0usize;
    let mut last_end = 0usize;
    for (event, r) in parser.into_offset_iter() {
        if opaque_depth > 0 {
            match event {
                Event::Start(_) => opaque_depth += 1,
                Event::End(_) => opaque_depth -= 1,
                _ => {}
            }
            if opaque_depth == 0 {
                last_end = r.end;
            }
            continue;
        }
        let updates_last_end = match &event {
            Event::Start(_) => false,
            Event::End(tag) => is_inline_end(tag),
            _ => true,
        };
        match event {
            Event::Start(tag @ (Tag::Emphasis | Tag::Strong | Tag::Strikethrough)) => {
                let (name, len) = match tag {
                    Tag::Emphasis => ("em", 1),
                    Tag::Strong => ("strong", 2),
                    _ => ("del", src[r.clone()].chars().take_while(|&c| c == '~').count().min(2)),
                };
                b.text_until(r.start);
                let k = b.keep(&src[r.start..r.start + len]);
                let _ = write!(b.html, r#"<{name} data-d="{k}">"#);
                b.cursor = r.start + len;
                stack.push(Frame::Delim(len));
            }
            Event::End(tag @ (TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough)) => {
                let len = match stack.pop() {
                    Some(Frame::Delim(len)) => len,
                    _ => 0,
                };
                b.text_until(r.end - len);
                b.html.push_str(match tag {
                    TagEnd::Emphasis => "</em>",
                    TagEnd::Strong => "</strong>",
                    _ => "</del>",
                });
                b.cursor = r.end;
            }
            Event::Start(Tag::Link { link_type: LinkType::Inline, .. }) => {
                b.text_until(r.start);
                let k = b.keep("");
                let _ = write!(b.html, r#"<a data-k="{k}">"#);
                b.cursor = r.start + 1;
                stack.push(Frame::Link { keep: k, text_start: r.start + 1 });
            }
            Event::End(TagEnd::Link) => {
                if let Some(Frame::Link { keep, text_start }) = stack.pop() {
                    let text_end = last_end.max(text_start);
                    b.text_until(text_end);
                    b.html.push_str("</a>");
                    b.keeps[keep].original = src[text_end..r.end].to_string();
                    b.cursor = r.end;
                }
            }
            Event::Start(Tag::Link { .. } | Tag::Image { .. } | Tag::CodeBlock(_) | Tag::HtmlBlock) => {
                b.keep_item(r.clone());
                opaque_depth = 1;
            }
            Event::Code(_)
            | Event::InlineHtml(_)
            | Event::Html(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_) => b.keep_item(r.clone()),
            Event::SoftBreak => b.line_break(r.clone(), "\n", "<br data-s"),
            Event::HardBreak => b.line_break(r.clone(), "  \n", "<br"),
            // Text and block structure stay in the source text region.
            _ => {}
        }
        if updates_last_end {
            last_end = r.end;
        }
    }
    b.text_until(src.len());
    (b.html, b.keeps)
}

fn is_inline_end(tag: &TagEnd) -> bool {
    matches!(tag, TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image)
}

impl Builder<'_> {
    fn keep(&mut self, original: &str) -> usize {
        self.keeps.push(Keep { original: original.to_string() });
        self.keeps.len() - 1
    }

    fn keep_span(&mut self, original: &str) {
        let k = self.keep(original);
        let _ = write!(self.html, r#"<span translate="no" data-k="{k}">{}</span>"#, encode_text(original));
    }

    /// The source of `r` as a keep span, after the text before it.
    fn keep_item(&mut self, r: std::ops::Range<usize>) {
        self.text_until(r.start);
        self.keep_span(&self.src[r.clone()]);
        self.cursor = r.end;
    }

    /// `<br …>`; a break written differently from `canonical` carries its source as a keep.
    fn line_break(&mut self, r: std::ops::Range<usize>, canonical: &str, open: &str) {
        self.text_until(r.start);
        let source = &self.src[r.clone()];
        self.html.push_str(open);
        if source != canonical {
            let k = self.keep(source);
            let _ = write!(self.html, r#" data-k="{k}""#);
        }
        self.html.push('>');
        self.cursor = r.end;
    }

    /// Emits the source text region from the cursor to `end`: formulas, bare URLs, escapes and
    /// entities as keep spans, everything else as escaped text.
    fn text_until(&mut self, end: usize) {
        if end <= self.cursor {
            return;
        }
        let (src, start) = (self.src, self.cursor);
        self.cursor = end;
        let inside: Vec<_> = self.math.iter().filter(|m| m.range.start >= start && m.range.end <= end).cloned().collect();
        let mut last = start;
        for m in inside {
            self.text(&src[last..m.range.start]);
            self.keep_span(&src[m.range.clone()]);
            last = m.range.end;
        }
        self.text(&src[last..end]);
    }

    /// Text without formulas: bare URLs, escapes and entities as keep spans.
    fn text(&mut self, text: &str) {
        let mut last = 0;
        for url in md::bare_urls(text) {
            self.plain(&text[last..url.start]);
            self.keep_span(&text[url.clone()]);
            last = url.end;
        }
        self.plain(&text[last..]);
    }

    fn plain(&mut self, text: &str) {
        let mut last = 0;
        for m in ESCAPE_OR_ENTITY.find_iter(text) {
            self.html.push_str(&encode_text(&text[last..m.start()]));
            self.keep_span(m.as_str());
            last = m.end();
        }
        self.html.push_str(&encode_text(&text[last..]));
    }
}

/// Keep indices referenced by `<a data-k>` / `<span data-k>` in the segment's own HTML, with
/// whether each is a link suffix.
fn content_keeps(seg: &Segment) -> Vec<(usize, bool)> {
    let selector = Selector::parse("a[data-k], span[data-k]").expect("valid selector");
    Html::parse_fragment(&seg.html)
        .select(&selector)
        .filter_map(|e| keep_index(e, "data-k", &seg.keeps).map(|k| (k, e.value().name() == "a")))
        .collect()
}

fn keep_index(el: ElementRef<'_>, attr: &str, keeps: &[Keep]) -> Option<usize> {
    el.value().attr(attr)?.trim().parse().ok().filter(|&k| k < keeps.len())
}

struct Converter<'a> {
    keeps: &'a [Keep],
    used: HashSet<usize>,
    out: String,
}

impl Converter<'_> {
    fn children(&mut self, el: ElementRef<'_>) {
        for child in el.children() {
            match child.value() {
                Node::Text(text) => self.out.extend(text.chars().filter(|&c| underscore_marker(c).is_none())),
                Node::Element(_) => {
                    if let Some(child) = ElementRef::wrap(child) {
                        self.element(child);
                    }
                }
                _ => {}
            }
        }
    }

    fn element(&mut self, el: ElementRef<'_>) {
        let k = keep_index(el, "data-k", self.keeps);
        match (el.value().name(), k) {
            ("br", Some(k)) => self.out.push_str(&self.keeps[k].original),
            ("br", None) => self.out.push_str(if el.value().attr("data-s").is_some() { "\n" } else { "  \n" }),
            ("span", Some(k)) => {
                self.used.insert(k);
                self.out.push_str(&self.keeps[k].original);
            }
            ("a", Some(k)) => {
                self.used.insert(k);
                self.out.push('[');
                self.children(el);
                self.out.push_str(&self.keeps[k].original);
            }
            ("em", _) => self.delimited(el, "*"),
            ("strong", _) => self.delimited(el, "**"),
            ("del", _) => self.delimited(el, "~~"),
            _ => self.children(el),
        }
    }

    /// `delim inner delim`, using the source delimiter from `data-d` when present; whitespace
    /// an engine put just inside the tag moves outside so the emphasis stays valid Markdown.
    fn delimited(&mut self, el: ElementRef<'_>, default: &str) {
        let delim = keep_index(el, "data-d", self.keeps)
            .map(|k| self.keeps[k].original.as_str())
            .filter(|d| !d.is_empty() && d.chars().all(|c| matches!(c, '*' | '_' | '~')))
            .unwrap_or(default);
        let outer = std::mem::take(&mut self.out);
        self.children(el);
        let inner = std::mem::replace(&mut self.out, outer);
        let core = inner.trim();
        if core.is_empty() {
            self.out.push_str(&inner);
            return;
        }
        let lead = &inner[..inner.len() - inner.trim_start().len()];
        let trail = &inner[inner.trim_end().len()..];
        if delim.contains('_') {
            // Whether `_` still works depends on the final neighbours: decided by `resolve_underscores`.
            let (open, close) = if delim.len() >= 2 { (OPEN_2, CLOSE_2) } else { (OPEN_1, CLOSE_1) };
            let _ = write!(self.out, "{lead}{open}{core}{close}{trail}");
        } else {
            let _ = write!(self.out, "{lead}{delim}{core}{delim}{trail}");
        }
    }
}

/// Placeholders for `_` / `__` delimiters (Unicode noncharacters, never in real text).
const OPEN_1: char = '\u{FDD0}';
const OPEN_2: char = '\u{FDD1}';
const CLOSE_1: char = '\u{FDD2}';
const CLOSE_2: char = '\u{FDD3}';

/// `(is_open, delimiter length)` of a placeholder.
fn underscore_marker(c: char) -> Option<(bool, usize)> {
    match c {
        OPEN_1 => Some((true, 1)),
        OPEN_2 => Some((true, 2)),
        CLOSE_1 => Some((false, 1)),
        CLOSE_2 => Some((false, 2)),
        _ => None,
    }
}

/// Replaces delimiter placeholders: `_` / `__` where the character before the opening and
/// after the closing run is whitespace, punctuation, another delimiter or the text's edge;
/// otherwise (e.g. CJK text right next to it, where `_` would stay literal) `*` / `**`.
fn resolve_underscores(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let flank_ok = |i: Option<usize>| {
        i.and_then(|i| chars.get(i)).is_none_or(|&c| !c.is_alphanumeric() || underscore_marker(c).is_some())
    };
    let mut delim_char: Vec<char> = chars.iter().map(|_| '_').collect();
    let mut opens = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        match underscore_marker(c) {
            Some((true, _)) => opens.push(i),
            Some((false, _)) => {
                if let Some(o) = opens.pop() {
                    if !(flank_ok(o.checked_sub(1)) && flank_ok(Some(i + 1))) {
                        delim_char[o] = '*';
                        delim_char[i] = '*';
                    }
                }
            }
            None => {}
        }
    }
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        match underscore_marker(c) {
            Some((_, len)) => out.extend(std::iter::repeat_n(delim_char[i], len)),
            None => out.push(c),
        }
    }
    out
}
