use translator_core::{supported_sources, supported_targets, SourceLang, TargetLang};

#[test]
fn parses_supported_and_rejects_unknown() {
    assert_eq!(SourceLang::parse("en").unwrap().code(), "en");
    assert_eq!(SourceLang::parse("zh").unwrap().code(), "zh");
    assert!(SourceLang::parse("fr").is_none());
    assert!(TargetLang::parse("zh").is_none());
    assert_eq!(TargetLang::parse("zh-Hant").unwrap().tag(), "zh-Hant");
    assert_eq!(supported_sources().len(), 2);
    assert_eq!(supported_targets().len(), 4);
}

#[test]
fn engine_codes() {
    let en = SourceLang::parse("en").unwrap();
    let zh = SourceLang::parse("zh").unwrap();
    assert_eq!((en.english_name(), en.deepl_code(), en.google_code()), ("English", "EN", "en"));
    assert_eq!((zh.english_name(), zh.deepl_code(), zh.google_code()), ("Chinese", "ZH", "zh-CN"));
    let exp = [
        ("en-US", "en", "English (US)", "American English", "EN-US", "en"),
        ("en-GB", "en", "English (UK)", "British English", "EN-GB", "en"),
        ("zh-Hans", "zh", "Chinese (Simplified)", "Simplified Chinese", "ZH-HANS", "zh-CN"),
        ("zh-Hant", "zh", "Chinese (Traditional)", "Traditional Chinese", "ZH-HANT", "zh-TW"),
    ];
    for (tag, base, disp, llm, deepl, google) in exp {
        let t = TargetLang::parse(tag).unwrap();
        assert_eq!(t.tag(), tag);
        assert_eq!(t.base().code(), base);
        assert_eq!(t.display_name(), disp);
        assert_eq!(t.llm_name(), llm);
        assert_eq!(t.deepl_code(), deepl);
        assert_eq!(t.google_code(), google);
    }
}

#[test]
fn lingua_roundtrip() {
    for s in supported_sources() {
        assert_eq!(SourceLang::from_lingua(s.to_lingua()), Some(*s));
    }
    assert_eq!(SourceLang::from_lingua(lingua::Language::English).unwrap().code(), "en");
}

#[test]
fn serde_roundtrip_and_unknown_rejected() {
    let s = SourceLang::parse("zh").unwrap();
    assert_eq!(serde_json::to_string(&s).unwrap(), "\"zh\"");
    assert_eq!(serde_json::from_str::<SourceLang>("\"zh\"").unwrap(), s);
    assert!(serde_json::from_str::<SourceLang>("\"fr\"").is_err());
    let t = TargetLang::parse("en-GB").unwrap();
    assert_eq!(serde_json::to_string(&t).unwrap(), "\"en-GB\"");
    assert_eq!(serde_json::from_str::<TargetLang>("\"en-GB\"").unwrap(), t);
    assert!(serde_json::from_str::<TargetLang>("\"zh\"").is_err());
}
