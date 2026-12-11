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
fn merge_keeps_english_lines_and_adds_a_chinese_caption() {
    let en = vec![
        line("Quarterly report", 0.0, 0.0, 200.0, 20.0),
        line("Sales grew in every region", 0.0, 30.0, 300.0, 20.0),
        // The English reader's take on the Chinese caption.
        line("XX#", 0.0, 100.0, 120.0, 20.0),
    ];
    let zh = vec![
        line("Ouarterlv reoort", 0.0, 0.0, 200.0, 20.0),
        line("Sales qrew in everv reqion", 0.0, 30.0, 300.0, 20.0),
        line("销售报告", 2.0, 101.0, 110.0, 18.0),
    ];
    let mut want = en[..2].to_vec();
    want.push(zh[2].clone());
    assert_eq!(merge_passes(Some(en), Some(zh)), want);
}

#[test]
fn merge_adds_a_chinese_line_the_english_pass_missed() {
    let en = vec![line("Hello", 0.0, 0.0, 100.0, 20.0)];
    let zh = vec![line("你好", 0.0, 200.0, 50.0, 20.0)];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh.clone())), [en[0].clone(), zh[0].clone()]);
}

#[test]
fn merge_all_chinese_picture_gives_the_chinese_lines() {
    let en = vec![line("iR", 0.0, 0.0, 100.0, 20.0), line("Fh EN", 0.0, 30.0, 120.0, 20.0)];
    let zh = vec![line("设置", 0.0, 0.0, 100.0, 20.0), line("打开文件", 0.0, 30.0, 120.0, 20.0)];
    assert_eq!(merge_passes(Some(en), Some(zh.clone())), zh);
}

#[test]
fn merge_no_chinese_gives_the_english_lines() {
    let en = vec![line("Hello world", 0.0, 0.0, 100.0, 20.0)];
    let zh = vec![line("He11o wor1d", 0.0, 0.0, 100.0, 20.0)];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh)), en);
}

#[test]
fn merge_a_small_overlap_does_not_replace() {
    // The Chinese line touches the English one over less than half of the smaller box.
    let en = vec![line("Hello", 0.0, 0.0, 100.0, 20.0)];
    let zh = vec![line("你好", 0.0, 15.0, 100.0, 20.0)];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh.clone())), [en[0].clone(), zh[0].clone()]);
}

#[test]
fn merge_one_pass_only() {
    let a = vec![line("x", 0.0, 0.0, 10.0, 10.0)];
    assert_eq!(merge_passes(Some(a.clone()), None), a);
    assert_eq!(merge_passes(None, Some(a.clone())), a);
    assert!(merge_passes(None, None).is_empty());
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
