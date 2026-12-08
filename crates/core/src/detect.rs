use lingua::{Language, LanguageDetector, LanguageDetectorBuilder};
use serde::Serialize;

use crate::lang::SourceLang;
use crate::md::prose_text;

/// Language detector over the user's recognized source languages.
pub struct Detector {
    inner: LanguageDetector,
    langs: Vec<SourceLang>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Detection {
    pub top: Option<SourceLang>,
    pub ranked: Vec<SourceLang>,
}

impl Detector {
    pub fn new(langs: &[SourceLang]) -> Self {
        let l: Vec<Language> = langs.iter().map(|s| s.to_lingua()).collect();
        let inner = LanguageDetectorBuilder::from_languages(&l).build();
        Self { inner, langs: langs.to_vec() }
    }

    /// Detects the language of the prose in `markdown` (code and URLs excluded).
    pub fn detect(&self, markdown: &str) -> Detection {
        let prose = prose_text(markdown);
        if prose.trim().is_empty() {
            return Detection { top: None, ranked: self.langs.clone() };
        }
        let values = self.inner.compute_language_confidence_values(prose.as_str());
        let mut scored: Vec<(SourceLang, f64)> = self
            .langs
            .iter()
            .map(|s| {
                let c = values.iter().find(|(l, _)| *l == s.to_lingua()).map_or(0.0, |(_, c)| *c);
                (*s, c)
            })
            .collect();
        // Stable sort keeps recognized order on ties.
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top = scored.first().filter(|(_, c)| *c > 0.0).map(|(s, _)| *s);
        Detection { top, ranked: scored.into_iter().map(|(s, _)| s).collect() }
    }
}
