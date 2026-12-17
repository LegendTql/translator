use translator_core::protect::{check_inline_code, is_only_placeholders, protect, StreamRestorer};

const MOVED: &str = "A code block was moved to the end";

fn restore_all(blocks: Vec<String>, chunks: &[&str]) -> (String, Vec<String>) {
    let mut restorer = StreamRestorer::new(blocks);
    let mut out: String = chunks.iter().map(|c| restorer.push(c)).collect();
    let (rest, notices) = restorer.finish();
    out.push_str(&rest);
    (out, notices)
}

#[test]
fn protect_roundtrip() {
    let md = "# Title\n\n\
              - step one:\n\n  ```bash\n  cargo test\n  ```\n\n\
              - step two\n\n\
              Indented:\n\n    let x = 1;\n    let y = 2;\n\n\
              ````md\n```rust\nfn main() {}\n```\n````\n\n\
              Done with `inline`.\n";
    let p = protect(md);
    assert_eq!(p.blocks.len(), 3);
    assert!(p.blocks[0].starts_with("  ```bash"), "{:?}", p.blocks[0]);
    assert!(p.blocks[1].contains("let x = 1;"));
    assert!(p.blocks[2].starts_with("````md") && p.blocks[2].ends_with("````"));
    for (i, block) in p.blocks.iter().enumerate() {
        assert!(p.text.contains(&format!("@@CODE_BLOCK_{}@@", i + 1)));
        assert!(!p.text.contains(block.as_str()));
    }

    // Whole text in one chunk.
    assert_eq!(restore_all(p.blocks.clone(), &[&p.text]), (md.to_string(), vec![]));

    // One char per chunk.
    let chars: Vec<String> = p.text.chars().map(String::from).collect();
    let chunks: Vec<&str> = chars.iter().map(String::as_str).collect();
    assert_eq!(restore_all(p.blocks, &chunks), (md.to_string(), vec![]));
}

#[test]
fn split_placeholder_across_chunks() {
    let mut r = StreamRestorer::new(vec!["```\ncode\n```".to_string()]);
    assert_eq!(r.push("A @@CODE_B"), "A ");
    assert_eq!(r.push("LOCK_1@@ B"), "```\ncode\n``` B");
    assert_eq!(r.finish(), (String::new(), vec![]));
}

#[test]
fn held_back_digits_released_when_not_a_placeholder() {
    let mut r = StreamRestorer::new(vec!["X".to_string()]);
    assert_eq!(r.push("a @"), "a ");
    assert_eq!(r.push("@CODE_BLOCK_1"), "");
    assert_eq!(r.push("@"), "");
    assert_eq!(r.push("x"), "@@CODE_BLOCK_1@x");
    assert_eq!(r.finish(), ("\n\nX".to_string(), vec![MOVED.to_string()]));
}

#[test]
fn lone_at_signs_pass_through() {
    let mut r = StreamRestorer::new(vec!["```\ncode\n```".to_string()]);
    assert_eq!(r.push("mail a@b.c @@ x"), "mail a@b.c @@ x");
    let (rest, notices) = r.finish();
    assert_eq!(rest, "\n\n```\ncode\n```");
    assert_eq!(notices, vec![MOVED.to_string()]);

    // A trailing partial placeholder is released as literal text by finish.
    let mut r = StreamRestorer::new(vec![]);
    assert_eq!(r.push("end @@CODE"), "end ");
    assert_eq!(r.finish(), ("@@CODE".to_string(), vec![]));
}

#[test]
fn repeated_and_unknown_placeholders() {
    let blocks = vec!["B1".to_string(), "B2".to_string()];
    let (out, notices) = restore_all(blocks, &["@@CODE_BLOCK_1@@ @@CODE_BLOCK_9@@ @@CODE_BLOCK_2@@ @@CODE_BLOCK_1@@"]);
    assert_eq!(out, "B1 @@CODE_BLOCK_9@@ B2 B1");
    assert!(notices.is_empty());
}

#[test]
fn dropped_placeholder_appended_with_notice() {
    let blocks = vec!["```\na\n```".to_string(), "```\nb\n```".to_string(), "    c".to_string()];
    let (out, notices) = restore_all(blocks, &["Text @@CODE_BLOCK_2@@ end."]);
    assert_eq!(out, "Text ```\nb\n``` end.\n\n```\na\n```\n\n    c");
    assert_eq!(notices, vec![MOVED.to_string()]);
}

#[test]
fn only_placeholders_detected() {
    assert!(is_only_placeholders(&protect("```rust\nfn main() {}\n```\n")));
    assert!(is_only_placeholders(&protect("  ```\na\n```\n\n    indented\n")));
    assert!(!is_only_placeholders(&protect("Run this:\n\n```\nls\n```\n")));
    assert!(!is_only_placeholders(&protect("")));
    assert!(!is_only_placeholders(&protect("   \n")));
}

#[test]
fn inline_code_check_quiet_when_same() {
    let input = "Call `foo()` then `bar` and `foo()` again.";
    let output = "先调用 `foo()`，再调用 `bar`，然后再次调用 `foo()`。";
    assert_eq!(check_inline_code(input, output), None);
}

