use translator_core::md::{bare_urls, code_block_ranges, inline_code_spans, inline_runs, options, prose_text};
use pulldown_cmark::Options;

fn run_slices(md: &str) -> Vec<&str> {
    inline_runs(md).into_iter().map(|r| &md[r.range]).collect()
}

#[test]
fn options_enable_gfm_extensions() {
    assert_eq!(options(), Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS);
}

#[test]
fn paragraph_and_heading_runs() {
    let md = "## Summary\n\nFixed **the** bug.";
    assert_eq!(run_slices(md), vec!["Summary", "Fixed **the** bug."]);
    assert!(inline_runs(md).iter().all(|r| r.cont_prefix.is_empty()));
}

#[test]
fn tight_list_items() {
    let md = "- one\n- [x] two\n  - nested";
    assert_eq!(run_slices(md), vec!["one", "two", "nested"]);
}

#[test]
fn table_cells() {
    let md = "| a | b |\n|---|---|\n| 1 | 2 |";
    assert_eq!(run_slices(md), vec!["a", "b", "1", "2"]);
}

#[test]
fn code_excluded() {
    let md = "```rust\nlet a = 1;\n```\n\n    indented code\n\n- ```\n  in list\n  ```\n";
    assert!(inline_runs(md).is_empty(), "runs: {:?}", run_slices(md));
    let ranges = code_block_ranges(md);
    assert_eq!(ranges.len(), 3);
    assert!(md[ranges[0].clone()].starts_with("```rust\nlet a = 1;\n```"));
    assert_eq!(&md[ranges[1].clone()], "    indented code\n");
    assert_eq!(&md[ranges[2].clone()], "```\n  in list\n  ```");
}

#[test]
fn code_block_ranges_include_first_line_indent() {
    let md = "   ```\n   x\n   ```\n\n- a\n\n      code in list\n";
    let blocks: Vec<&str> = code_block_ranges(md).into_iter().map(|r| &md[r]).collect();
    assert_eq!(blocks, vec!["   ```\n   x\n   ```", "      code in list\n"]);
}

#[test]
fn quote_cont_prefix() {
    let md = "> line one\n> line two";
    let runs = inline_runs(md);
    assert_eq!(runs.len(), 1);
    assert_eq!(&md[runs[0].range.clone()], "line one\n> line two");
    assert_eq!(runs[0].cont_prefix, "> ");
}

#[test]
fn list_item_cont_prefix() {
    let md = "- first line\n  second line";
    let runs = inline_runs(md);
    assert_eq!(runs.len(), 1);
    assert_eq!(&md[runs[0].range.clone()], "first line\n  second line");
    assert_eq!(runs[0].cont_prefix, "  ");
}

#[test]
fn cjk_runs_on_char_boundaries() {
    let md = "# 标题\n\n- 第一项\n- 第二项 `代码`";
    assert_eq!(run_slices(md), vec!["标题", "第一项", "第二项 `代码`"]);
}

#[test]
fn prose_strips_code_and_urls() {
    let prose = prose_text("修复了 `parse_args()` 的错误 https://x.y/a_b");
    assert!(prose.contains("修复了"), "{prose:?}");
    assert!(!prose.contains("parse_args"), "{prose:?}");
    assert!(!prose.contains("https://x.y/a_b"), "{prose:?}");
}

#[test]
fn prose_skips_code_blocks() {
    let prose = prose_text("Intro\n\n```\nfn secret() {}\n```\n\n    indented_secret\n");
    assert!(prose.contains("Intro"), "{prose:?}");
    assert!(!prose.contains("secret"), "{prose:?}");
}

#[test]
fn inline_code_spans_in_order() {
    let md = "Use `a` then `b c` and ``d`e``.\n\n```\nnot_inline\n```\n\n- `f`";
    assert_eq!(inline_code_spans(md), vec!["a", "b c", "d`e", "f"]);
}

#[test]
fn bare_urls_trailing_punct() {
    let text = "see https://example.com/a_b.";
    let urls = bare_urls(text);
    assert_eq!(urls.len(), 1);
    assert_eq!(&text[urls[0].clone()], "https://example.com/a_b");
}

#[test]
fn bare_urls_stop_at_brackets_and_space() {
    let text = "(http://a.b/c) and <https://d.e/f>, https://g.h/i?!";
    let found: Vec<&str> = bare_urls(text).into_iter().map(|r| &text[r]).collect();
    assert_eq!(found, vec!["http://a.b/c", "https://d.e/f", "https://g.h/i"]);
}

#[test]
fn bare_url_stops_at_cjk() {
    let text = "见 https://a.b/c，然后运行";
    let found: Vec<&str> = bare_urls(text).into_iter().map(|r| &text[r]).collect();
    assert_eq!(found, vec!["https://a.b/c"]);

    let text = "https://a.b/c。";
    let found: Vec<&str> = bare_urls(text).into_iter().map(|r| &text[r]).collect();
    assert_eq!(found, vec!["https://a.b/c"]);
}

#[test]
fn bare_urls_stop_at_quotes_and_backtick() {
    let text = "\"https://a.b/c\" 'https://d.e/f' x`https://g.h/i`";
    let found: Vec<&str> = bare_urls(text).into_iter().map(|r| &text[r]).collect();
    assert_eq!(found, vec!["https://a.b/c", "https://d.e/f", "https://g.h/i"]);
}

#[test]
fn prose_keeps_cjk_after_url() {
    let prose = prose_text("打开 https://a.b/c_d，然后运行测试");
    assert!(prose.contains("然后运行测试"), "{prose:?}");
    assert!(!prose.contains("https://a.b/c_d"), "{prose:?}");
}

#[test]
fn prose_text_drops_formulas() {
    let prose = prose_text(r"设$\mathbf{x}$为 \(y_i\) 和 $$\sum_i a_i$$ 与 \[z\]，价格 $5 和 $10");
    for gone in ["mathbf", "y_i", "sum", "z"] {
        assert!(!prose.contains(gone), "{gone} in {prose:?}");
    }
    assert!(prose.contains("设") && prose.contains("为") && prose.contains("$5 和 $10"), "{prose:?}");
}
