use translator_core::engine::segments::{segment_to_markdown, to_segments};
use translator_core::engine::tokens::{detokenize, tokenize};

/// The structure sample of `segments.rs::identity_preserves_structure`.
const STRUCTURE: &str = "# Fix `parse_args()` crash\n\
              \n\
              - Fixed `parse_args()` in **cli.rs**, see [docs](https://x.y/a_b \"Docs\").\n\
              - Second item\n\
              \x20 continues here\n\
              \n\
              | Name | Value |\n\
              |------|-------|\n\
              | `a_b` | *fast* |\n\
              \n\
              > Quoted line one\n\
              > quoted line two\n\
              \n\
              1. First step\n\
              \x20  - nested item\n\
              2. Second step\n\
              \n\
              - [x] done task\n\
              - [ ] open task\n\
              \n\
              ```rust\n\
              fn main() { let my_var = 2 * 3; }\n\
              ```\n\
              \n\
              Run it: __bold__ and _em_ and ~~old~~, \\*not em\\* &amp; more  \n\
              hard break, ![logo](img.png) <kbd>Ctrl</kbd> <https://a.b/c_d> and [ref][1].\n\
              \n\
              [1]: https://example.com\n";

#[test]
fn tokenize_simple() {
    let t = tokenize(r#"修复 <span translate="no" data-k="0">x</span> <strong data-d="1">重要</strong>"#);
    assert_eq!(t.text, "修复 ⟦0⟧ ⟦1⟧重要⟦2⟧");
    assert_eq!(
        t.tags,
        vec![
            r#"<span translate="no" data-k="0">x</span>"#.to_string(),
            r#"<strong data-d="1">"#.to_string(),
            "</strong>".to_string(),
        ]
    );
}

#[test]
fn tokenize_decodes_entities_and_has_no_newlines() {
    let t = tokenize("a &amp; b &lt;c&gt;<br data-s>d");
    assert_eq!(t.text, "a & b <c>⟦0⟧d");
    assert_eq!(t.tags, vec!["<br data-s>".to_string()]);
    assert!(!tokenize("x\ny").text.contains('\n'));
}

#[test]
fn roundtrip_identity_through_tokens() {
    let segs = to_segments(STRUCTURE);
    assert!(segs.len() > 5);
    for seg in &segs {
        let t = tokenize(&seg.html);
        assert!(!t.text.contains('\n'), "newline in {:?}", t.text);
        let back = detokenize(&t.text, &t.tags);
        assert_eq!(segment_to_markdown(seg, &back), segment_to_markdown(seg, &seg.html), "html: {}", seg.html);
    }
}

#[test]
fn soft_break_survives_as_token() {
    let md = "Line one\nline two";
    let segs = to_segments(md);
    let t = tokenize(&segs[0].html);
    assert_eq!(t.text, "Line one⟦0⟧line two");
    assert_eq!(segment_to_markdown(&segs[0], &detokenize("第一行⟦0⟧第二行", &t.tags)), "第一行\n第二行");
}

#[test]
fn tokens_tolerate_spacing_and_drops() {
    let md = "Fix `a` now **bold**";
    let segs = to_segments(md);
    let seg = &segs[0];
    let t = tokenize(&seg.html);
    assert_eq!(t.text, "Fix ⟦0⟧ now ⟦1⟧bold⟦2⟧");
    let md_of = |translated: &str| segment_to_markdown(seg, &detokenize(translated, &t.tags));
    assert_eq!(md_of("修复 ⟦ 0 ⟧ 现在 【1】粗体⟦2⟧"), "修复 `a` 现在 **粗体**");
    assert_eq!(md_of("修复 ［0］ 现在 [[1]]粗体【 2 】"), "修复 `a` 现在 **粗体**");
    // The keep's token is dropped: the keep is still restored, appended at the end.
    assert_eq!(md_of("修复 现在 ⟦1⟧粗体⟦2⟧"), "修复 现在 **粗体**`a`");
    // Unknown and repeated tokens are dropped.
    assert_eq!(md_of("修复 ⟦0⟧⟦0⟧ 现在 ⟦1⟧粗体⟦2⟧⟦9⟧"), "修复 `a` 现在 **粗体**");
}

#[test]
fn text_is_reescaped() {
    assert_eq!(detokenize("A & B <x>", &[]), "A &amp; B &lt;x&gt;");
    let segs = to_segments("Hello");
    assert_eq!(segment_to_markdown(&segs[0], &detokenize("A & B <x>", &[])), "A & B <x>");
}

#[test]
fn token_like_source_text_is_protected() {
    let segs = to_segments("see [[2]] and ⟦0⟧");
    let t = tokenize(&segs[0].html);
    let back = detokenize(&t.text, &t.tags);
    assert_eq!(segment_to_markdown(&segs[0], &back), "see [[2]] and ⟦0⟧");
}

#[test]
fn formulas_are_single_tokens() {
    let md = "Let $a<b$ and \\(c & d\\) be\n\n$$\nx * y\n$$\n";
    let segs = to_segments(md);
    assert_eq!(segs.len(), 2);
    let t = tokenize(&segs[0].html);
    assert_eq!(t.text, "Let ⟦0⟧ and ⟦1⟧ be");
    let display = tokenize(&segs[1].html);
    assert_eq!(display.text, "⟦0⟧");
    assert!(!display.has_text());
    for seg in &segs {
        let t = tokenize(&seg.html);
        let back = detokenize(&t.text, &t.tags);
        assert_eq!(segment_to_markdown(seg, &back), segment_to_markdown(seg, &seg.html));
    }
    assert_eq!(segment_to_markdown(&segs[0], &detokenize("设 ⟦1⟧ 和 ⟦0⟧", &t.tags)), "设 \\(c & d\\) 和 $a<b$");
}
