use translator_core::settings::{load, save, OpenAiProfile, Rule, Settings, SettingsError};
use translator_core::{SourceLang, TargetLang};

fn s(c: &str) -> SourceLang { SourceLang::parse(c).unwrap() }
fn t(c: &str) -> TargetLang { TargetLang::parse(c).unwrap() }

#[test]
fn defaults_match_spec() {
    let d = Settings::default();
    assert_eq!(d.version, 1);
    assert_eq!(d.rules, vec![Rule { source: s("en"), target: t("zh-Hans") }, Rule { source: s("zh"), target: t("en-US") }]);
    assert_eq!(d.fallback_target, t("en-US"));
    assert_eq!(d.fallback_target_alt, t("zh-Hans"));
    assert_eq!(d.default_engine, "google-free");
    assert_eq!(d.last_engine, None);
    assert_eq!(d.debounce_ms, 700);
    assert_eq!(d.claude_model, "claude-haiku-5-5");
    assert_eq!(d.deepseek_model, "deepseek-chat");
    assert!(d.openai_profiles.is_empty());
    assert_eq!(d.validate(), Ok(()));
}

#[test]
fn recognized_languages_default_is_en_zh() {
    assert_eq!(Settings::default().recognized_languages(), vec![s("en"), s("zh")]);
}

#[test]
fn validate_rejects_duplicate_source() {
    let mut d = Settings::default();
    d.rules.push(Rule { source: s("en"), target: t("zh-Hant") });
    assert_eq!(d.validate(), Err(SettingsError::DuplicateSource("en".into())));
    assert_eq!(d.validate().unwrap_err().to_string(), "en has more than one rule");
}

#[test]
fn validate_rejects_self_rule() {
    let d = Settings { rules: vec![Rule { source: s("en"), target: t("en-GB") }], ..Default::default() };
    let e = d.validate().unwrap_err();
    assert_eq!(e, SettingsError::SelfRule("en".into(), "en-GB".into()));
    assert_eq!(e.to_string(), "Rule en → en-GB translates a language into itself");
}

#[test]
fn validate_rejects_same_base_fallbacks() {
    let d = Settings { fallback_target: t("en-US"), fallback_target_alt: t("en-GB"), ..Default::default() };
    assert_eq!(d.validate(), Err(SettingsError::FallbacksSameLanguage));
}

#[test]
fn validate_rejects_debounce() {
    for v in [100, 6000] {
        let d = Settings { debounce_ms: v, ..Default::default() };
        assert_eq!(d.validate(), Err(SettingsError::DebounceOutOfRange));
    }
}

#[test]
fn validate_rejects_incomplete_profile() {
    let mut d = Settings::default();
    d.openai_profiles.push(OpenAiProfile { id: "p1".into(), name: "Local".into(), base_url: "".into(), model: "m".into() });
    let e = d.validate().unwrap_err();
    assert_eq!(e, SettingsError::IncompleteProfile("Local".into()));
    assert!(e.to_string().contains("\"Local\""));
}

#[test]
fn save_then_load_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("sub").join("settings.json");
    let d = Settings { debounce_ms: 900, last_engine: Some("google".into()), ..Default::default() };
    save(&p, &d).unwrap();
    assert_eq!(load(&p), d);
    assert!(!dir.path().join("sub").join("settings.json.tmp").exists());
}

#[test]
fn save_refuses_invalid_and_leaves_file_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    save(&p, &Settings::default()).unwrap();
    let before = std::fs::read(&p).unwrap();
    let bad = Settings { debounce_ms: 1, ..Default::default() };
    assert_eq!(save(&p, &bad), Err(SettingsError::DebounceOutOfRange));
    assert_eq!(std::fs::read(&p).unwrap(), before);
}

#[test]
fn missing_file_gives_defaults() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load(&dir.path().join("nope.json")), Settings::default());
}

#[test]
fn garbage_file_falls_back_and_backs_up() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    std::fs::write(&p, "{{ not json").unwrap();
    assert_eq!(load(&p), Settings::default());
    assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), "{{ not json");
}

#[test]
fn unknown_language_code_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["fallback_target"] = serde_json::json!("fr-FR");
    std::fs::write(&p, v.to_string()).unwrap();
    assert_eq!(load(&p), Settings::default());
    assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), v.to_string());
}

#[test]
fn newer_version_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["version"] = serde_json::json!(2);
    std::fs::write(&p, v.to_string()).unwrap();
    assert_eq!(load(&p), Settings::default());
    assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), v.to_string());
}

#[test]
fn version_zero_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["version"] = serde_json::json!(0);
    std::fs::write(&p, v.to_string()).unwrap();
    assert_eq!(load(&p), Settings::default());
    assert!(dir.path().join("settings.json.bad").exists());
}

