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
