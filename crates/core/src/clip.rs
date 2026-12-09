use crate::engine::MAX_INPUT_CHARS;

/// Decides whether copied text is worth translating. Returns the text with `\r\n` turned
/// into `\n`, or `None` when it is blank, has no letters (numbers, symbols, emoji) or is
/// longer than [`MAX_INPUT_CHARS`].
pub fn clip_candidate(text: &str) -> Option<String> {
    if text.trim().is_empty() || !text.chars().any(char::is_alphabetic) {
        return None;
    }
    let normalised = text.replace("\r\n", "\n");
    (normalised.chars().count() <= MAX_INPUT_CHARS).then_some(normalised)
}

#[cfg(test)]
mod tests {
    use super::clip_candidate;

    #[test]
    fn normalises_crlf() {
        assert_eq!(clip_candidate("Hello\r\nworld"), Some("Hello\nworld".to_string()));
    }

    #[test]
    fn rejects_non_translatable() {
        for s in ["   \n", "12345", "3.14", "2026-12-09", "+86 138 0000 0000", "$1,299.00", "50%", "→ ✓ 🙂"] {
            assert_eq!(clip_candidate(s), None, "{s:?}");
        }
    }

    #[test]
    fn accepts_text_with_letters() {
        for s in ["第3章", "v2"] {
            assert!(clip_candidate(s).is_some(), "{s:?}");
        }
    }

    #[test]
    fn length_limit() {
        assert!(clip_candidate(&"a".repeat(20_000)).is_some());
        assert_eq!(clip_candidate(&"a".repeat(20_001)), None);
    }
}