#[test]
fn invalid_settings_fall_back_and_back_up() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["debounce_ms"] = serde_json::json!(5);
    std::fs::write(&p, v.to_string()).unwrap();
    assert_eq!(load(&p), Settings::default());
    assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), v.to_string());
}

#[test]
fn bad_backup_overwrites_older_bad() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    std::fs::write(dir.path().join("settings.json.bad"), "old").unwrap();
    std::fs::write(&p, "new garbage").unwrap();
    load(&p);
    assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), "new garbage");
}

#[test]
fn unreadable_path_gives_defaults_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    std::fs::create_dir(&p).unwrap();
    assert_eq!(load(&p), Settings::default());
    // The copy to `.bad` fails for a directory; nothing is written in its place.
    assert!(!dir.path().join("settings.json.bad").exists());
}

#[test]
fn missing_file_writes_no_backup() {
    let dir = tempfile::tempdir().unwrap();
    load(&dir.path().join("settings.json"));
    assert!(!dir.path().join("settings.json.bad").exists());
}

#[test]
fn validate_rejects_empty_deepseek_model() {
    let d = Settings { deepseek_model: "  ".into(), ..Default::default() };
    let e = d.validate().unwrap_err();
    assert_eq!(e, SettingsError::EmptyDeepSeekModel);
    assert_eq!(e.to_string(), "DeepSeek model can't be empty");
}

#[test]
fn old_settings_without_deepseek_model_load() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v.as_object_mut().unwrap().remove("deepseek_model");
    v["debounce_ms"] = serde_json::json!(900);
    std::fs::write(&p, v.to_string()).unwrap();
    let s = load(&p);
    assert_eq!(s.deepseek_model, "deepseek-chat");
    assert_eq!(s.debounce_ms, 900);
    assert!(!dir.path().join("settings.json.bad").exists());
}

#[test]
fn proxy_defaults_to_none_and_accepts_supported_schemes() {
    assert_eq!(Settings::default().proxy_url, None);
    for p in ["http://127.0.0.1:7890", "https://proxy.example.com:443", "socks5://user:pw@10.0.0.1:1080", "HTTP://host:1", ""] {
        let d = Settings { proxy_url: Some(p.into()), ..Default::default() };
        assert_eq!(d.validate(), Ok(()), "{p}");
    }
}

#[test]
fn validate_rejects_proxy_with_other_scheme() {
    for p in ["ftp://user:s3cret@host:21", "127.0.0.1:7890", "socks4://host:1080", "user:s3cret@host:8080"] {
        let d = Settings { proxy_url: Some(p.into()), ..Default::default() };
        let e = d.validate().unwrap_err();
        assert_eq!(e, SettingsError::InvalidProxy, "{p}");
        assert_eq!(e.to_string(), "Proxy must start with http://, https:// or socks5://");
    }
}

#[test]
fn proxy_is_trimmed_and_blank_means_none() {
    let with = |p: Option<&str>| Settings { proxy_url: p.map(str::to_string), ..Default::default() };
    assert_eq!(with(None).proxy(), None);
    assert_eq!(with(Some("  ")).proxy(), None);
    assert_eq!(with(Some(" http://h:1 ")).proxy(), Some("http://h:1"));
}

#[test]
fn old_settings_without_new_fields_load() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    let obj = v.as_object_mut().unwrap();
    // Later tasks add their fields here.
    let new_fields: &[&str] = &["proxy_url", "auto_copy", "theme_mode", "accent", "ui_font", "code_font", "font_size", "layout", "clipboard_watch", "clipboard_shortcut", "clipboard_remote"];
    for field in new_fields {
        assert!(obj.remove(*field).is_some(), "{field} is not serialized");
    }
    v["debounce_ms"] = serde_json::json!(900);
    std::fs::write(&p, v.to_string()).unwrap();
    let s = load(&p);
    assert_eq!(s.debounce_ms, 900);
    assert_eq!(s.proxy_url, None);
    assert!(s.auto_copy);
    assert_eq!(s.theme_mode, "system");
    assert_eq!(s.accent, "#0A64D6");
    assert_eq!(s.ui_font, "");
    assert_eq!(s.code_font, "");
    assert_eq!(s.font_size, 15);
    assert_eq!(s.layout, "stacked");
    assert!(!s.clipboard_watch);
    assert_eq!(s.clipboard_shortcut, "Ctrl+Alt+T");
    assert!(!s.clipboard_remote);
    assert!(!dir.path().join("settings.json.bad").exists());
}

