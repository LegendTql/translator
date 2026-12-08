use std::sync::Mutex;

use futures::StreamExt;
use serde_json::{json, Value};
use translator_core::engine::deepl::endpoint;
use translator_core::{
    http_client, Chunk, DeeplEngine, EngineError, GoogleEngine, MtTranslator, SegmentTranslator,
    SourceChoice, SourceLang, TargetLang, TranslateRequest, Translator,
};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn req(text: &str, source: SourceChoice, target: &str) -> TranslateRequest {
    TranslateRequest { text: text.into(), source, target: TargetLang::parse(target).unwrap() }
}

fn en() -> SourceChoice {
    SourceChoice::Lang(SourceLang::parse("en").unwrap())
}

fn google(base: &str, key: Option<&str>) -> MtTranslator<GoogleEngine> {
    MtTranslator(GoogleEngine {
        base_url: base.into(),
        api_key: key.map(Into::into),
        client: http_client(None).unwrap(),
    })
}

fn deepl(base: &str, key: Option<&str>) -> MtTranslator<DeeplEngine> {
    MtTranslator(DeeplEngine {
        base_url_override: Some(base.into()),
        api_key: key.map(Into::into),
        client: http_client(None).unwrap(),
    })
}

async fn run(t: &dyn Translator, r: TranslateRequest) -> Result<Vec<Chunk>, EngineError> {
    let mut s = t.translate(r).await?;
    let mut out = vec![];
    while let Some(item) = s.next().await {
        out.push(item?);
    }
    Ok(out)
}

fn text(chunks: &[Chunk]) -> String {
    match chunks {
        [Chunk::Text { text }] => text.clone(),
        other => panic!("expected one text chunk, got {other:?}"),
    }
}

fn google_reply(items: &[&str]) -> ResponseTemplate {
    let tr: Vec<Value> = items.iter().map(|t| json!({ "translatedText": t })).collect();
    ResponseTemplate::new(200).set_body_json(json!({ "data": { "translations": tr } }))
}

fn deepl_reply(items: &[&str]) -> ResponseTemplate {
    let tr: Vec<Value> = items.iter().map(|t| json!({ "text": t })).collect();
    ResponseTemplate::new(200).set_body_json(json!({ "translations": tr }))
}

async fn body_of(server: &MockServer) -> Value {
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 1);
    serde_json::from_slice(&reqs[0].body).unwrap()
}

#[tokio::test]
async fn google_sends_html_mode() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/language/translate/v2"))
        .and(query_param("key", "k"))
        .respond_with(google_reply(&["你好", "世界"]))
        .mount(&server)
        .await;
    let out = run(&google(&server.uri(), Some("k")), req("Hello\n\nWorld\n", en(), "zh-Hans"))
        .await
        .unwrap();
    assert_eq!(text(&out), "你好\n\n世界\n");
    let b = body_of(&server).await;
    assert_eq!(b["format"], "html");
    assert_eq!(b["target"], "zh-CN");
    assert_eq!(b["source"], "en");
    assert_eq!(b["q"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn google_auto_omits_source() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(google_reply(&["你好"])).mount(&server).await;
    run(&google(&server.uri(), Some("k")), req("Hello", SourceChoice::Auto, "zh-Hans"))
        .await
        .unwrap();
    assert!(body_of(&server).await.get("source").is_none());
}

#[tokio::test]
async fn google_403_invalid_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(403).set_body_string("{\"error\":{\"message\":\"bad\"}}"))
        .mount(&server)
        .await;
    let err = run(&google(&server.uri(), Some("k")), req("Hello", en(), "zh-Hans"))
        .await
        .err()
        .unwrap();
    assert_eq!(err, EngineError::InvalidKey("Google Cloud".into()));
}

#[test]
fn deepl_free_endpoint() {
    assert_eq!(endpoint("abc:fx"), "https://api-free.deepl.com");
    assert_eq!(endpoint("abc"), "https://api.deepl.com");
}

