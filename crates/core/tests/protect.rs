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