#[test]
fn debug_output_redacts_the_proxy_password() {
    for (url, password) in [("http://user:s3cret@host:1", "s3cret"), ("http://user:pa/ss@host:1", "pa/ss")] {
        let d = Settings { proxy_url: Some(url.into()), ..Default::default() };
        let out = format!("{d:?}");
        assert!(!out.contains(password), "{out}");
        assert!(out.contains("user:***@host:1"), "{out}");
        assert!(format!("{d:#?}").contains("debounce_ms: 700"), "other fields still shown");
    }
}

#[test]
fn appearance_defaults() {
    let d = Settings::default();
    assert_eq!(d.theme_mode, "system");
    assert_eq!(d.accent, "#0A64D6");
    assert_eq!(d.ui_font, "");
    assert_eq!(d.code_font, "");
    assert_eq!(d.font_size, 15);
}

#[test]
fn theme_mode_accepts_system_light_dark_only() {
    for m in ["system", "light", "dark"] {
        let d = Settings { theme_mode: m.into(), ..Default::default() };
        assert_eq!(d.validate(), Ok(()), "{m}");
    }
    for m in ["", "Dark", "auto", " light"] {
        let d = Settings { theme_mode: m.into(), ..Default::default() };
        let e = d.validate().unwrap_err();
        assert_eq!(e, SettingsError::InvalidThemeMode, "{m:?}");
        assert_eq!(e.to_string(), "Theme must be system, light or dark");
    }
}

#[test]
fn accent_must_be_a_six_digit_hex_colour() {
    for a in ["#0A64D6", "#6e56cf", "#000000", "#FFFFFF"] {
        let d = Settings { accent: a.into(), ..Default::default() };
        assert_eq!(d.validate(), Ok(()), "{a}");
    }
    for a in ["", "0A64D6", "#0A64D", "#0A64D6F", "#GGGGGG", "#fff", "red", "#0A64D6;", " #0A64D6"] {
        let d = Settings { accent: a.into(), ..Default::default() };
        let e = d.validate().unwrap_err();
        assert_eq!(e, SettingsError::InvalidAccent, "{a:?}");
        assert_eq!(e.to_string(), "Accent must be a colour like #0A64D6");
    }
}

#[test]
fn font_size_must_be_12_to_20() {
    for v in [12, 14, 20] {
        let d = Settings { font_size: v, ..Default::default() };
        assert_eq!(d.validate(), Ok(()), "{v}");
    }
    for v in [0, 11, 21, 200] {
        let d = Settings { font_size: v, ..Default::default() };
        let e = d.validate().unwrap_err();
        assert_eq!(e, SettingsError::FontSizeOutOfRange, "{v}");
        assert_eq!(e.to_string(), "Text size must be between 12 and 20");
    }
}

#[test]
fn font_names_accept_ordinary_family_names() {
    for f in ["", "Segoe UI", "Microsoft YaHei UI", "微软雅黑", "Fira Code", "O'Reilly Sans", "Name \"quoted\"", "Back\\slash", &"x".repeat(100)] {
        let d = Settings { ui_font: f.into(), code_font: f.into(), ..Default::default() };
        assert_eq!(d.validate(), Ok(()), "{f:?}");
    }
}

#[test]
fn font_names_reject_characters_that_could_break_css() {
    let long = "x".repeat(101);
    for f in ["a;b", "a{b", "a}b", "a<b", "a\nb", "a\tb", "a\u{7f}b", "a\u{0}b", long.as_str()] {
        for (ui, code) in [(f, ""), ("", f)] {
            let d = Settings { ui_font: ui.into(), code_font: code.into(), ..Default::default() };
            let e = d.validate().unwrap_err();
            assert_eq!(e, SettingsError::InvalidFontName, "{f:?}");
            assert_eq!(e.to_string(), "Font name contains characters that aren't allowed");
        }
    }
}

#[test]
fn appearance_round_trips_through_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let d = Settings {
        theme_mode: "dark".into(),
        accent: "#6E56CF".into(),
        ui_font: "Segoe UI".into(),
        code_font: "Cascadia Code".into(),
        font_size: 18,
        ..Default::default()
    };
    save(&p, &d).unwrap();
    assert_eq!(load(&p), d);
}

#[test]
fn a_tampered_font_name_in_the_file_falls_back_to_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["ui_font"] = serde_json::json!("x\"; } body { display: none");
    std::fs::write(&p, v.to_string()).unwrap();
    assert_eq!(load(&p), Settings::default());
    assert!(dir.path().join("settings.json.bad").exists());
}

#[test]
fn is_valid_font_name_matches_validate() {
    use translator_core::settings::is_valid_font_name;
    assert!(is_valid_font_name("Segoe UI"));
    assert!(is_valid_font_name(""));
    assert!(!is_valid_font_name("a;b"));
    assert!(!is_valid_font_name(&"é".repeat(101)));
    assert!(is_valid_font_name(&"é".repeat(100)), "the limit counts characters, not bytes");
}

