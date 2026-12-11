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

/// A line as `ocr_diagnostic` prints its words: `text[x,y,w,h] …`.
fn boxes(s: &str) -> OcrLine {
    let words = s
        .split_whitespace()
        .map(|w| {
            let (text, rest) = w.rsplit_once('[').unwrap();
            let n: Vec<f64> = rest.trim_end_matches(']').split(',').map(|v| v.parse().unwrap()).collect();
            OcrWord { text: text.into(), rect: Rect { x: n[0], y: n[1], w: n[2], h: n[3] } }
        })
        .collect();
    OcrLine { words }
}

/// What Windows' English and Chinese readers returned for a fixture on the CI runner
/// (tests/data/windows_ocr_words.txt).
fn runner_reading(name: &str) -> (Vec<OcrLine>, Vec<OcrLine>) {
    let mut found = None;
    for l in include_str!("data/windows_ocr_words.txt").lines().filter(|l| !l.starts_with('#')) {
        if let Some(n) = l.strip_prefix("=== ") {
            if found.is_some() {
                break;
            }
            if n == name {
                found = Some((Vec::new(), Vec::new()));
            }
            continue;
        }
        let Some((en, zh)) = found.as_mut() else { continue };
        match l.split_once(' ') {
            Some(("en", words)) => en.push(boxes(words)),
            Some(("zh", words)) => zh.push(boxes(words)),
            _ => panic!("{l}"),
        }
    }
    found.unwrap_or_else(|| panic!("no reading of {name}"))
}

/// The merged lines' text, top to bottom.
fn merged_lines(name: &str) -> Vec<String> {
    let (en, zh) = runner_reading(name);
    let mut lines = merge_passes(Some(en), Some(zh));
    lines.sort_by(|a, b| a.words[0].rect.y.total_cmp(&b.words[0].rect.y));
    lines.iter().map(|l| join_words(&l.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>())).collect()
}

fn merged_paragraphs(name: &str) -> Vec<String> {
    let (en, zh) = runner_reading(name);
    group_paragraphs(&merge_passes(Some(en), Some(zh))).into_iter().map(|p| p.text).collect()
}

#[test]
fn merge_keeps_english_where_the_chinese_reader_sprinkles_cjk_into_latin_text() {
    // "Rx （丌 the head", "可巧，丑", "e NIC about the updated 法", "龙 head", "PrivRmg … ："
    let names = [
        "italic_captions.png", "italic_captions@2x.png", "italic_captions_small.png", "italic_captions_small@2x.png",
        "upright_caption.png", "upright_caption@2x.png", "labels.png", "labels@2x.png",
        "label_row.png", "label_row@2x.png", "label_row_sub.png", "label_row_sub@2x.png",
    ];
    for name in names {
        let (en, zh) = runner_reading(name);
        assert_eq!(merge_passes(Some(en.clone()), Some(zh)), en, "{name}");
    }
}

#[test]
fn merge_keeps_chinese_and_english_words_of_mixed_lines() {
    let mixed = [
        "The receive ring holds the buffers the NIC fills with incoming packets.",
        "打开 README 文件查看接收环的说明。",
        "The CPU then hands fresh buffers back to the ring.",
    ];
    assert_eq!(merged_paragraphs("mixed.png"), mixed);
    assert_eq!(merged_paragraphs("mixed@2x.png"), mixed);
    // The English reader's words for Latin text ("3.12", not the Chinese reader's "3 彐 2"), the
    // Chinese reader's for Chinese ("识别", not "iR%lJ"). At 1x the English reader read "README-.md".
    // (Lines 40 px apart, so not one paragraph each.)
    assert_eq!(
        merged_lines("mixed_lines.png"),
        ["请阅读 README-.md", "安装 Python 3.12", "在 src-tauri/src/ocr.rs 中修改 merge_passes 函数", "使用 Windows OCR 识别 English text"]
    );
    assert_eq!(
        merged_lines("mixed_lines@2x.png"),
        ["请阅读 README.md", "安装 python 3.12", "在 src-tauri/src/ocr.rs 中修改 merge_passes 函数", "使用 Windows OCR 识别 English text"]
    );
    let chinese = ["网卡把收到的数据包存入接收环的头部，并相应地更新头指针和完成环。处理器随后用新的缓冲区重新填充接收环。"];
    assert_eq!(merged_paragraphs("chinese.png"), chinese);
    assert_eq!(merged_paragraphs("chinese@2x.png"), chinese);
}

#[test]
fn merge_on_short_chinese_labels() {
    // Windows reads neither 是/否 nor 图/表 on their own; the buttons' boxes come back as 国 and 口.
    assert_eq!(merged_paragraphs("short_chinese.png"), ["Delete the selected file?", "国", "口", "5+"]);
    assert_eq!(merged_paragraphs("short_chinese@2x.png"), ["Delete the selected file?", "50"]);
}

