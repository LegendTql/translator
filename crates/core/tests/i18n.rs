//! The interface language is process-wide, and the tests in this binary run in parallel. Every test whose
//! result depends on the language holds `LANG_LOCK` for its whole length (`lock()`), and switches the language
//! only through `in_lang`, which puts English back.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};

use translator_core::i18n::{resolve, set_ui_lang, ui_lang, Msg, UiLang};
use translator_core::{EngineError, HistoryError, SettingsError};

static LANG_LOCK: Mutex<()> = Mutex::new(());

/// Held for a whole test: no other test can switch the language meanwhile.
fn lock() -> MutexGuard<'static, ()> {
    LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` with the language set to `l`, then puts English back (even if `f` panics). The caller holds
/// `lock()`, which the guard argument proves.
fn in_lang<T>(_held: &MutexGuard<'static, ()>, l: UiLang, f: impl FnOnce() -> T) -> T {
    let _reset = switch_to(l);
    f()
}

/// Puts English back when dropped.
struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        set_ui_lang(UiLang::En);
    }
}

/// Sets the language until the returned guard drops (for async tests, which hold `lock()` throughout).
fn switch_to(l: UiLang) -> Reset {
    set_ui_lang(l);
    Reset
}

fn params(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        out.insert(rest[open + 1..open + close].to_string());
        rest = &rest[open + close + 1..];
    }
    out
}

fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

#[test]
fn resolve_system_follows_windows() {
    assert_eq!(resolve("system", true), UiLang::ZhHans);
    assert_eq!(resolve("system", false), UiLang::En);
    // A fixed choice ignores Windows.
    assert_eq!(resolve("en", true), UiLang::En);
    assert_eq!(resolve("zh-Hans", false), UiLang::ZhHans);
    // Anything else (validation refuses it) follows Windows.
    assert_eq!(resolve("", true), UiLang::ZhHans);
    assert_eq!(resolve("", false), UiLang::En);
    assert_eq!(UiLang::En.tag(), "en");
    assert_eq!(UiLang::ZhHans.tag(), "zh-Hans");
}

#[test]
fn every_rust_message_has_both_languages() {
    assert!(!Msg::ALL.is_empty());
    for &m in Msg::ALL {
        let en = m.text_in(UiLang::En);
        let zh = m.text_in(UiLang::ZhHans);
        assert!(!en.trim().is_empty(), "{m:?}");
        assert!(has_cjk(zh), "{m:?} has no Chinese: {zh}");
        assert!(!has_cjk(en), "{m:?} English has Chinese: {en}");
        assert_eq!(params(en), params(zh), "{m:?}");
        // Full-width punctuation next to Chinese: no ASCII , : ; ( ) ? ! . beside a Chinese character.
        let chars: Vec<char> = zh.chars().collect();
        for w in chars.windows(2) {
            let ascii = |c: char| ",:;()?!.".contains(c);
            let cjk = |c: char| ('\u{4e00}'..='\u{9fff}').contains(&c);
            assert!(!((cjk(w[0]) && ascii(w[1])) || (ascii(w[0]) && cjk(w[1]))), "{m:?}: {zh}");
        }
    }
}

#[test]
fn fill_substitutes_named_params_once() {
    assert_eq!(Msg::MissingKey.fill_in(UiLang::En, &[("engine", "Claude")]), "No API key set for Claude — open Settings");
    // A value that looks like a parameter is not substituted again.
    assert_eq!(
        Msg::ApiError.fill_in(UiLang::En, &[("engine", "{message}"), ("message", "x")]),
        "{message} error: x"
    );
}

#[test]
fn the_language_defaults_to_english() {
    let _held = lock();
    assert_eq!(ui_lang(), UiLang::En);
}

#[test]
fn engine_error_messages_follow_ui_lang() {
    let held = lock();
    let e = EngineError::Unreachable("https://api.anthropic.com".into());
    let zh = in_lang(&held, UiLang::ZhHans, || e.to_string());
    assert_eq!(zh, "无法连接 https://api.anthropic.com，请检查网络连接或代理（设置 › 网络）");
    let en = in_lang(&held, UiLang::En, || e.to_string());
    assert_eq!(en, "Can't reach https://api.anthropic.com — check your internet connection or proxy (Settings › Network)");

    let local = EngineError::Unreachable("http://localhost:11434/v1".into());
    assert!(has_cjk(&in_lang(&held, UiLang::ZhHans, || local.to_string())));
    for e in [
        EngineError::MissingKey("Claude".into()),
        EngineError::InvalidKey("Claude".into()),
        EngineError::RateLimited("Claude".into()),
        EngineError::Timeout("Claude".into()),
        EngineError::TooLong,
        EngineError::Api("Claude".into(), "boom".into()),
        EngineError::Interrupted("Claude".into()),
        EngineError::Unavailable("DeepL".into()),
    ] {
        let zh = in_lang(&held, UiLang::ZhHans, || e.to_string());
        assert!(has_cjk(&zh), "{e:?}: {zh}");
        assert!(!has_cjk(&e.to_string()), "{e:?}");
    }
    assert_eq!(
        in_lang(&held, UiLang::ZhHans, || EngineError::Api("Claude".into(), "boom".into()).to_string()),
        "Claude 出错：boom"
    );
    assert_eq!(ui_lang(), UiLang::En);
}

#[test]
fn settings_and_history_errors_follow_ui_lang() {
    let held = lock();
    let zh = in_lang(&held, UiLang::ZhHans, || SettingsError::InvalidProxy.to_string());
    assert_eq!(zh, "代理地址必须以 http://、https:// 或 socks5:// 开头");
    let zh = in_lang(&held, UiLang::ZhHans, || HistoryError::Empty.to_string());
    assert!(has_cjk(&zh), "{zh}");
    assert_eq!(SettingsError::InvalidProxy.to_string(), "Proxy must start with http://, https:// or socks5://");
}

#[test]
fn proxy_errors_in_chinese_still_hide_the_password() {
    let held = lock();
    let e = in_lang(&held, UiLang::ZhHans, || translator_core::http_client(Some("http://user:pa ss@[bad")).unwrap_err());
    assert!(has_cjk(&e), "{e}");
    assert!(!e.contains("pa ss"), "{e}");
}

#[test]
fn messages_match_in_either_language() {
    let zh = Msg::SplitFailed.text_in(UiLang::ZhHans);
    assert!(Msg::SplitFailed.is(zh));
    assert!(Msg::SplitFailed.is(Msg::SplitFailed.text_in(UiLang::En)));
    assert!(!Msg::SplitFailed.is("something else"));
}

#[test]
fn an_engine_error_without_a_message_is_unknown_error_in_chinese() {
    use futures::StreamExt;
    use translator_core::{http_client, ClaudeEngine, SourceChoice, SourceLang, TargetLang, TranslateRequest, Translator};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // A runtime of its own: the language lock is a std Mutex, held for the whole test.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let held = lock();
    let e = in_lang(&held, UiLang::ZhHans, || {
        rt.block_on(async {
            let server = MockServer::start().await;
            let body = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\"}}\n\n";
            Mock::given(wiremock::matchers::method("POST"))
                .respond_with(ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(body))
                .mount(&server)
                .await;
            let engine = ClaudeEngine {
                base_url: server.uri(),
                model: "m".into(),
                api_key: Some("k".into()),
                client: http_client(None).unwrap(),
            };
            let req = TranslateRequest {
                text: "x".into(),
                source: SourceChoice::Lang(SourceLang::parse("en").unwrap()),
                target: TargetLang::parse("zh-Hans").unwrap(),
            };
            let mut stream = engine.translate(req).await.unwrap();
            let mut error = None;
            while let Some(item) = stream.next().await {
                if let Err(e) = item {
                    error = Some(e);
                }
            }
            error.expect("an error event")
        })
    });
    assert_eq!(e, EngineError::Api("Claude".into(), "未知错误".into()));
    assert_eq!(in_lang(&held, UiLang::ZhHans, || e.to_string()), "Claude 出错：未知错误");
    assert_eq!(Msg::UnknownError.text_in(UiLang::En), "unknown error");
}
