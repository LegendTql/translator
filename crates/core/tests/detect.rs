use translator_core::{Detector, SourceLang};

fn s(c: &str) -> SourceLang { SourceLang::parse(c).unwrap() }
fn det() -> Detector { Detector::new(&[s("en"), s("zh")]) }

#[test]
fn plain_sentences() {
    let d = det();
    assert_eq!(d.detect("This is a simple English sentence about the weather today.").top, Some(s("en")));
    assert_eq!(d.detect("你好，世界").top, Some(s("zh")));
}

#[test]
fn chinese_prose_with_english_code() {
    let r = det().detect("修复了 `parse_args()` 在 `src/main.rs` 中的错误，并运行 `cargo test`。");
    assert_eq!(r.top, Some(s("zh")));
}

#[test]
fn chinese_prose_with_bare_identifiers() {
    let r = det().detect("修复了 parse_args 函数和 HttpClient 的超时问题");
    assert_eq!(r.top, Some(s("zh")));
}

#[test]
fn english_with_few_chinese_words() {
    let r = det().detect("The button label 保存 should be translated as Save in the settings dialog.");
    assert_eq!(r.top, Some(s("en")));
}

#[test]
fn code_only_is_undetermined() {
    let r = det().detect("```rust\nfn main() {\n    println!(\"hello world\");\n}\n```\n");
    assert_eq!(r.top, None);
}

#[test]
fn digits_only_is_undetermined() {
    assert_eq!(det().detect("12:30").top, None);
}

#[test]
fn ranked_has_both() {
    let r = det().detect("Hello there, how are you doing today?");
    assert_eq!(r.ranked.len(), 2);
    assert!(r.ranked.contains(&s("en")) && r.ranked.contains(&s("zh")));
    assert_eq!(r.ranked[0], s("en"));
}

#[test]
fn chinese_prose_with_formulas() {
    let d = det();
    for text in [
        r"设$\mathbf{x}\in\mathbb{R}^n$为向量，$f(\mathbf{x}) = \sum_{i=1}^n \alpha_i x_i$。",
        r"令 $\theta = \arg\min_{\theta} \mathcal{L}(\theta)$，则",
    ] {
        assert_eq!(d.detect(text).top, Some(s("zh")), "{text}");
    }
}

#[test]
fn english_prose_full_of_formulas() {
    let text = r"Let $\mathbf{x}\in\mathbb{R}^n$ be a vector, \(f(\mathbf{x}) = \sum_{i=1}^n \alpha_i x_i\) its score, and $$\theta = \arg\min_{\theta} \mathcal{L}(\theta)$$ the best parameters.";
    assert_eq!(det().detect(text).top, Some(s("en")));
}
