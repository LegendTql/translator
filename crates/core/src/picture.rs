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
pub struct Paragraph {
    pub rect: Rect,
    pub text: String,
    /// The layout made it a label (a word in a row of labels, or one that looks like a label):
    /// short lowercase words in it are not translated (`needs_translation`).
    #[serde(default)]
    pub label: bool,
}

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
/// label: a word that looks like a label ("b0", "bl", "NIC"; `code_like`, `caps_label`), and a
/// word that shares its row with another single word ("bo b1 … b7"). A word on such a row is
/// not marked when it ends a sentence ("wraps.") or sits under a line of prose in its column
/// (two columns whose paragraphs end on the same row).
fn mark_labels(lines: &mut [Line]) {
    let ends_sentence = |l: &Line| l.text.ends_with(['.', '!', '?', ':', ';', '。', '！', '？', '：', '；']);
    let under_prose = |l: &Line| lines.iter().any(|o| !o.single && belongs(&o.rect, &l.rect));
    let rows: Vec<bool> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            l.single
                && !ends_sentence(l)
                && !under_prose(l)
                && lines.iter().enumerate().any(|(j, o)| i != j && o.single && side_by_side(&l.rect, &o.rect))
        })
        .collect();
    for (l, in_row) in lines.iter_mut().zip(rows) {
        let labelish = l.single && (code_like(&l.text) || caps_label(&l.text));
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
            Paragraph { rect: p.rect, text: join_words(&texts), label: p.alone }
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

fn han_count(text: &str) -> usize {
    text.chars().filter(|&c| is_han(c)).count()
}

/// Whether a Chinese-pass line reads Chinese, rather than Latin text the Chinese reader
/// sprinkled with stray ideographs (it reads italic English as "Rx （丌 the head").
///
/// On Windows, stray ideographs sit over words the English reader read, while real Chinese sits
/// where it read nothing (or Latin garbage such as "iR%lJ" over 识别): every stray line seen
/// had no Han character outside the English words, "龙 head" (an arrow) one, and every real
/// line two or more. So: at least two Han characters in words over no English word, or a line
/// mostly in Han (`MIN_HAN_SHARE`, for Chinese the English reader covered with garbage). A
/// line over no English line is the only reading there, and one Han character is enough ("是").
fn reads_chinese(line: &OcrLine, english_words: &[Rect], over_english: bool) -> bool {
    let han = line.words.iter().map(|w| han_count(&w.text)).sum::<usize>();
    if han == 0 || !over_english {
        return han > 0;
    }
    let free = line
        .words
        .iter()
        .filter(|w| !english_words.iter().any(|e| overlaps(e, &w.rect)))
        .map(|w| han_count(&w.text))
        .sum::<usize>();
    let chars = line.words.iter().flat_map(|w| w.text.chars()).filter(|c| !c.is_whitespace()).count();
    free >= 2 || (han >= 2 && han as f64 >= MIN_HAN_SHARE * chars as f64)
}

const MIN_HAN_SHARE: f64 = 0.3;

/// A Chinese-pass line combined with the English words it covers: the English reader's word
/// wherever the Chinese reader read Latin there ("3.12", not "3 彐 2"), the Chinese reader's
/// words wherever they are all Chinese ("识别", not "iR%lJ").
fn combine(chinese: OcrLine, english: Vec<OcrWord>) -> OcrLine {
    let all_cjk = |w: &OcrWord| w.text.chars().all(is_cjk);
    let english: Vec<OcrWord> = english
        .into_iter()
        .filter(|e| {
            let mut under = chinese.words.iter().filter(|z| overlaps(&z.rect, &e.rect)).peekable();
            under.peek().is_none() || !under.all(all_cjk)
        })
        .collect();
    let mut words: Vec<OcrWord> = chinese.words.into_iter().filter(|z| !english.iter().any(|e| overlaps(&e.rect, &z.rect))).collect();
    words.extend(english);
    words.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
    OcrLine { words }
}

/// The English pass, with each Chinese-pass line that reads Chinese (`reads_chinese`) combined
/// with the English lines it overlaps in their place (`combine`), or added when it overlaps
/// none. With one pass, that pass.
pub fn merge_passes(english: Option<Vec<OcrLine>>, chinese: Option<Vec<OcrLine>>) -> Vec<OcrLine> {
    let (english, chinese) = match (english, chinese) {
        (Some(e), Some(c)) => (e, c),
        (Some(e), None) => return e,
        (None, Some(c)) => return c,
        (None, None) => return Vec::new(),
    };
    let rect = |l: &OcrLine| to_line(&l.words).map(|l| l.rect);
    let english_words: Vec<Rect> = english.iter().flat_map(|l| l.words.iter().map(|w| w.rect)).collect();
    let mut kept: Vec<(Option<Rect>, OcrLine)> = english.into_iter().map(|l| (rect(&l), l)).collect();
    let mut added = Vec::new();
    for line in chinese {
        let Some(r) = rect(&line) else { continue };
        let under = |e: &Option<Rect>| e.is_some_and(|e| overlaps(&e, &r));
        if !reads_chinese(&line, &english_words, kept.iter().any(|(e, _)| under(e))) {
            continue;
        }
        let (replaced, rest): (Vec<_>, Vec<_>) = kept.into_iter().partition(|(e, _)| under(e));
        kept = rest;
        added.push(combine(line, replaced.into_iter().flat_map(|(_, l)| l.words).collect()));
    }
    kept.into_iter().map(|(_, l)| l).chain(added).collect()
}

/// The token's letters when they are all Latin; `None` for "设置" or a token with no letters.
fn latin_letters(token: &str) -> Option<Vec<char>> {
    let letters: Vec<char> = token.chars().filter(|c| c.is_alphabetic()).collect();
    (!letters.is_empty() && letters.iter().all(char::is_ascii_alphabetic)).then_some(letters)
}

/// Code rather than a word: letters mixed with digits ("b0", "IPv6", "x86_64"), or no vowels,
/// y counted as one ("Rx", "bl", "pkts", "HTTP"; not "Gym").
fn code_like(token: &str) -> bool {
    latin_letters(token).is_some_and(|letters| {
        token.chars().any(|c| c.is_ascii_digit()) || letters.iter().all(|c| !"aeiouyAEIOUY".contains(*c))
    })
}

/// An abbreviation of up to three capitals ("NIC", "CR", "CPU"), when it is the whole text.
fn caps_label(token: &str) -> bool {
    latin_letters(token).is_some_and(|letters| letters.len() <= 3 && letters.iter().all(char::is_ascii_uppercase))
}

/// A lowercase token of one or two letters ("bo", "x"): a label in a row of labels only.
fn short_label(token: &str) -> bool {
    latin_letters(token).is_some_and(|letters| letters.len() <= 2 && letters[0].is_ascii_lowercase())
}

/// False for text with no letters, for labels, and for text already in the target language.
/// Labels: code (`code_like`, every token of it), an abbreviation alone (`caps_label`), and in
/// a paragraph the layout made a `label`, a short lowercase token alone (`short_label`).
pub fn needs_translation(detector: &Detector, text: &str, label: bool, target: TargetLang) -> bool {
    if !text.chars().any(char::is_alphabetic) {
        return false;
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let is_label = match tokens.as_slice() {
        [t] => code_like(t) || caps_label(t) || (label && short_label(t)),
        _ => tokens.iter().all(|t| code_like(t) || !t.chars().any(char::is_alphabetic)),
    };
    !is_label && detector.detect(text).top != Some(target.base())
}
