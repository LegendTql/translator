use translator_core::engine::segments::{segment_to_markdown, splice, to_segments, Segment};
use translator_core::md::code_block_ranges;

/// An engine that changes nothing: every segment's HTML comes back as it was sent.
fn identity(md: &str) -> String {
    let segs = to_segments(md);
    let back: Vec<String> = segs.iter().map(|g| segment_to_markdown(g, &g.html)).collect();
    splice(md, &segs, &back)
}

/// Translates a single-segment document with the given engine output.
fn translate_one(md: &str, translated_html: &str) -> String {
    let segs = to_segments(md);
    assert_eq!(segs.len(), 1, "segments: {:?}", htmls(&segs));
    let back = vec![segment_to_markdown(&segs[0], translated_html)];
    splice(md, &segs, &back)
}

fn htmls(segs: &[Segment]) -> Vec<&str> {
    segs.iter().map(|g| g.html.as_str()).collect()
}

#[test]
fn identity_preserves_plain_text() {
    for md in ["my_var_name is 2 * 3 in C:\\Users\\me", "Line one\nline two", "see https://example.com/a_b_c now"] {
        assert_eq!(identity(md), md);
    }
}

#[test]
fn identity_preserves_structure() {
    let md = "# Fix `parse_args()` crash\n\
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
    assert_eq!(identity(md), md);
}

#[test]
fn identity_preserves_inline_syntax() {
    for md in [
        "***both*** and *a* **b**",
        "escaped \\_x\\_ and \\\\ and 1 &lt; 2",
        "backslash hard break\\\nnext",
        "soft break with trailing space \nnext",
        "> quote with\n>  extra space",
        "[empty]() and [](https://x.y) and [a *b* c](u)",
    ] {
        assert_eq!(identity(md), md);
    }
}

#[test]
fn code_blocks_never_in_segments() {
    let md = "Intro text\n\n```rust\nlet secret_code = 1;\n```\n\n    indented_code();\n\n- item\n\n  ```\n  listed_code\n  ```\n";
    let segs = to_segments(md);
    assert_eq!(htmls(&segs), vec!["Intro text", "item"]);
    for seg in &segs {
        for code in code_block_ranges(md) {
            assert!(seg.run.range.end <= code.start || seg.run.range.start >= code.end);
        }
        assert!(seg.keeps.iter().all(|k| !k.original.contains("code")));
    }
    assert_eq!(identity(md), md);
}

#[test]
fn inline_code_is_kept() {
    let md = "Fix `a_b()` now";
    let segs = to_segments(md);
    assert!(segs[0].html.contains("translate=\"no\""), "html: {}", segs[0].html);
    assert_eq!(translate_one(md, "修复 <span translate=\"no\" data-k=\"0\">x</span> 现在"), "修复 `a_b()` 现在");
}

#[test]
fn bold_moved_mid_sentence() {
    assert_eq!(translate_one("This is **important** here", "这是<strong>重要</strong>的"), "这是**重要**的");
}

#[test]
fn link_dest_preserved() {
    assert_eq!(translate_one("[docs](https://x.y/a_b)", "<a data-k=\"0\">文档</a>"), "[文档](https://x.y/a_b)");
}

#[test]
fn multiline_quote_keeps_prefixes() {
    let md = "> line one\n> line two";
    assert_eq!(translate_one(md, "一<br data-s>二"), "> 一\n> 二");
}

#[test]
fn multiline_list_item_keeps_indent() {
    let md = "- item one\n  continued";
    assert_eq!(translate_one(md, "第一项<br data-s>继续"), "- 第一项\n  继续");
}

#[test]
fn entities_decoded() {
    assert_eq!(translate_one("A and B", "A &amp; B &lt;tag&gt;"), "A & B <tag>");
}

#[test]
fn dropped_keep_appended() {
    assert_eq!(translate_one("Run `cargo test` now", "现在运行"), "现在运行`cargo test`");
}

#[test]
fn dropped_link_keeps_destination() {
    assert_eq!(translate_one("See [docs](https://x.y) here", "参见文档"), "参见文档[](https://x.y)");
}

#[test]
fn whitespace_inside_emphasis_moves_out() {
    assert_eq!(translate_one("a **b** c", "甲<strong data-d=\"0\"> 乙 </strong>丙"), "甲 **乙** 丙");
}

#[test]
fn identity_preserves_varying_line_prefixes() {
    for md in [
        "> line one\n>  line two\n> line three",
        "- item one\n    continued deeper\n  back",
        "> quoted\nlazy line\n> back in quote",
    ] {
        assert_eq!(identity(md), md);
    }
}

#[test]
fn extra_translated_lines_keep_prefix() {
    let md = "> line one\n> line two";
    assert_eq!(translate_one(md, "一<br data-s>二<br data-s>三"), "> 一\n> 二\n> 三");
}

#[test]
fn underscore_emphasis_next_to_cjk_uses_asterisks() {
    assert_eq!(translate_one("This is _important_ here", "这是<em data-d=\"0\">重要</em>的"), "这是*重要*的");
    assert_eq!(translate_one("This is __important__ here", "这是<strong data-d=\"0\">重要</strong>的"), "这是**重要**的");
    assert_eq!(translate_one("This is _important_ here", "这是 <em data-d=\"0\">重要</em>。"), "这是 _重要_。");
}

#[test]
fn identity_keeps_underscore_emphasis() {
    for md in ["a _x_ b", "(_x_) and __y__.", "_start_ and end __z__"] {
        assert_eq!(identity(md), md);
    }
}