#[tokio::test]
async fn deepl_sends_tag_handling() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/translate"))
        .and(header("authorization", "DeepL-Auth-Key k"))
        .respond_with(deepl_reply(&["Hello"]))
        .mount(&server)
        .await;
    let src = SourceChoice::Lang(SourceLang::parse("zh").unwrap());
    let out = run(&deepl(&server.uri(), Some("k")), req("你好", src, "en-US")).await.unwrap();
    assert_eq!(text(&out), "Hello");
    let b = body_of(&server).await;
    assert_eq!(b["target_lang"], "EN-US");
    assert_eq!(b["tag_handling"], "html");
    assert_eq!(b["source_lang"], "ZH");
    assert_eq!(b["text"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn deepl_456_quota() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(456)).mount(&server).await;
    let err = run(&deepl(&server.uri(), Some("k")), req("Hello", en(), "zh-Hans"))
        .await
        .err()
        .unwrap();
    assert_eq!(err, EngineError::Api("DeepL".into(), "monthly character quota used up".into()));
}

#[tokio::test]
async fn mt_missing_key_makes_no_request() {
    let server = MockServer::start().await;
    for key in [None, Some("")] {
        let err = run(&google(&server.uri(), key), req("Hello", en(), "zh-Hans")).await.err().unwrap();
        assert_eq!(err, EngineError::MissingKey("Google Cloud".into()));
        let err = run(&deepl(&server.uri(), key), req("Hello", en(), "zh-Hans")).await.err().unwrap();
        assert_eq!(err, EngineError::MissingKey("DeepL".into()));
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn mt_code_only_makes_no_call() {
    let server = MockServer::start().await;
    let md = "```rust\nfn main() {}\n```\n";
    let out = run(&google(&server.uri(), Some("k")), req(md, en(), "zh-Hans")).await.unwrap();
    assert_eq!(text(&out), md);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn mt_end_to_end_keeps_code_block() {
    let server = MockServer::start().await;
    let responder = |r: &wiremock::Request| {
        let b: Value = serde_json::from_slice(&r.body).unwrap();
        let tr: Vec<Value> = b["q"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| json!({ "translatedText": s.as_str().unwrap().replace("Hello", "你好") }))
            .collect();
        ResponseTemplate::new(200).set_body_json(json!({ "data": { "translations": tr } }))
    };
    Mock::given(method("POST")).respond_with(responder).mount(&server).await;
    let code = "```rust\nlet Hello = 1; // Hello\n```\n";
    let md = format!("# Hello `x`\n\n{code}\nHello **there**.\n");
    let out = run(&google(&server.uri(), Some("k")), req(&md, en(), "zh-Hans")).await.unwrap();
    let got = text(&out);
    assert!(got.contains(code), "code block changed: {got}");
    assert!(got.contains("# 你好 `x`"), "{got}");
    assert!(got.contains("你好 **there**."), "{got}");
    let b = body_of(&server).await;
    assert!(!b["q"].to_string().contains("let Hello"));
}

#[tokio::test]
async fn mt_segment_count_mismatch_is_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(google_reply(&["only one"])).mount(&server).await;
    let err = run(&google(&server.uri(), Some("k")), req("A\n\nB\n", en(), "zh-Hans"))
        .await
        .err()
        .unwrap();
    assert_eq!(err, EngineError::Api("Google Cloud".into(), "unexpected response".into()));
}

/// 120 paragraphs `P0`..`P119`; the echo responders below turn each `P` into `T`.
fn many_paragraphs() -> String {
    (0..120).map(|i| format!("P{i}\n\n")).collect()
}

fn echo(items: &Value, field: &str) -> Vec<Value> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|s| json!({ field: s.as_str().unwrap().replace('P', "T") }))
        .collect()
}

async fn batch_sizes(server: &MockServer, field: &str) -> Vec<usize> {
    let reqs = server.received_requests().await.unwrap();
    reqs.iter()
        .map(|r| serde_json::from_slice::<Value>(&r.body).unwrap()[field].as_array().unwrap().len())
        .collect()
}

#[tokio::test]
async fn deepl_splits_into_batches_of_50_in_order() {
    let server = MockServer::start().await;
    let responder = |r: &wiremock::Request| {
        let b: Value = serde_json::from_slice(&r.body).unwrap();
        ResponseTemplate::new(200).set_body_json(json!({ "translations": echo(&b["text"], "text") }))
    };
    Mock::given(method("POST")).respond_with(responder).mount(&server).await;
    let md = many_paragraphs();
    let out = run(&deepl(&server.uri(), Some("k")), req(&md, en(), "zh-Hans")).await.unwrap();
    assert_eq!(text(&out), md.replace('P', "T"));
    assert_eq!(batch_sizes(&server, "text").await, vec![50, 50, 20]);
}