#[test]
fn merge_adds_a_line_the_english_pass_missed_when_it_has_chinese() {
    // One character is enough ("是", "图"); Latin text the English reader did not see is not added.
    let en = vec![prose("Hello world", 0.0, 0.0)];
    let zh = vec![prose("是", 0.0, 200.0), prose("5个", 100.0, 200.0), prose("0 亡", 0.0, 300.0), prose("He11o", 0.0, 400.0)];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh.clone())), [en[0].clone(), zh[0].clone(), zh[1].clone(), zh[2].clone()]);
    // With no English pass, the Chinese pass is all there is.
    assert_eq!(merge_passes(None, Some(zh.clone())), zh);
}

#[test]
fn merge_one_stray_character_over_english_loses() {
    // "龙 head": the arrow before "head" read as 龙 (labels.png).
    let en = vec![boxes("head[420,204,39,14]")];
    let zh = vec![boxes("龙[400,204,15,17] head[421,204,38,14]")];
    assert_eq!(merge_passes(Some(en.clone()), Some(zh)), en);
}

fn paragraph_texts(lines: &[OcrLine]) -> Vec<String> {
    group_paragraphs(lines).into_iter().map(|p| p.text).collect()
}

#[test]
fn a_label_row_starting_with_a_word_under_a_two_word_caption_stays_labels() {
    // label_row@2x as Windows read it, with the first label read as "bo" (the user's picture).
    let mut lines = vec![boxes("CR[41,49,49,28] accordingly.[102,47,193,38]"), boxes("bo[81,103,39,30]")];
    for (i, x) in [241, 401, 561, 721, 881, 1041].iter().enumerate() {
        lines.push(boxes(&format!("b{}[{x},103,39,30]", i + 1)));
    }
    assert_eq!(paragraph_texts(&lines), ["CR accordingly.", "bo", "b1", "b2", "b3", "b4", "b5", "b6"]);
}

#[test]
fn a_lone_short_label_under_a_two_word_caption_stays_apart() {
    // label_row.png: Windows read only one label of the row.
    for label in ["bl", "bo"] {
        let lines = [boxes("CR[21,25,24,13] accordingly.[51,24,96,18]"), boxes(&format!("{label}[121,52,17,14]"))];
        assert_eq!(paragraph_texts(&lines), ["CR accordingly.", label]);
    }
}

fn line_texts(lines: &[OcrLine]) -> Vec<String> {
    let mut lines = lines.to_vec();
    lines.sort_by(|a, b| a.words[0].rect.y.total_cmp(&b.words[0].rect.y).then(a.words[0].rect.x.total_cmp(&b.words[0].rect.x)));
    lines.iter().map(|l| join_words(&l.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>())).collect()
}

/// mixed_lines.png, line 4, as the English reader read it.
const WINDOWS_OCR_EN: &str = "Windows[64,148,85,16] OCR[155,149,39,15] iR%lJ[200,146,38,20] English[245,148,65,21] text[316,150,34,14]";

#[test]
fn a_chinese_row_read_as_two_lines_is_combined_once() {
    let en = vec![boxes(WINDOWS_OCR_EN)];
    let zh = vec![
        boxes("使[20,146,19,20] 用[41,148,17,18] Windows[64,148,85,16] OCR[155,149,39,15]"),
        boxes("识[200,147,18,19] 别[220,146,18,20] EngIish[245,148,65,21] text[316,150,34,14]"),
    ];
    assert_eq!(line_texts(&merge_passes(Some(en.clone()), Some(zh))), ["使用 Windows OCR 识别 English text"]);
    // A stray second fragment is dropped, not added beside the combined line.
    let zh = vec![
        boxes("使[20,146,19,20] 用[41,148,17,18] Windows[64,148,85,16] OCR[155,149,39,15]"),
        boxes("Eng[245,148,30,21] 巳[278,148,20,20] text[316,150,34,14]"),
    ];
    assert_eq!(line_texts(&merge_passes(Some(en), Some(zh))), ["使用 Windows OCR iR%lJ English text"]);
}

#[test]
fn two_han_under_an_english_word_count_as_chinese() {
    // "识别" under the English reader's "iR%lJ": the only Chinese of the line.
    let en = vec![boxes("iR%lJ[200,146,38,20] English[245,148,65,21] text[316,150,34,14]")];
    let zh = vec![boxes("识[200,147,18,19] 别[220,146,18,20] EngIish[245,148,65,21] text[316,150,34,14]")];
    assert_eq!(line_texts(&merge_passes(Some(en), Some(zh))), ["识别 English text"]);
}

