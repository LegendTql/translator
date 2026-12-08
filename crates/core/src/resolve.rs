use serde::{Deserialize, Serialize};

use crate::lang::{SourceLang, TargetLang};
use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "lang", rename_all = "lowercase")]
pub enum SourceChoice {
    Auto,
    Lang(SourceLang),
}

/// Spec §5.4: `rules[source] ?? (source == base(fallback) ? alt : fallback)`; `Auto` → fallback.
pub fn resolve_target(settings: &Settings, source: SourceChoice) -> TargetLang {
    let SourceChoice::Lang(src) = source else {
        return settings.fallback_target;
    };
    settings
        .rules
        .iter()
        .find(|r| r.source == src)
        .map(|r| r.target)
        .unwrap_or(if src == settings.fallback_target.base() {
            settings.fallback_target_alt
        } else {
            settings.fallback_target
        })
}
