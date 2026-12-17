use translator_core::engine::{check_input, map_http_status, system_prompt};
use translator_core::{EngineError, EngineId, SourceChoice, SourceLang, TargetLang};

#[test]
fn engine_id_roundtrip() {
    for s in ["claude", "google", "google-free", "deepl", "deepseek", "openai:local-1"] {
        let id: EngineId = s.parse().unwrap();
        assert_eq!(id.to_string(), s);
    }
    assert_eq!("openai:x".parse::<EngineId>().unwrap(), EngineId::OpenAi("x".into()));
    assert!("openai:".parse::<EngineId>().is_err());
    assert!("bogus".parse::<EngineId>().is_err());
}

#[test]
fn rejects_text_over_limit() {
    assert!(check_input(&"字".repeat(20_000)).is_ok());
    assert_eq!(check_input(&"字".repeat(20_001)), Err(EngineError::TooLong));
}

#[test]
fn status_mapping() {
    assert_eq!(map_http_status("Claude", 401, ""), EngineError::InvalidKey("Claude".into()));
    assert_eq!(map_http_status("Claude", 403, "x"), EngineError::InvalidKey("Claude".into()));
    assert_eq!(map_http_status("Claude", 429, ""), EngineError::RateLimited("Claude".into()));
    assert_eq!(
        map_http_status("Claude", 500, r#"{"error":{"message":"boom"}}"#),
        EngineError::Api("Claude".into(), "boom".into())
    );
    assert_eq!(
        map_http_status("X", 400, r#"{"message":"bad"}"#),
        EngineError::Api("X".into(), "bad".into())
    );
    assert_eq!(
        map_http_status("X", 502, "  raw body "),
        EngineError::Api("X".into(), "raw body".into())
    );
    match map_http_status("X", 500, &"字".repeat(500)) {
        EngineError::Api(_, m) => assert_eq!(m.chars().count(), 200),
        e => panic!("{e:?}"),
    }
    assert_eq!(
        EngineError::MissingKey("DeepL".into()).to_string(),
        "No API key set for DeepL — open Settings"
    );
}

#[test]
fn prompt_names_languages() {
    let en = SourceLang::parse("en").unwrap();
    let p = system_prompt(SourceChoice::Lang(en), TargetLang::parse("zh-Hans").unwrap());
    assert!(p.contains("from English into Simplified Chinese"), "{p}");
    let p = system_prompt(SourceChoice::Auto, TargetLang::parse("en-US").unwrap());
    assert!(p.contains("text into American English"), "{p}");
}

#[test]
fn prompt_mentions_math_placeholders() {
    let p = system_prompt(SourceChoice::Auto, TargetLang::parse("zh-Hans").unwrap());
    assert!(p.contains("@@MATH_1@@"), "{p}");
    assert!(p.contains("@@CODE_BLOCK_1@@"), "{p}");
    assert!(p.contains("formula") || p.contains("LaTeX"), "{p}");
}
