use std::path::Path;

use serde::{Deserialize, Serialize};
use crate::engine::redact_proxy;
use crate::i18n::{Msg, UI_LANGUAGE_SETTINGS};
use crate::lang::{SourceLang, TargetLang};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub source: SourceLang,
    pub target: TargetLang,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenAiProfile {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
}

/// `Debug` is written by hand so the proxy password never reaches a log.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub rules: Vec<Rule>,
    pub fallback_target: TargetLang,
    pub fallback_target_alt: TargetLang,
    pub default_engine: String,
    pub last_engine: Option<String>,
    pub debounce_ms: u32,
    pub claude_model: String,
    #[serde(default = "default_deepseek_model")]
    pub deepseek_model: String,
    pub openai_profiles: Vec<OpenAiProfile>,
    /// Manual proxy for every engine (`http://`, `https://` or `socks5://`); overrides the
    /// system proxy. `None` or blank uses the system proxy.
    #[serde(default)]
    pub proxy_url: Option<String>,
    /// Copy the Markdown result to the clipboard when a translation finishes.
    #[serde(default = "default_auto_copy")]
    pub auto_copy: bool,
    /// `"system"`, `"light"` or `"dark"`.
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// `#RRGGBB`; the UI derives button, hover, link and badge colours from it.
    #[serde(default = "default_accent")]
    pub accent: String,
    /// Interface font family; empty means the bundled Inter.
    #[serde(default)]
    pub ui_font: String,
    /// Font family for the input and code; empty means the bundled JetBrains Mono.
    #[serde(default)]
    pub code_font: String,
    /// Input and output text size in px, 12–20; the rest of the UI scales with it.
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    /// `"stacked"` (input over output) or `"side"` (input left, output right).
    #[serde(default = "default_layout")]
    pub layout: String,
    /// Translate text as it is copied.
    #[serde(default)]
    pub clipboard_watch: bool,
    /// Global shortcut that toggles clipboard translation (default Ctrl+Alt+T); empty means none.
    #[serde(default = "default_clipboard_shortcut")]
    pub clipboard_shortcut: String,
    /// Also translate text that Remote Desktop brings over from another computer. Remote Desktop
    /// marks it "not for clipboard history", which otherwise counts as private.
    #[serde(default)]
    pub clipboard_remote: bool,
    /// How a picture's text is read: `"windows"` (built-in OCR) or `"ai"`.
    #[serde(default = "default_picture_reader")]
    pub picture_reader: String,
    /// Engine that reads pictures when `picture_reader` is `"ai"`: `claude` or `openai:<profile id>`.
    #[serde(default)]
    pub picture_ai_engine: Option<String>,
    /// Interface language: `"system"` (follow Windows), `"en"` or `"zh-Hans"`.
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Destructured without `..`: a new field fails to compile until it is listed here.
        let Settings {
            version,
            rules,
            fallback_target,
            fallback_target_alt,
            default_engine,
            last_engine,
            debounce_ms,
            claude_model,
            deepseek_model,
            openai_profiles,
            proxy_url,
            auto_copy,
            theme_mode,
            accent,
            ui_font,
            code_font,
            font_size,
            layout,
            clipboard_watch,
            clipboard_shortcut,
            clipboard_remote,
            picture_reader,
            picture_ai_engine,
            ui_language,
        } = self;
        f.debug_struct("Settings")
            .field("version", version)
            .field("rules", rules)
            .field("fallback_target", fallback_target)
            .field("fallback_target_alt", fallback_target_alt)
            .field("default_engine", default_engine)
            .field("last_engine", last_engine)
            .field("debounce_ms", debounce_ms)
            .field("claude_model", claude_model)
            .field("deepseek_model", deepseek_model)
            .field("openai_profiles", openai_profiles)
            .field("proxy_url", &proxy_url.as_deref().map(redact_proxy))
            .field("auto_copy", auto_copy)
            .field("theme_mode", theme_mode)
            .field("accent", accent)
            .field("ui_font", ui_font)
            .field("code_font", code_font)
            .field("font_size", font_size)
            .field("layout", layout)
            .field("clipboard_watch", clipboard_watch)
            .field("clipboard_shortcut", clipboard_shortcut)
            .field("clipboard_remote", clipboard_remote)
            .field("picture_reader", picture_reader)
            .field("picture_ai_engine", picture_ai_engine)
            .field("ui_language", ui_language)
            .finish()
    }
}

