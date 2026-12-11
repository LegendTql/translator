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
        prose("left one", 10.0, 10.0), prose("right one", 510.0, 10.0),
        prose("left two", 10.0, 32.0), prose("right two", 510.0, 32.0),
    ]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["left one left two", "right one right two"]);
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
    assert!(!needs_translation(&d, "12:30", false, zh));
    assert!(!needs_translation(&d, "—", false, zh));
    assert!(!needs_translation(&d, "你好，世界", false, zh));
    assert!(needs_translation(&d, "This is a simple English sentence about the weather today.", false, zh));
}

/// One word per space-separated token, `char_w` per character and a gap of `gap` between words.
fn spaced(text: &str, x: f64, y: f64, h: f64, char_w: f64, gap: f64) -> OcrLine {
    let mut words = Vec::new();
    let mut x = x;
    for t in text.split(' ') {
        let w = char_w * t.chars().count() as f64;
        words.push(OcrWord { text: t.into(), rect: Rect { x, y, w, h } });
        x += w + gap;
    }
    OcrLine { words }
}

/// Prose: words 0.3 line heights apart.
fn prose(text: &str, x: f64, y: f64) -> OcrLine {
    spaced(text, x, y, 20.0, 9.0, 6.0)
}

#[test]
fn merge_keeps_english_where_the_chinese_reader_sprinkles_cjk_into_latin_text() {
    // What Windows' Chinese reader made of italic serif captions (src-tauri/tests/fixtures/ocr).
    let en = vec![
        prose("a. Rx populated with empty buffers. Three packets arrive.", 0.0, 0.0),
        prose("b. NIC stores the incoming packets in Rx at the head, updating the head and the", 0.0, 30.0),
        prose("c. CPU re-arms the Rx ring with fresh buffers and processes the packets, notifying", 0.0, 60.0),
        prose("the NIC about the updated Rx tail.", 0.0, 90.0),
        prose("Figure 1: PrivRing packet reception using a single private receive ring and", 0.0, 120.0),
        prose("head", 0.0, 150.0),
    ];
    let zh = vec![
        prose("Rx populated with empty b 可巧，丑 e packets a 了 v 巳", 0.0, 0.0),
        prose("b NIC stores the incoming packets Rx （丌 the head ， updatmg the head and the", 0.0, 30.0),
        prose("匚 CPU 一 arn 巧 the Rx 四 with fresh bumers and processes the pac 处 0 notifying", 0.0, 60.0),
        prose("e NIC about the updated 法", 0.0, 90.0),
        prose("Figure 1 ： PrivRmg packet recepüon usmg a single private recewe ring and", 0.0, 120.0),
        prose("龙 head", 0.0, 150.0),
    ];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh)), en);
}

#[test]
fn merge_a_mixed_chinese_line_still_replaces() {
    let en = vec![prose("The receive ring holds the buffers.", 0.0, 0.0), prose("README", 0.0, 30.0)];
    let zh = vec![prose("打开 README 文件查看接收环的说明。", 0.0, 30.0)];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh.clone())), [en[0].clone(), zh[0].clone()]);
}

#[test]
fn merge_drops_stray_cjk_lines_that_overlap_nothing() {
    let en = vec![prose("Hello world", 0.0, 0.0)];
    let zh = vec![prose("0 亡", 0.0, 200.0), prose("门", 0.0, 300.0), prose("Rxpopulated withemptybumers. 楠 e packets arrive.", 0.0, 400.0)];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh.clone())), en);
    // With no English pass, the Chinese pass is all there is.
    assert_eq!(merge_passes(None, Some(zh.clone())), zh);
}

#[test]
fn a_spaced_label_row_is_split_into_labels() {
    // "b0 … b7" 75 px apart under a caption line, words 20 px wide and 20 px high.
    let caption = prose("b. NIC stores the incoming packets in Rx at the head,", 20.0, 10.0);
    let row = spaced("bo bl b2 b3 b4 b5 b6 b7", 60.0, 36.0, 20.0, 10.0, 55.0);
    let ps = group_paragraphs(&[caption, row]);
    let texts: Vec<&str> = ps.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["b. NIC stores the incoming packets in Rx at the head,", "bo", "bl", "b2", "b3", "b4", "b5", "b6", "b7"]);
    assert_eq!(ps[1].rect, Rect { x: 60.0, y: 36.0, w: 20.0, h: 20.0 });
}

#[test]
fn prose_word_gaps_do_not_split() {
    // Gaps of 0.3 and 0.6 line heights, and a wide 1.2 one after a full stop.
    let mut l = prose("one two three", 0.0, 0.0);
    l.words[2].rect.x += 18.0;
    let l2 = spaced("four five six", 0.0, 24.0, 20.0, 9.0, 12.0);
    let ps = group_paragraphs(&[l, l2]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["one two three four five six"]);
}

