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

/// Han ideographs only (no radicals, punctuation or full-width forms).
fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{2FA1F}')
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
    /// A label (see `mark_labels`): its own paragraph.
    alone: bool,
    /// One OCR word. Chinese lines come as one word per character, so not "no spaces".
    single: bool,
}

fn to_line(words: &[OcrWord]) -> Option<Line> {
    let mut it = words.iter();
    let first = it.next()?;
    let rect = it.fold(first.rect, |r, w| r.union(&w.rect));
    let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    Some(Line { rect, text: join_words(&texts), alone: false, single: words.len() == 1 })
}

/// A gap between words wider than this many line heights splits a line. Windows OCR gives
/// prose gaps of 0.1–0.5 (0.7 after "。") and a row of figure labels 1.56 and more.
const SPLIT_GAP: f64 = 1.2;

/// The line, cut where two neighbouring words are more than `SPLIT_GAP` line heights apart.
fn split_line(l: &OcrLine) -> Vec<Line> {
    let Some(whole) = to_line(&l.words) else { return Vec::new() };
    let mut pieces = Vec::new();
    let mut start = 0;
    for i in 1..l.words.len() {
        let prev = &l.words[i - 1].rect;
        if l.words[i].rect.x - prev.right() > SPLIT_GAP * whole.rect.h {
            pieces.extend(to_line(&l.words[start..i]));
            start = i;
        }
    }
    if start == 0 {
        return vec![whole];
    }
    pieces.extend(to_line(&l.words[start..]));
    for p in &mut pieces {
        p.alone = p.single;
    }
    pieces
}

/// Same row: the boxes share at least half of the lower one's height, side by side.
fn side_by_side(a: &Rect, b: &Rect) -> bool {
    let shared = a.bottom().min(b.bottom()) - a.y.max(b.y);
    shared >= 0.5 * a.h.min(b.h) && (a.right() <= b.x || b.right() <= a.x)
}

/// Marks single words that are labels in a figure, which Windows often reads as one line per
/// label: a word that shares its row with another single word ("b0 b1 … b7"), and a word
/// that looks like a label ("b0", "bl", "NIC"; `label_like`). A short last word of a
/// sentence ("box.") is not marked.
fn mark_labels(lines: &mut [Line]) {
    let rows: Vec<bool> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| l.single && lines.iter().enumerate().any(|(j, o)| i != j && o.single && side_by_side(&l.rect, &o.rect)))
        .collect();
    for (l, in_row) in lines.iter_mut().zip(rows) {
        let labelish = l.single && l.text.chars().any(char::is_alphabetic) && label_like(&l.text, false);
        l.alone |= in_row || labelish;
    }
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
    let mut lines: Vec<Line> = lines.iter().flat_map(split_line).collect();
    mark_labels(&mut lines);
    lines.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y).then(a.rect.x.total_cmp(&b.rect.x)));

    // Each paragraph: union rect, the last line's rect, and its line texts.
    struct Open { rect: Rect, last: Rect, texts: Vec<String>, alone: bool }
    let mut paras: Vec<Open> = Vec::new();
    for l in lines {
        // Several paragraphs can be open at once (columns); the nearest one below wins.
        let target = paras.iter_mut().rev().filter(|p| !p.alone && !l.alone).find(|p| belongs(&p.last, &l.rect));
        match target {
            Some(p) => {
                p.rect = p.rect.union(&l.rect);
                p.last = l.rect;
                p.texts.push(l.text);
            }
            None => paras.push(Open { rect: l.rect, last: l.rect, texts: vec![l.text], alone: l.alone }),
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

/// Chinese text, not Latin text the Chinese reader sprinkled with stray ideographs (it reads
/// italic English as "Rx 0 亡 the head"): at least two Han characters, making up at least
/// `MIN_HAN_SHARE` of the characters other than spaces.
fn mostly_chinese(line: &OcrLine) -> bool {
    let chars = line.words.iter().flat_map(|w| w.text.chars()).filter(|c| !c.is_whitespace());
    let (han, all) = chars.fold((0usize, 0usize), |(h, a), c| (h + usize::from(is_han(c)), a + 1));
    han >= 2 && han as f64 >= MIN_HAN_SHARE * all as f64
}

const MIN_HAN_SHARE: f64 = 0.3;

/// The English pass, with each mostly Chinese line of the Chinese pass in place of the
/// English-pass lines it overlaps (or added when it overlaps none). With one pass, that pass.
pub fn merge_passes(english: Option<Vec<OcrLine>>, chinese: Option<Vec<OcrLine>>) -> Vec<OcrLine> {
    let (english, chinese) = match (english, chinese) {
        (Some(e), Some(c)) => (e, c),
        (Some(e), None) => return e,
        (None, Some(c)) => return c,
        (None, None) => return Vec::new(),
    };
    let rect = |l: &OcrLine| to_line(&l.words).map(|l| l.rect);
    let mut kept: Vec<(Option<Rect>, OcrLine)> = english.into_iter().map(|l| (rect(&l), l)).collect();
    let mut added = Vec::new();
    for line in chinese {
        let Some(r) = rect(&line).filter(|_| mostly_chinese(&line)) else { continue };
        kept.retain(|(e, _)| !e.is_some_and(|e| overlaps(&e, &r)));
        added.push(line);
    }
    kept.into_iter().map(|(_, l)| l).chain(added).collect()
}

/// A label in a figure or diagram rather than a word: "b0", "NIC", "Rx", "IPv6", "pkts".
/// Latin letters only: "设置" is a word.
fn label_like(token: &str, alone: bool) -> bool {
    let letters: Vec<char> = token.chars().filter(|c| c.is_alphabetic()).collect();
    if !letters.iter().all(char::is_ascii_alphabetic) {
        return false;
    }
    let has_digit = token.chars().any(|c| c.is_ascii_digit());
    let no_vowels = letters.iter().all(|c| !"aeiouyAEIOUY".contains(*c));
    let all_caps = letters.iter().all(|c| c.is_uppercase());
    // A short word on its own ("Rx", "bo") is a label too; among other words ("I am") it isn't.
    (alone && letters.len() <= 3)
        || (all_caps && letters.len() <= 5)
        || (has_digit && !letters.is_empty())
        || no_vowels
}

/// False for text with no letters, for labels (`label_like`), and for text already in the
/// target language.
pub fn needs_translation(detector: &Detector, text: &str, target: TargetLang) -> bool {
    if !text.chars().any(char::is_alphabetic) {
        return false;
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.iter().all(|t| label_like(t, tokens.len() == 1)) {
        return false;
    }
    detector.detect(text).top != Some(target.base())
}