/// Messages are in the interface language (see [`crate::i18n`]).
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsError {
    DuplicateSource(String),
    SelfRule(String, String),
    FallbacksSameLanguage,
    DebounceOutOfRange,
    IncompleteProfile(String),
    EmptyDeepSeekModel,
    InvalidProxy,
    InvalidThemeMode,
    InvalidAccent,
    FontSizeOutOfRange,
    InvalidLayout,
    InvalidFontName,
    InvalidShortcut,
    InvalidPictureReader,
    InvalidPictureEngine,
    InvalidUiLanguage,
    Io(String),
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            SettingsError::DuplicateSource(s) => Msg::DuplicateRule.fill(&[("source", s)]),
            SettingsError::SelfRule(s, t) => Msg::SelfRule.fill(&[("source", s), ("target", t)]),
            SettingsError::FallbacksSameLanguage => Msg::FallbacksSameLanguage.text().into(),
            SettingsError::DebounceOutOfRange => Msg::DebounceOutOfRange.text().into(),
            SettingsError::IncompleteProfile(name) => Msg::IncompleteProfile.fill(&[("name", name)]),
            SettingsError::EmptyDeepSeekModel => Msg::EmptyDeepSeekModel.text().into(),
            SettingsError::InvalidProxy => Msg::InvalidProxy.text().into(),
            SettingsError::InvalidThemeMode => Msg::InvalidThemeMode.text().into(),
            SettingsError::InvalidAccent => Msg::InvalidAccent.text().into(),
            SettingsError::FontSizeOutOfRange => Msg::FontSizeOutOfRange.text().into(),
            SettingsError::InvalidLayout => Msg::InvalidLayout.text().into(),
            SettingsError::InvalidFontName => Msg::InvalidFontName.text().into(),
            SettingsError::InvalidShortcut => Msg::InvalidShortcut.text().into(),
            SettingsError::InvalidPictureReader => Msg::InvalidPictureReader.text().into(),
            SettingsError::InvalidPictureEngine => Msg::InvalidPictureEngine.text().into(),
            SettingsError::InvalidUiLanguage => Msg::InvalidUiLanguage.text().into(),
            SettingsError::Io(e) => Msg::SettingsWriteFailed.fill(&[("error", e)]),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for SettingsError {}

const CURRENT_VERSION: u32 = 1;

fn default_auto_copy() -> bool {
    true
}

fn default_deepseek_model() -> String {
    "deepseek-chat".into()
}

fn default_theme_mode() -> String {
    "system".into()
}

fn default_accent() -> String {
    "#0A64D6".into()
}

fn default_layout() -> String {
    "stacked".into()
}

fn default_clipboard_shortcut() -> String {
    "Ctrl+Alt+T".into()
}

fn default_picture_reader() -> String {
    "windows".into()
}

fn default_ui_language() -> String {
    "system".into()
}

fn default_font_size() -> u32 {
    15
}

/// Longest font family name accepted, in characters.
pub const FONT_NAME_MAX: usize = 100;

/// Longest clipboard shortcut accepted, in characters.
pub const SHORTCUT_MAX: usize = 50;

/// A font family name the UI can safely put in a CSS value: at most [`FONT_NAME_MAX`]
/// characters, no control characters and none of `; { } <`. Empty means the bundled default.
pub fn is_valid_font_name(name: &str) -> bool {
    name.chars().count() <= FONT_NAME_MAX
        && !name.chars().any(|c| c.is_control() || matches!(c, ';' | '{' | '}' | '<'))
}

fn is_hex_colour(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Default for Settings {
    fn default() -> Self {
        let en = SourceLang::parse("en").expect("en");
        let zh = SourceLang::parse("zh").expect("zh");
        let zh_hans = TargetLang::parse("zh-Hans").expect("zh-Hans");
        let en_us = TargetLang::parse("en-US").expect("en-US");
        Settings {
            version: CURRENT_VERSION,
            rules: vec![
                Rule { source: en, target: zh_hans },
                Rule { source: zh, target: en_us },
            ],
            fallback_target: en_us,
            fallback_target_alt: zh_hans,
            default_engine: "google-free".into(),
            last_engine: None,
            debounce_ms: 700,
            claude_model: "claude-haiku-5-5".into(),
            deepseek_model: default_deepseek_model(),
            openai_profiles: Vec::new(),
            proxy_url: None,
            auto_copy: default_auto_copy(),
            theme_mode: default_theme_mode(),
            accent: default_accent(),
            ui_font: String::new(),
            code_font: String::new(),
            font_size: default_font_size(),
            layout: default_layout(),
            clipboard_watch: false,
            clipboard_shortcut: default_clipboard_shortcut(),
            clipboard_remote: false,
            picture_reader: default_picture_reader(),
            picture_ai_engine: None,
            ui_language: default_ui_language(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), SettingsError> {
        for (i, r) in self.rules.iter().enumerate() {
            if self.rules[..i].iter().any(|o| o.source == r.source) {
                return Err(SettingsError::DuplicateSource(r.source.code().into()));
            }
            if r.target.base() == r.source {
                return Err(SettingsError::SelfRule(r.source.code().into(), r.target.tag().into()));
            }
        }
        if self.fallback_target.base() == self.fallback_target_alt.base() {
            return Err(SettingsError::FallbacksSameLanguage);
        }
        if !(200..=5000).contains(&self.debounce_ms) {
            return Err(SettingsError::DebounceOutOfRange);
        }
        if self.deepseek_model.trim().is_empty() {
            return Err(SettingsError::EmptyDeepSeekModel);
        }
        if let Some(p) = self.proxy() {
            let lower = p.to_ascii_lowercase();
            if !["http://", "https://", "socks5://"].iter().any(|s| lower.starts_with(s)) {
                return Err(SettingsError::InvalidProxy);
            }
        }
        if !["system", "light", "dark"].contains(&self.theme_mode.as_str()) {
            return Err(SettingsError::InvalidThemeMode);
        }
        if !is_hex_colour(&self.accent) {
            return Err(SettingsError::InvalidAccent);
        }
        if !(12..=20).contains(&self.font_size) {
            return Err(SettingsError::FontSizeOutOfRange);
        }
        if !["stacked", "side"].contains(&self.layout.as_str()) {
            return Err(SettingsError::InvalidLayout);
        }
        if ![&self.ui_font, &self.code_font].iter().all(|f| is_valid_font_name(f)) {
            return Err(SettingsError::InvalidFontName);
        }
        if self.clipboard_shortcut.chars().count() > SHORTCUT_MAX || self.clipboard_shortcut.chars().any(char::is_control) {
            return Err(SettingsError::InvalidShortcut);
        }
        if !["windows", "ai"].contains(&self.picture_reader.as_str()) {
            return Err(SettingsError::InvalidPictureReader);
        }
        if let Some(e) = &self.picture_ai_engine {
            let ok = e == "claude" || e.strip_prefix("openai:").is_some_and(|id| self.openai_profiles.iter().any(|p| p.id == id));
            if !ok {
                return Err(SettingsError::InvalidPictureEngine);
            }
        }
        if !UI_LANGUAGE_SETTINGS.contains(&self.ui_language.as_str()) {
            return Err(SettingsError::InvalidUiLanguage);
        }
        for p in &self.openai_profiles {
            if [&p.name, &p.base_url, &p.model].iter().any(|f| f.trim().is_empty()) {
                return Err(SettingsError::IncompleteProfile(p.name.clone()));
            }
        }
        Ok(())
    }

    /// The manual proxy URL, trimmed; `None` when unset or blank.
    pub fn proxy(&self) -> Option<&str> {
        self.proxy_url.as_deref().map(str::trim).filter(|p| !p.is_empty())
    }

    /// Rule sources, rule-target bases and fallback bases; deduplicated, in first-seen order.
    pub fn recognized_languages(&self) -> Vec<SourceLang> {
        let all = self
            .rules
            .iter()
            .map(|r| r.source)
            .chain(self.rules.iter().map(|r| r.target.base()))
            .chain([self.fallback_target.base(), self.fallback_target_alt.base()]);
        let mut out = Vec::new();
        for l in all {
            if !out.contains(&l) {
                out.push(l);
            }
        }
        out
    }
}

/// Loads settings; never fails. A missing file gives defaults; an unreadable,
/// invalid or newer-version file is copied to `<path>.bad` and defaults are returned.
pub fn load(path: &Path) -> Settings {
    let text = match std::fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
        Err(_) => {
            // Best effort: keep a copy before a later save replaces the file.
            let _ = std::fs::copy(path, bad_path(path));
            return Settings::default();
        }
    };
    match serde_json::from_slice::<Settings>(&text) {
        Ok(s) if s.version == CURRENT_VERSION && s.validate().is_ok() => s,
        _ => {
            let _ = std::fs::write(bad_path(path), &text);
            Settings::default()
        }
    }
}

fn bad_path(path: &Path) -> std::ffi::OsString {
    let mut bad = path.as_os_str().to_owned();
    bad.push(".bad");
    bad
}

pub fn save(path: &Path, s: &Settings) -> Result<(), SettingsError> {
    s.validate()?;
    let io = |e: std::io::Error| SettingsError::Io(e.to_string());
    let json = serde_json::to_string_pretty(s).map_err(|e| SettingsError::Io(e.to_string()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, json).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}
