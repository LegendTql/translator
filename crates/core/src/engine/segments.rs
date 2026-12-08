//! Markdown ⇄ HTML segments for HTML-aware machine translation (Google, DeepL).
//!
//! Only the inline content of each leaf block (paragraph, heading, list item text, table
//! cell) is sent, as HTML; block syntax and code blocks never leave the source. Everything
//! that must survive untouched (inline code, link destinations, images, inline HTML,
//! autolinks, bare URLs, backslash escapes, entities) is a numbered [`Keep`] restored from
//! the source text, so an engine that returns the HTML unchanged reproduces the input
//! byte-for-byte.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use html_escape::encode_text;
use pulldown_cmark::{BrokenLink, CowStr, Event, LinkType, Parser, Tag, TagEnd};
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};

use crate::md::{self, InlineRun};

/// An opaque inline item (or delimiter) restored verbatim from the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keep {
    pub original: String,
}

/// One inline run as HTML for the engine, plus the keeps its `data-k` / `data-d` attributes index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub run: InlineRun,
    pub html: String,
    pub keeps: Vec<Keep>,
}

/// Segments for every inline run of `md`, in source order.
pub fn to_segments(md: &str) -> Vec<Segment> {
    let labels = reference_labels(md);
    md::inline_runs(md)
        .into_iter()
        .map(|run| {
            let source = strip_cont_prefix(&md[run.range.clone()], &run.cont_prefix);
            let (html, keeps) = build_html(&source, &labels);
            Segment { run, html, keeps }
        })
        .collect()
}

/// Markdown for one segment from the engine's HTML. Keeps whose `data-k` element the engine
/// dropped are appended at the end so no inline code or link destination is lost.
pub fn segment_to_markdown(seg: &Segment, translated_html: &str) -> String {
    let mut conv = Converter { keeps: &seg.keeps, used: HashSet::new(), out: String::new() };
    conv.children(Html::parse_fragment(translated_html).root_element());
    let Converter { mut used, mut out, .. } = conv;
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

/// Replaces each segment's run with its translation, back to front; after every `'\n'` of a
/// translation the run's container prefix (e.g. `"> "`) is inserted again.
pub fn splice(md: &str, segs: &[Segment], translated_md: &[String]) -> String {
    let mut out = md.to_string();
    for (seg, text) in segs.iter().zip(translated_md).rev() {
        let prefix = &seg.run.cont_prefix;
        let text = if prefix.is_empty() { text.clone() } else { text.replace('\n', &format!("\n{prefix}")) };
        out.replace_range(seg.run.range.clone(), &text);
    }
    out
}

/// Removes the container prefix from continuation lines; lazy lines without it stay as they are.
fn strip_cont_prefix(slice: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        return slice.to_string();
    }
    let mut lines = slice.split('\n');
    let mut out = lines.next().unwrap_or_default().to_string();
    for line in lines {
        out.push('\n');
        out.push_str(line.strip_prefix(prefix).unwrap_or(line));
    }
    out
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
/// become tags or keeps.
struct Builder<'a> {
    src: &'a str,
    html: String,
    keeps: Vec<Keep>,
    cursor: usize,
}

fn build_html(src: &str, labels: &HashSet<String>) -> (String, Vec<Keep>) {
    let known = |link: BrokenLink<'_>| {
        labels
            .contains(&normalize_label(&link.reference))
            .then(|| (CowStr::from(""), CowStr::from("")))
    };
    let parser = Parser::new_with_broken_link_callback(src, md::options(), Some(known));
    let mut b = Builder { src, html: String::new(), keeps: Vec::new(), cursor: 0 };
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

    /// Emits the source text region from the cursor to `end`: bare URLs, escapes and entities
    /// as keep spans, everything else as escaped text.
    fn text_until(&mut self, end: usize) {
        if end <= self.cursor {
            return;
        }
        let text = &self.src[self.cursor..end];
        self.cursor = end;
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
                Node::Text(text) => self.out.push_str(text),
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
        let _ = write!(self.out, "{lead}{delim}{core}{delim}{trail}");
    }
}