#[test]
fn labels_are_left_alone() {
    let d = Detector::new(&[SourceLang::parse("en").unwrap(), SourceLang::parse("zh").unwrap()]);
    let zh = TargetLang::parse("zh-Hans").unwrap();
    // Labels wherever they are; HTTP has no vowels, so it is one too.
    for label in ["b0", "bl", "b10", "W1", "NIC", "CR", "Rx", "CPU", "IPv6", "x86_64", "Tx/Rx", "pkts", "b0 b1 b2", "HTTP"] {
        assert!(!needs_translation(&d, label, false, zh), "{label}");
        assert!(!needs_translation(&d, label, true, zh), "{label}");
    }
    // A short lowercase word is a label only in a paragraph the layout marked as one.
    for short in ["bo", "ab"] {
        assert!(!needs_translation(&d, short, true, zh), "{short}");
        assert!(needs_translation(&d, short, false, zh), "{short}");
    }
    let words = [
        "SIGN IN", "ADD TO CART", "LEARN MORE", "I AM HERE", "HOME", "MENU", "LOGIN", "DONE", "STOP", "Add", "New", "Yes", "No",
        "Hi", "Up", "Mon", "Jan", "Gym", "Fly", "Why", "core", "head", "tail", "Figure", "Three packets arrive.", "I am here",
        "receive",
    ];
    for word in words {
        assert!(needs_translation(&d, word, false, zh), "{word}");
        assert!(needs_translation(&d, word, true, zh), "{word}");
    }
    let en = TargetLang::parse("en-US").unwrap();
    assert!(needs_translation(&d, "设置", false, en));
    assert!(needs_translation(&d, "图", true, en));
}

#[test]
fn paragraphs_say_whether_the_layout_made_them_labels() {
    let caption = prose("b. NIC stores the incoming packets in Rx at the head,", 20.0, 10.0);
    let row = spaced("bo bl b2", 60.0, 36.0, 20.0, 10.0, 55.0);
    let ps = group_paragraphs(&[caption, row]);
    assert_eq!(ps.iter().map(|p| p.label).collect::<Vec<_>>(), [false, true, true, true]);
}

#[test]
fn one_word_last_lines_of_two_columns_stay_with_their_paragraphs() {
    let ps = group_paragraphs(&[
        prose("the text in this column", 10.0, 10.0), prose("and the other column", 400.0, 10.0),
        prose("wraps.", 10.0, 34.0), prose("ends.", 400.0, 34.0),
        prose("left column text goes", 10.0, 100.0), prose("right column text goes", 400.0, 100.0),
        prose("here", 10.0, 124.0), prose("there", 400.0, 124.0),
    ]);
    let texts: Vec<&str> = ps.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["the text in this column wraps.", "and the other column ends.", "left column text goes here", "right column text goes there"]);
    assert!(ps.iter().all(|p| !p.label));
}

#[test]
fn a_label_row_read_as_one_line_per_label_is_not_merged_into_the_caption() {
    // Windows read "b0 … b6" under a caption line as one line per label (label_row@2x).
    let mut lines = vec![line("CR accordingly.", 41.0, 49.0, 254.0, 38.0)];
    for i in 0..7 {
        lines.push(line(&format!("b{i}"), 81.0 + 160.0 * i as f64, 103.0, 39.0, 30.0));
    }
    let ps = group_paragraphs(&lines);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["CR accordingly.", "b0", "b1", "b2", "b3", "b4", "b5", "b6"]);
}

#[test]
fn a_lone_label_under_a_caption_is_not_merged_into_it() {
    // Windows read only "bl" of the row (label_row.png).
    let ps = group_paragraphs(&[line("CR accordingly.", 21.0, 25.0, 126.0, 18.0), line("bl", 121.0, 52.0, 17.0, 14.0)]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["CR accordingly.", "bl"]);
}

#[test]
fn a_short_last_word_still_ends_its_paragraph() {
    let ps = group_paragraphs(&[prose("the cat jumped over the", 10.0, 10.0), prose("box.", 10.0, 34.0)]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["the cat jumped over the box."]);
}

#[test]
fn a_tightly_spaced_label_row_is_split() {
    // label_row_sub.png: "bo bl b2" as one line, 1.56 line heights between words.
    let row = spaced("bo bl b2", 40.0, 52.0, 18.0, 8.5, 28.0);
    let ps = group_paragraphs(&[line("CR accordingly.", 21.0, 25.0, 126.0, 18.0), row]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["CR accordingly.", "bo", "bl", "b2"]);
}

#[test]
fn chinese_columns_side_by_side_keep_their_lines() {
    // The Chinese reader gives one word per character.
    let zh = |text: &str, x: f64, y: f64| spaced(&text.chars().map(String::from).collect::<Vec<_>>().join(" "), x, y, 20.0, 20.0, 1.0);
    let ps = group_paragraphs(&[zh("左栏第一行", 10.0, 10.0), zh("右栏第一行", 400.0, 10.0), zh("左栏第二行", 10.0, 34.0), zh("右栏第二行", 400.0, 34.0)]);
    assert_eq!(ps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["左栏第一行左栏第二行", "右栏第一行右栏第二行"]);
}
