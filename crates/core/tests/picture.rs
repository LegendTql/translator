use translator_core::picture::*;
use translator_core::{Detector, SourceLang, TargetLang};

fn line(text: &str, x: f64, y: f64, w: f64, h: f64) -> OcrLine {
    OcrLine { words: vec![OcrWord { text: text.into(), rect: Rect { x, y, w, h } }] }
}

#[test]
fn join_words_spaces_latin_not_cjk() {
    assert_eq!(join_words(&["Hello", "world"]), "Hello world");
    assert_eq!(join_words(&["设", "置"]), "设置");
    assert_eq!(join_words(&["打开", "README", "文件"]), "打开 README 文件");
}

#[test]
fn three_lines_one_paragraph() {
    let ps = group_paragraphs(&[line("one", 10.0, 10.0, 100.0, 18.0), line("two", 10.0, 32.0, 120.0, 18.0), line("three", 10.0, 54.0, 80.0, 18.0)]);
    assert_eq!(ps.len(), 1);
    assert_eq!(ps[0].text, "one two three");
    assert_eq!(ps[0].rect, Rect { x: 10.0, y: 10.0, w: 120.0, h: 62.0 });
    let zh = group_paragraphs(&[line("你好", 10.0, 10.0, 40.0, 18.0), line("世界", 10.0, 32.0, 40.0, 18.0)]);
    assert_eq!(zh[0].text, "你好世界");
}

#[test]
fn heading_not_merged_into_body() {
    let ps = group_paragraphs(&[line("Title", 10.0, 10.0, 200.0, 30.0), line("body one", 10.0, 45.0, 200.0, 16.0), line("body two", 10.0, 65.0, 200.0, 16.0)]);
    assert_eq!(ps.len(), 2);
    assert_eq!(ps[1].text, "body one body two");
}

#[test]
fn columns_not_merged() {
    let ps = group_paragraphs(&[line("left", 10.0, 10.0, 100.0, 18.0), line("right", 510.0, 10.0, 100.0, 18.0)]);
    assert_eq!(ps.len(), 2);
}

#[test]
fn two_columns_keep_their_own_lines() {
    let ps = group_paragraphs(&[
        line("l1", 10.0, 10.0, 100.0, 18.0), line("r1", 510.0, 10.0, 100.0, 18.0),
        line("l2", 10.0, 32.0, 100.0, 18.0), line("r2", 510.0, 32.0, 100.0, 18.0),
    ]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["l1 l2", "r1 r2"]);
}

#[test]
fn big_gap_splits() {
    // gap = 50 - 28 = 22 > 0.8 * 18
    let ps = group_paragraphs(&[line("a", 10.0, 10.0, 100.0, 18.0), line("b", 10.0, 50.0, 100.0, 18.0)]);
    assert_eq!(ps.len(), 2);
}

#[test]
fn reading_order_top_then_left() {
    let ps = group_paragraphs(&[
        line("c", 10.0, 100.0, 50.0, 18.0),
        line("b", 300.0, 14.0, 50.0, 18.0),
        line("a", 10.0, 10.0, 50.0, 18.0),
    ]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
}

#[test]
fn choose_pass_prefers_chinese_when_cjk() {
    let en = vec![line("garbled", 0.0, 0.0, 10.0, 10.0)];
    let zh = vec![line("设置 ab ab", 0.0, 0.0, 10.0, 10.0)]; // 2 of 8 non-space = 25%
    assert_eq!(choose_pass(Some(en.clone()), Some(zh.clone())), zh);
    let low = vec![line("设 abcdefghi", 0.0, 0.0, 10.0, 10.0)]; // 1 of 10
    assert_eq!(choose_pass(Some(en.clone()), Some(low)), en);
}

#[test]
fn choose_pass_single() {
    let a = vec![line("x", 0.0, 0.0, 10.0, 10.0)];
    assert_eq!(choose_pass(Some(a.clone()), None), a);
    assert_eq!(choose_pass(None, Some(a.clone())), a);
    assert!(choose_pass(None, None).is_empty());
}

#[test]
fn needs_translation_rules() {
    let d = Detector::new(&[SourceLang::parse("en").unwrap(), SourceLang::parse("zh").unwrap()]);
    let zh = TargetLang::parse("zh-Hans").unwrap();
    assert!(!needs_translation(&d, "12:30", zh));
    assert!(!needs_translation(&d, "—", zh));
    assert!(!needs_translation(&d, "你好，世界", zh));
    assert!(needs_translation(&d, "This is a simple English sentence about the weather today.", zh));
}
