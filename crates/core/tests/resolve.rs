use translator_core::resolve::{resolve_target, SourceChoice};
use translator_core::settings::Settings;
use translator_core::{SourceLang, TargetLang};

fn s(c: &str) -> SourceLang { SourceLang::parse(c).unwrap() }
fn t(c: &str) -> TargetLang { TargetLang::parse(c).unwrap() }
fn no_rules() -> Settings { Settings { rules: vec![], ..Settings::default() } }

#[test]
fn rule_wins() {
    let d = Settings::default();
    assert_eq!(resolve_target(&d, SourceChoice::Lang(s("en"))), t("zh-Hans"));
    assert_eq!(resolve_target(&d, SourceChoice::Lang(s("zh"))), t("en-US"));
}

#[test]
fn already_in_fallback_uses_alt() {
    assert_eq!(resolve_target(&no_rules(), SourceChoice::Lang(s("en"))), t("zh-Hans"));
}

#[test]
fn no_rule_uses_fallback() {
    assert_eq!(resolve_target(&no_rules(), SourceChoice::Lang(s("zh"))), t("en-US"));
}

#[test]
fn auto_goes_to_fallback() {
    assert_eq!(resolve_target(&Settings::default(), SourceChoice::Auto), t("en-US"));
}

#[test]
fn serde_shape() {
    assert_eq!(serde_json::to_string(&SourceChoice::Auto).unwrap(), r#"{"kind":"auto"}"#);
    assert_eq!(serde_json::to_string(&SourceChoice::Lang(s("en"))).unwrap(), r#"{"kind":"lang","lang":"en"}"#);
    let c: SourceChoice = serde_json::from_str(r#"{"kind":"lang","lang":"zh"}"#).unwrap();
    assert_eq!(c, SourceChoice::Lang(s("zh")));
    let a: SourceChoice = serde_json::from_str(r#"{"kind":"auto"}"#).unwrap();
    assert_eq!(a, SourceChoice::Auto);
}
