use std::time::Duration;

use serde_json::{json, Value};
use translator_core::{
    http_client, EngineError, GoogleFreeEngine, MtTranslator, OpenAiEngine, SourceChoice, SourceLang,
    TargetLang, Translator,
};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn en() -> SourceChoice {
    SourceChoice::Lang(SourceLang::parse("en").unwrap())
}

fn zh() -> TargetLang {
    TargetLang::parse("zh-Hans").unwrap()
}

fn openai(base: &str) -> OpenAiEngine {
    OpenAiEngine {
        name: "Local".into(),
        base_url: base.into(),
        model: "m1".into(),
        api_key: None,
        client: http_client(None).unwrap(),
    }
}

/// An OpenAI-style SSE reply streaming `text` in one delta.
fn sse_text(text: &str) -> ResponseTemplate {
    let delta = json!({"choices": [{"delta": {"content": text}, "finish_reason": "stop"}]});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("data: {delta}\n\ndata: [DONE]\n\n"))
}

fn sse_truncated(text: &str) -> ResponseTemplate {
    let delta = json!({"choices": [{"delta": {"content": text}, "finish_reason": "length"}]});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("data: {delta}\n\ndata: [DONE]\n\n"))
}

fn user_text(r: &Request) -> String {
    let body: Value = serde_json::from_slice(&r.body).unwrap();
    body["messages"][1]["content"].as_str().unwrap().to_string()
}

fn items(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("item {i}")).collect()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn form_q(r: &Request) -> String {
    let body = std::str::from_utf8(&r.body).unwrap();
    let q = body.split('&').find_map(|kv| kv.strip_prefix("q=")).unwrap();
    let b = q.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                out.push(u8::from_str_radix(&q[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

#[tokio::test]
async fn mt_list_one_segment_per_item() {
    let server = MockServer::start().await;
    // Replies "T:<line>" per input line, in Google's per-sentence shape, HTML-escaped as sent.
    Mock::given(method("POST"))
        .respond_with(|r: &Request| {
            let out: String = form_q(r).split('\n').map(|l| format!("T:{l}\n")).collect();
            let out = out.trim_end_matches('\n').to_string();
            let sentences: Vec<Value> =
                out.split_inclusive('\n').map(|x| json!([x, x, null, null, 10])).collect();
            ResponseTemplate::new(200).set_body_json(json!([sentences, null, "en"]))
        })
        .mount(&server)
        .await;
    let engine = MtTranslator(GoogleFreeEngine {
        base_url: server.uri(),
        client: http_client(None).unwrap(),
        retry_delay: Duration::from_millis(10),
    });
    let out = engine.translate_list(s(&["a & b", "x < y", "plain"]), en(), zh()).await.unwrap();
    assert_eq!(out, s(&["T:a & b", "T:x < y", "T:plain"]));
}

#[tokio::test]
async fn llm_list_splits_markers() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(sse_text("@@P1@@\n你好\n\n@@P2@@\n世界")).mount(&server).await;
    let out = openai(&server.uri()).translate_list(s(&["hello", "world"]), en(), zh()).await.unwrap();
    assert_eq!(out, s(&["你好", "世界"]));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 1);
    assert_eq!(user_text(&reqs[0]), "@@P1@@\nhello\n\n@@P2@@\nworld");
}

#[tokio::test]
async fn list_marker_mismatch_falls_back() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|r: &Request| match user_text(r).as_str() {
            "a" => sse_text("甲"),
            "b" => sse_text("乙"),
            "c" => sse_text("丙"),
            _ => sse_text("@@P1@@\n甲\n\n@@P3@@\n丙"),
        })
        .mount(&server)
        .await;
    let out = openai(&server.uri()).translate_list(s(&["a", "b", "c"]), en(), zh()).await.unwrap();
    assert_eq!(out, s(&["甲", "乙", "丙"]));
    assert_eq!(server.received_requests().await.unwrap().len(), 4);
}

#[tokio::test]
async fn list_marker_reordered_falls_back() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|r: &Request| match user_text(r).as_str() {
            "a" => sse_text("甲"),
            "b" => sse_text("乙"),
            _ => sse_text("@@P2@@\n乙\n\n@@P1@@\n甲"),
        })
        .mount(&server)
        .await;
    let out = openai(&server.uri()).translate_list(s(&["a", "b"]), en(), zh()).await.unwrap();
    assert_eq!(out, s(&["甲", "乙"]));
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

#[tokio::test]
async fn list_fallback_over_40_items_is_refused() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(sse_text("no markers here")).mount(&server).await;
    let err = openai(&server.uri()).translate_list(items(41), en(), zh()).await.unwrap_err();
    assert_eq!(
        err,
        EngineError::Api(
            "Local".into(),
            "Couldn't keep the picture's paragraphs apart in the translation. Try again or use another engine.".into()
        )
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn list_truncated_is_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(sse_truncated("@@P1@@\n你")).mount(&server).await;
    let err = openai(&server.uri()).translate_list(s(&["hello"]), en(), zh()).await.unwrap_err();
    assert_eq!(err, EngineError::Api("Local".into(), "the translation was cut off".into()));
}

#[tokio::test]
async fn empty_list_makes_no_request() {
    let server = MockServer::start().await;
    let out = openai(&server.uri()).translate_list(vec![], en(), zh()).await.unwrap();
    assert!(out.is_empty());
    assert!(server.received_requests().await.unwrap().is_empty());
}
