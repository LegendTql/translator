//! Segment HTML ⇄ plain text with numbered `⟦n⟧` tokens, for engines that only take text.
//!
//! Every tag of a segment becomes one token, and a whole keep span
//! (`<span translate="no" …>…</span>`) becomes one token, so its content never reaches the
//! engine. Text between tags is sent entity-decoded and re-escaped on the way back.

use std::fmt::Write as _;
use std::sync::LazyLock;

use html_escape::{decode_html_entities, encode_text};
use regex::Regex;

/// A segment as plain text: `text` with `⟦n⟧` where `tags[n]` (exact HTML source) was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokenized {
    pub text: String,
    pub tags: Vec<String>,
}

const KEEP_OPEN: &str = r#"<span translate="no""#;
const KEEP_CLOSE: &str = "</span>";

/// `⟦n⟧` and the variants an engine may turn it into: spaces inside the brackets,
/// full-width `［n］`, `【n】`, and ASCII `[[n]]`.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"⟦\s*(\d+)\s*⟧|［\s*(\d+)\s*］|【\s*(\d+)\s*】|\[\[\s*(\d+)\s*\]\]").expect("valid token regex")
});

/// Tokenizes one segment's HTML (as built by `segments`). The text never contains `'\n'`:
/// line breaks are `<br>` tags. Source text that already looks like a token is itself
/// carried as a token, so it can't be mistaken for one on the way back.
pub fn tokenize(segment_html: &str) -> Tokenized {
    let mut t = Tokenized { text: String::new(), tags: Vec::new() };
    let mut rest = segment_html;
    while let Some(lt) = rest.find('<') {
        t.push_text(&rest[..lt]);
        let tag = &rest[lt..];
        let end = if tag.starts_with(KEEP_OPEN) {
            tag.find(KEEP_CLOSE).map(|i| i + KEEP_CLOSE.len())
        } else {
            tag.find('>').map(|i| i + 1)
        };
        let Some(end) = end else {
            t.push_text(tag);
            rest = "";
            break;
        };
        t.push_token(&tag[..end]);
        rest = &tag[end..];
    }
    t.push_text(rest);
    t
}

impl Tokenized {
    /// Whether there is anything to translate besides tokens and whitespace.
    pub fn has_text(&self) -> bool {
        TOKEN.split(&self.text).any(|s| s.chars().any(|c| !c.is_whitespace()))
    }

    fn push_token(&mut self, html: &str) {
        let _ = write!(self.text, "⟦{}⟧", self.tags.len());
        self.tags.push(html.to_string());
    }

    fn push_text(&mut self, html: &str) {
        let decoded = decode_html_entities(html).replace(['\n', '\r'], " ");
        let mut last = 0;
        for m in TOKEN.find_iter(&decoded) {
            self.text.push_str(&decoded[last..m.start()]);
            self.push_token(&encode_text(m.as_str()));
            last = m.end();
        }
        self.text.push_str(&decoded[last..]);
    }
}

/// HTML for a translated line: each token (in any tolerated spelling) becomes `tags[n]`, the
/// text between is HTML-escaped. Unknown and repeated tokens are dropped; a missing keep is
/// restored later by `segment_to_markdown`, which appends keeps the HTML lacks.
pub fn detokenize(translated: &str, tags: &[String]) -> String {
    let mut out = String::with_capacity(translated.len());
    let mut used = vec![false; tags.len()];
    let mut last = 0;
    for c in TOKEN.captures_iter(translated) {
        let m = c.get(0).expect("whole match");
        out.push_str(&encode_text(&translated[last..m.start()]));
        last = m.end();
        let n = c.iter().skip(1).flatten().next().and_then(|g| g.as_str().parse::<usize>().ok());
        if let Some(n) = n.filter(|&n| n < tags.len() && !used[n]) {
            used[n] = true;
            out.push_str(&tags[n]);
        }
    }
    out.push_str(&encode_text(&translated[last..]));
    out
}