#[test]
fn layout_defaults_to_stacked_and_validates() {
    assert_eq!(Settings::default().layout, "stacked");
    for l in ["stacked", "side"] {
        assert_eq!(Settings { layout: l.into(), ..Default::default() }.validate(), Ok(()), "{l}");
    }
    for l in ["", "Side", "grid"] {
        let e = Settings { layout: l.into(), ..Default::default() }.validate().unwrap_err();
        assert_eq!(e.to_string(), "Layout must be stacked or side", "{l}");
    }
}

#[test]
fn clipboard_defaults() {
    let d = Settings::default();
    assert!(!d.clipboard_watch);
    assert_eq!(d.clipboard_shortcut, "Ctrl+Alt+T");
    assert!(!d.clipboard_remote);
}

#[test]
fn clipboard_shortcut_validation() {
    let with = |s: &str| Settings { clipboard_shortcut: s.into(), ..Default::default() }.validate();
    assert_eq!(with(""), Ok(()));
    assert_eq!(with(&"a".repeat(50)), Ok(()));
    let e = with(&"a".repeat(51)).unwrap_err();
    assert_eq!(e, SettingsError::InvalidShortcut);
    assert_eq!(e.to_string(), "Shortcut must be at most 50 characters with no control characters");
    assert_eq!(with("Ctrl+\nC"), Err(SettingsError::InvalidShortcut));
}

#[test]
fn old_settings_json_gets_picture_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v.as_object_mut().unwrap().remove("picture_reader");
    v.as_object_mut().unwrap().remove("picture_ai_engine");
    std::fs::write(&p, v.to_string()).unwrap();
    let loaded = load(&p);
    assert_eq!(loaded.picture_reader, "windows");
    assert_eq!(loaded.picture_ai_engine, None);
    assert!(!dir.path().join("settings.json.bad").exists());
}

#[test]
fn validate_rejects_unknown_picture_reader() {
    for r in ["windows", "ai"] {
        assert_eq!(Settings { picture_reader: r.into(), ..Default::default() }.validate(), Ok(()), "{r}");
    }
    for r in ["", "Windows", "ocr"] {
        let e = Settings { picture_reader: r.into(), ..Default::default() }.validate().unwrap_err();
        assert_eq!(e, SettingsError::InvalidPictureReader, "{r}");
    }
}

#[test]
fn validate_rejects_picture_ai_engine_that_is_not_ai() {
    let profile = OpenAiProfile { id: "p1".into(), name: "n".into(), base_url: "http://x".into(), model: "m".into() };
    let with = |e: &str| Settings { picture_ai_engine: Some(e.into()), openai_profiles: vec![profile.clone()], ..Default::default() }.validate();
    for e in ["deepseek", "google-free", "openai:missing", ""] {
        assert_eq!(with(e), Err(SettingsError::InvalidPictureEngine), "{e}");
    }
    for e in ["claude", "openai:p1"] {
        assert_eq!(with(e), Ok(()), "{e}");
    }
}

#[test]
fn ui_language_defaults_to_system() {
    assert_eq!(Settings::default().ui_language, "system");
    for l in ["system", "en", "zh-Hans"] {
        assert_eq!(Settings { ui_language: l.into(), ..Default::default() }.validate(), Ok(()), "{l}");
    }
}

#[test]
fn old_settings_file_loads_ui_language_system() {
    // A v0.1.0 file has no `ui_language`; it loads as "system", and the next save writes the field.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v.as_object_mut().unwrap().remove("ui_language");
    std::fs::write(&p, v.to_string()).unwrap();
    let loaded = load(&p);
    assert_eq!(loaded.ui_language, "system");
    assert!(!dir.path().join("settings.json.bad").exists());
    save(&p, &loaded).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert_eq!(saved["ui_language"], "system");
}

#[test]
fn invalid_ui_language_is_rejected() {
    for l in ["", "zh", "zh-CN", "zh-Hant", "EN", "fr"] {
        let e = Settings { ui_language: l.into(), ..Default::default() }.validate().unwrap_err();
        assert_eq!(e, SettingsError::InvalidUiLanguage, "{l}");
    }
    assert_eq!(SettingsError::InvalidUiLanguage.to_string(), "Interface language must be system, en or zh-Hans");
    // A hand-edited file with an unknown language falls back to defaults, like other invalid settings.
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("settings.json");
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["ui_language"] = "klingon".into();
    std::fs::write(&p, v.to_string()).unwrap();
    assert_eq!(load(&p), Settings::default());
    assert!(dir.path().join("settings.json.bad").exists());
}