#[test]
fn one_stray_ideograph_never_replaces_a_real_english_word() {
    let en = vec![boxes("README[66,65,76,15] tail.[150,65,30,15]")];
    let zh = vec![boxes("打[21,62,18,20] 开[41,62,18,20] README[66,65,76,15] 法[150,64,20,18]")];
    assert_eq!(line_texts(&merge_passes(Some(en), Some(zh))), ["打开 README tail."]);
    // Unless the English word is garbage itself.
    let en = vec![boxes("README[66,65,76,15] iR%lJ[150,65,30,15]")];
    let zh = vec![boxes("打[21,62,18,20] 开[41,62,18,20] README[66,65,76,15] 识[150,64,20,18]")];
    assert_eq!(line_texts(&merge_passes(Some(en), Some(zh))), ["打开 README 识"]);
    // Words with punctuation inside are not garbage.
    for word in ["3.12", "C++", "R&D", "50%", "README-.md", "a/b.rs", "x_y"] {
        let en = vec![boxes(&format!("README[66,65,76,15] {word}[150,65,30,15]"))];
        let zh = vec![boxes("打[21,62,18,20] 开[41,62,18,20] README[66,65,76,15] 识[150,64,20,18]")];
        assert_eq!(line_texts(&merge_passes(Some(en), Some(zh))), [format!("打开 README {word}")], "{word}");
    }
}

#[test]
fn a_tilted_picture_reads_like_a_straight_one() {
    // Windows turns the picture straight (TextAngle -2.9 to -8) before it gives the boxes.
    let mixed = [
        "The receive ring holds the buffers the NIC fills with incoming packets.",
        "打开 README 文件查看接收环的说明。",
        "The CPU then hands fresh buffers back to the ring.",
    ];
    for name in ["mixed_tilt3.png", "mixed_tilt3@2x.png", "mixed_tilt8.png", "mixed_tilt8@2x.png"] {
        assert_eq!(merged_lines(name), mixed, "{name}");
    }
}

/// Words on a line that is still tilted by `degrees` after Windows turned the picture (text at
/// another angle than the rest, such as a turned label): axis-aligned boxes stepping down.
fn tilted(degrees: f64, y0: f64, h: f64, words: &[(&str, f64, f64)]) -> OcrLine {
    let slope = degrees.to_radians().tan();
    OcrLine { words: words.iter().map(|&(t, x, w)| OcrWord { text: t.into(), rect: Rect { x, y: y0 + slope * x, w, h } }).collect() }
}

fn chinese_row(y0: f64) -> OcrLine {
    let mut words = vec![("打", 20.0, 20.0), ("开", 42.0, 18.0), ("README", 66.0, 76.0)];
    for (i, c) in ["文", "件", "查", "看", "接", "收", "环", "的", "说", "明"].iter().enumerate() {
        words.push((c, 150.0 + 20.0 * i as f64, 18.0));
    }
    tilted(8.0, y0, 20.0, &words)
}

fn english_row(y0: f64) -> OcrLine {
    let words = [("The", 20.0, 31.0), ("CPU", 56.0, 39.0), ("then", 100.0, 34.0), ("hands", 139.0, 47.0), ("fresh", 191.0, 40.0),
        ("buffers", 236.0, 57.0), ("back", 298.0, 38.0), ("to", 341.0, 16.0), ("the", 362.0, 24.0), ("ring.", 391.0, 36.0)];
    tilted(8.0, y0, 16.0, &words)
}

#[test]
fn a_tilted_chinese_line_does_not_take_in_the_row_below() {
    // 8 degrees, lines 30 px apart: the line boxes share over half, the words nothing.
    let en = vec![tilted(8.0, 10.0, 16.0, &[("README", 66.0, 76.0)]), english_row(38.0)];
    let zh = vec![chinese_row(8.0)];
    assert_eq!(
        line_texts(&merge_passes(Some(en), Some(zh))),
        ["打开 README 文件查看接收环的说明", "The CPU then hands fresh buffers back to the ring."]
    );
}

#[test]
fn english_words_off_the_chinese_line_are_put_back() {
    // The English reader ran "README" on into the tilted row below ("then hands").
    let mut en = tilted(8.0, 10.0, 16.0, &[("README", 66.0, 76.0)]);
    en.words.extend(english_row(38.0).words.into_iter().filter(|w| w.text == "then" || w.text == "hands"));
    let zh = vec![chinese_row(8.0)];
    assert_eq!(line_texts(&merge_passes(Some(vec![en]), Some(zh))), ["打开 README 文件查看接收环的说明", "then hands"]);
}