#[tokio::test]
async fn google_sends_120_segments_in_one_request() {
    let server = MockServer::start().await;
    let responder = |r: &wiremock::Request| {
        let b: Value = serde_json::from_slice(&r.body).unwrap();
        let tr = echo(&b["q"], "translatedText");
        ResponseTemplate::new(200).set_body_json(json!({ "data": { "translations": tr } }))
    };
    Mock::given(method("POST")).respond_with(responder).mount(&server).await;
    let md = many_paragraphs();
    let out = run(&google(&server.uri(), Some("k")), req(&md, en(), "zh-Hans")).await.unwrap();
    assert_eq!(text(&out), md.replace('P', "T"));
    assert_eq!(batch_sizes(&server, "q").await, vec![120]);
}

#[tokio::test]
async fn mt_count_mismatch_in_a_later_batch_is_error() {
    let server = MockServer::start().await;
    // Always 50 items: right for the first two batches, wrong for the last (20).
    Mock::given(method("POST")).respond_with(deepl_reply(&["x"; 50])).mount(&server).await;
    let err = run(&deepl(&server.uri(), Some("k")), req(&many_paragraphs(), en(), "zh-Hans"))
        .await
        .err()
        .unwrap();
    assert_eq!(err, EngineError::Api("DeepL".into(), "unexpected response".into()));
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

/// Records the size of every batch; uppercases the segments.
struct Recorder {
    max_bytes: usize,
    batches: Mutex<Vec<Vec<String>>>,
}

#[async_trait::async_trait]
impl SegmentTranslator for Recorder {
    fn display_name(&self) -> String {
        "Rec".into()
    }
    fn max_segments(&self) -> usize {
        100
    }
    fn max_batch_bytes(&self) -> usize {
        self.max_bytes
    }
    async fn translate_html(
        &self,
        segments: Vec<String>,
        _: SourceChoice,
        _: TargetLang,
    ) -> Result<Vec<String>, EngineError> {
        self.batches.lock().unwrap().push(segments.clone());
        Ok(segments.iter().map(|s| s.to_uppercase()).collect())
    }
}

#[tokio::test]
async fn mt_splits_batches_by_bytes() {
    let rec = MtTranslator(Recorder { max_bytes: 10, batches: Mutex::new(vec![]) });
    // Segments of 4, 4, 4, 12 (alone, over the cap) and 4 bytes.
    let md = "aaaa\n\nbbbb\n\ncccc\n\ndddddddddddd\n\neeee\n";
    let out = run(&rec, req(md, en(), "zh-Hans")).await.unwrap();
    assert_eq!(text(&out), md.to_uppercase());
    let batches = rec.0.batches.lock().unwrap().clone();
    assert_eq!(
        batches,
        vec![vec!["aaaa", "bbbb"], vec!["cccc"], vec!["dddddddddddd"], vec!["eeee"]]
    );
}

const SAMPLE: &str = "# Fix `parse_args()` crash\n\n- Fixed in **cli.rs**, see [docs](https://x.y/a).\n\n```rust\nfn main() {}\n```\n";

#[tokio::test]
#[ignore = "needs GOOGLE_API_KEY"]
async fn smoke_google() {
    let Ok(key) = std::env::var("GOOGLE_API_KEY") else {
        eprintln!("GOOGLE_API_KEY not set; skipping");
        return;
    };
    let t = google("https://translation.googleapis.com", Some(&key));
    let out = run(&t, req(SAMPLE, en(), "zh-Hans")).await.unwrap();
    println!("{}", text(&out));
}

#[tokio::test]
#[ignore = "needs DEEPL_API_KEY"]
async fn smoke_deepl() {
    let Ok(key) = std::env::var("DEEPL_API_KEY") else {
        eprintln!("DEEPL_API_KEY not set; skipping");
        return;
    };
    let t = MtTranslator(DeeplEngine {
        base_url_override: None,
        api_key: Some(key),
        client: http_client(None).unwrap(),
    });
    let out = run(&t, req(SAMPLE, en(), "zh-Hans")).await.unwrap();
    println!("{}", text(&out));
}