#[test]
fn inline_code_check_names_changed_span() {
    let input = "Call `foo()` then `bar` and `foo()` again.";
    let output = "先调用 `foo()`，再调用 `酒吧`，然后再次调用 `Foo()`。";
    assert_eq!(
        check_inline_code(input, output),
        Some("Some inline code may have changed: `bar`, `foo()`".to_string())
    );
}

const MATH_MOVED: &str = "A formula was moved to the end";

fn restore_with_math(blocks: Vec<String>, math: Vec<String>, chunks: &[&str]) -> (String, Vec<String>) {
    let mut restorer = StreamRestorer::with_math(blocks, math);
    let mut out: String = chunks.iter().map(|c| restorer.push(c)).collect();
    let (rest, notices) = restorer.finish();
    out.push_str(&rest);
    (out, notices)
}

#[test]
fn protects_inline_and_display_math() {
    let md = "Let $x^2$ be \\(y\\) and\n\n$$\n\\sum_i a_i\n$$\n\nprice $5 and $10, `$z$`.\n";
    let p = protect(md);
    assert_eq!(p.text, "Let @@MATH_1@@ be @@MATH_2@@ and\n\n@@MATH_3@@\n\nprice $5 and $10, `$z$`.\n");
    assert_eq!(p.math, vec!["$x^2$", "\\(y\\)", "$$\n\\sum_i a_i\n$$"]);
    assert!(p.blocks.is_empty());
    assert_eq!(restore_with_math(p.blocks.clone(), p.math.clone(), &[&p.text]), (md.to_string(), vec![]));
    let chars: Vec<String> = p.text.chars().map(String::from).collect();
    let chunks: Vec<&str> = chars.iter().map(String::as_str).collect();
    assert_eq!(restore_with_math(p.blocks, p.math, &chunks), (md.to_string(), vec![]));
}

#[test]
fn restores_math_split_across_chunks() {
    let (out, notices) = restore_with_math(vec![], vec!["$x$".to_string()], &["a @@MA", "TH_1", "@@ b"]);
    assert_eq!(out, "a $x$ b");
    assert!(notices.is_empty());

    // Two-digit numbers split anywhere.
    let math: Vec<String> = (1..=12).map(|n| format!("$x_{{{n}}}$")).collect();
    let mut r = StreamRestorer::with_math(vec![], math);
    assert_eq!(r.push("设 @@MATH_1"), "设 ");
    assert_eq!(r.push("2@"), "");
    assert_eq!(r.push("@ 为"), "$x_{12}$ 为");
    let (rest, notices) = r.finish();
    assert!(rest.contains("$x_{1}$") && rest.contains("$x_{11}$") && !rest.contains("$x_{12}$"), "{rest:?}");
    assert_eq!(notices, vec![MATH_MOVED.to_string()]);
}

#[test]
fn missing_math_placeholder_is_appended_with_notice() {
    let (out, notices) = restore_with_math(vec![], vec!["$x$".into(), "$y$".into()], &["A @@MATH_2@@ B"]);
    assert_eq!(out, "A $y$ B\n\n$x$");
    assert_eq!(notices, vec![MATH_MOVED.to_string()]);

    let (out, notices) = restore_with_math(vec!["```\nc\n```".into()], vec!["$x$".into()], &["text"]);
    assert_eq!(out, "text\n\n```\nc\n```\n\n$x$");
    assert_eq!(notices, vec![MOVED.to_string(), MATH_MOVED.to_string()]);
}

#[test]
fn math_and_code_numbering_are_independent() {
    let md = "Use $a$:\n\n```\n$$b$$\n```\n\nthen $c$ and\n\n```\nd\n```\n";
    let p = protect(md);
    assert_eq!(p.text, "Use @@MATH_1@@:\n\n@@CODE_BLOCK_1@@\n\nthen @@MATH_2@@ and\n\n@@CODE_BLOCK_2@@\n");
    assert_eq!(p.blocks, vec!["```\n$$b$$\n```", "```\nd\n```"]);
    assert_eq!(p.math, vec!["$a$", "$c$"]);
    let (out, notices) = restore_with_math(p.blocks, p.math, &[&p.text]);
    assert_eq!(out, md);
    assert!(notices.is_empty());
}

#[test]
fn unknown_math_placeholders_pass_through() {
    let (out, _) = restore_with_math(vec![], vec!["$x$".into()], &["@@MATH_1@@ @@MATH_7@@ @@MATH_@@ @@MATHS"]);
    assert_eq!(out, "$x$ @@MATH_7@@ @@MATH_@@ @@MATHS");
}

#[test]
fn only_math_counts_as_only_placeholders() {
    assert!(is_only_placeholders(&protect("$$\nx^2\n$$\n")));
    assert!(is_only_placeholders(&protect("$x$\n\n```\ny\n```\n")));
    assert!(!is_only_placeholders(&protect("Let $x$ be")));
    assert!(!is_only_placeholders(&protect("It costs $5 and $10")));
}
