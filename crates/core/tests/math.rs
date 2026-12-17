use translator_core::math::{math_spans, MathSpan};

/// Each span as `(source slice, display)`.
fn found(md: &str) -> Vec<(&str, bool)> {
    math_spans(md).into_iter().map(|MathSpan { range, display }| (&md[range], display)).collect()
}

#[test]
fn finds_the_four_delimiters() {
    let md = "a $x^2$ b \\(y\\) c $$z$$ d \\[w\\]";
    assert_eq!(found(md), vec![("$x^2$", false), ("\\(y\\)", false), ("$$z$$", true), ("\\[w\\]", true)]);
}

#[test]
fn prices_are_not_math() {
    for md in ["It costs $5 and $10", "$ 5$", "5$ and $6", "echo $HOME and $PATH", "a $x $ b", "$x$5"] {
        assert_eq!(found(md), vec![], "{md:?}");
    }
}

#[test]
fn escaped_dollar_is_text() {
    assert_eq!(found("\\$5 and $x$"), vec![("$x$", false)]);
    assert_eq!(found("$a\\$b$ c"), vec![("$a\\$b$", false)]);
    assert_eq!(found("\\\\$x$"), vec![("$x$", false)]);
}

#[test]
fn code_is_never_math() {
    assert_eq!(found("`$x$` and\n```\n$$a$$\n```"), vec![]);
    assert_eq!(found("    $$a$$\n"), vec![]);
    assert_eq!(found("$a `b` c$"), vec![]);
    assert_eq!(found("`$x` and $y$"), vec![("$y$", false)]);
}

#[test]
fn display_math_spans_lines() {
    let md = "$$\na+b\n$$";
    assert_eq!(math_spans(md), vec![MathSpan { range: 0..md.len(), display: true }]);
    assert_eq!(found("\\[\na\n\\]"), vec![("\\[\na\n\\]", true)]);
}

#[test]
fn inline_math_stops_at_blank_line() {
    assert_eq!(found("$a\n\nb$"), vec![]);
    assert_eq!(found("$a\n  \nb$"), vec![]);
    assert_eq!(found("$a\nb$"), vec![("$a\nb$", false)]);
}

#[test]
fn math_in_table_cell_and_list() {
    let md = "| a | b |\n|---|---|\n| $x_1$ | \\(y\\) |\n\n- item $z^2$\n\n> quote $$w$$\n";
    assert_eq!(found(md), vec![("$x_1$", false), ("\\(y\\)", false), ("$z^2$", false), ("$$w$$", true)]);
}

#[test]
fn spans_are_ordered_and_disjoint() {
    let md = "$a$$b$ and $$c$$ $d$ \\(e\\) \\[f\\]";
    let spans = math_spans(md);
    assert!(!spans.is_empty());
    for pair in spans.windows(2) {
        assert!(pair[0].range.end <= pair[1].range.start, "{spans:?}");
    }
}

#[test]
fn unclosed_delimiters_are_text() {
    for md in ["$$a", "\\(a", "\\[a", "$a", "$$", "$$$$", "a \\) b \\]"] {
        assert_eq!(found(md), vec![], "{md:?}");
    }
}

#[test]
fn non_ascii_formula() {
    assert_eq!(found("设 $α+β$ 为"), vec![("$α+β$", false)]);
}

#[test]
fn escaped_citation_brackets_are_not_math() {
    for md in ["Refs:\n\\[1\\] Smith 2020", "see \\[1, 2\\] and \\[3–5\\]", "\\[1-3, 7\\]", "\\[ 12 \\]"] {
        assert_eq!(found(md), vec![], "{md:?}");
    }
    assert_eq!(found("\\[1+2\\] and \\[x\\]"), vec![("\\[1+2\\]", true), ("\\[x\\]", true)]);
    // Only \[…\]: the other delimiters keep numbers.
    assert_eq!(found("\\(1, 2\\) and $$3$$"), vec![("\\(1, 2\\)", false), ("$$3$$", true)]);
}
