//! Picture translate: turn OCR lines into paragraphs and decide what to translate.
use serde::{Deserialize, Serialize};

use crate::detect::Detector;
use crate::lang::TargetLang;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrWord { pub text: String, pub rect: Rect }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrLine { pub words: Vec<OcrWord> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paragraph { pub rect: Rect, pub text: String }

impl Rect {
    fn right(&self) -> f64 { self.x + self.w }
    fn bottom(&self) -> f64 { self.y + self.h }
    fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect { x, y, w: self.right().max(o.right()) - x, h: self.bottom().max(o.bottom()) - y }
    }
}

/// Han ideographs plus CJK punctuation and full-width forms.
fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{2E80}'..='\u{2FDF}'   // radicals
        | '\u{3000}'..='\u{303F}' // CJK symbols and punctuation
        | '\u{3400}'..='\u{4DBF}' // extension A
        | '\u{4E00}'..='\u{9FFF}' // unified ideographs
        | '\u{F900}'..='\u{FAFF}' // compatibility ideographs
        | '\u{FE30}'..='\u{FE4F}' // compatibility forms
        | '\u{FF00}'..='\u{FFEF}' // full-width forms
        | '\u{20000}'..='\u{2FA1F}') // extensions B and later
}

/// Joins words (or lines) with a space, except between two CJK neighbours.
pub fn join_words(words: &[&str]) -> String {
    let mut out = String::new();
    for w in words.iter().filter(|w| !w.is_empty()) {
        if let (Some(last), Some(first)) = (out.chars().last(), w.chars().next()) {
            if !(is_cjk(last) && is_cjk(first)) {
                out.push(' ');
            }
        }
        out.push_str(w);
    }
    out
}

struct Line {
    rect: Rect,
    text: String,
}

fn to_line(l: &OcrLine) -> Option<Line> {
    let mut it = l.words.iter();
    let first = it.next()?;
    let rect = it.fold(first.rect, |r, w| r.union(&w.rect));
    let texts: Vec<&str> = l.words.iter().map(|w| w.text.as_str()).collect();
    Some(Line { rect, text: join_words(&texts) })
}

fn belongs(prev: &Rect, next: &Rect) -> bool {
    let min_h = prev.h.min(next.h);
    let ratio = next.h / prev.h;
    if !(0.7..=1.4).contains(&ratio) {
        return false;
    }
    let gap = next.y - prev.bottom();
    // A line far above/overlapping the previous one is on the same row, not the next.
    if gap > 0.8 * min_h || gap < -0.5 * min_h {
        return false;
    }
    let overlap = prev.right().min(next.right()) - prev.x.max(next.x);
    let narrower = prev.w.min(next.w);
    (narrower > 0.0 && overlap >= 0.5 * narrower) || (prev.x - next.x).abs() <= 1.5 * min_h
}

/// Groups OCR lines (any order) into paragraphs in reading order.
pub fn group_paragraphs(lines: &[OcrLine]) -> Vec<Paragraph> {
    let mut lines: Vec<Line> = lines.iter().filter_map(to_line).collect();
    lines.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y).then(a.rect.x.total_cmp(&b.rect.x)));

    // Each paragraph: union rect, the last line's rect, and its line texts.
    struct Open { rect: Rect, last: Rect, texts: Vec<String> }
    let mut paras: Vec<Open> = Vec::new();
    for l in lines {
        // Several paragraphs can be open at once (columns); the nearest one below wins.
        let target = paras.iter_mut().rev().find(|p| belongs(&p.last, &l.rect));
        match target {
            Some(p) => {
                p.rect = p.rect.union(&l.rect);
                p.last = l.rect;
                p.texts.push(l.text);
            }
            None => paras.push(Open { rect: l.rect, last: l.rect, texts: vec![l.text] }),
        }
    }

    // Reading order: by top (within half a line height counts as equal), then left.
    paras.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    let mut rows: Vec<Vec<Open>> = Vec::new();
    let mut row_top = f64::NEG_INFINITY;
    let mut row_tol = 0.0;
    for p in paras {
        if rows.is_empty() || p.rect.y - row_top > row_tol {
            row_top = p.rect.y;
            row_tol = 0.5 * p.last.h;
            rows.push(Vec::new());
        }
        rows.last_mut().unwrap().push(p);
    }
    rows.into_iter()
        .flat_map(|mut row| {
            row.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
            row
        })
        .map(|p| {
            let texts: Vec<&str> = p.texts.iter().map(String::as_str).collect();
            Paragraph { rect: p.rect, text: join_words(&texts) }
        })
        .collect()
}

/// Area shared by `a` and `b`.
fn intersection(a: &Rect, b: &Rect) -> f64 {
    let w = a.right().min(b.right()) - a.x.max(b.x);
    let h = a.bottom().min(b.bottom()) - a.y.max(b.y);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// Covering at least half of the smaller box.
fn overlaps(a: &Rect, b: &Rect) -> bool {
    let inter = intersection(a, b);
    inter > 0.0 && inter >= 0.5 * (a.w * a.h).min(b.w * b.h)
}

/// The English pass, with each Chinese-pass line that has Chinese characters in place of the
/// English-pass lines it overlaps (or added when it overlaps none). With one pass, that pass.
pub fn merge_passes(english: Option<Vec<OcrLine>>, chinese: Option<Vec<OcrLine>>) -> Vec<OcrLine> {
    let (english, chinese) = match (english, chinese) {
        (Some(e), Some(c)) => (e, c),
        (Some(e), None) => return e,
        (None, Some(c)) => return c,
        (None, None) => return Vec::new(),
    };
    let rect = |l: &OcrLine| to_line(l).map(|l| l.rect);
    let mut kept: Vec<(Option<Rect>, OcrLine)> = english.into_iter().map(|l| (rect(&l), l)).collect();
    let mut added = Vec::new();
    for line in chinese {
        let has_cjk = line.words.iter().any(|w| w.text.chars().any(is_cjk));
        let Some(r) = rect(&line).filter(|_| has_cjk) else { continue };
        kept.retain(|(e, _)| !e.is_some_and(|e| overlaps(&e, &r)));
        added.push(line);
    }
    kept.into_iter().map(|(_, l)| l).chain(added).collect()
}

/// False for text with no letters and for text already in the target language.
pub fn needs_translation(detector: &Detector, text: &str, target: TargetLang) -> bool {
    if !text.chars().any(char::is_alphabetic) {
        return false;
    }
    detector.detect(text).top != Some(target.base())
}
