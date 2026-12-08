use std::time::Duration;

use futures::StreamExt;
use serde_json::{json, Value};
use translator_core::engine::tokens::tokenize;
use translator_core::{
    http_client, Chunk, EngineError, GoogleFreeEngine, MtTranslator, SegmentTranslator, SourceChoice,
    SourceLang, TargetLang, TranslateRequest, Translator,
};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const NAME: &str = "Google Translate (free)";

fn engine(base: &str) -> GoogleFreeEngine {
    GoogleFreeEngine { base_url: base.into(), client: http_client(None).unwrap(), retry_delay: Duration::from_millis(10) }
}

fn mt(base: &str) -> MtTranslator<GoogleFreeEngine> {
    MtTranslator(engine(base))
}

fn req(text: &str, source: SourceChoice, target: &str) -> TranslateRequest {
    TranslateRequest { text: text.into(), source, target: TargetLang::parse(target).unwrap() }
}

fn en() -> SourceChoice {
    SourceChoice::Lang(SourceLang::parse("en").unwrap())
}

fn zh_hans() -> TargetLang {
    TargetLang::parse("zh-Hans").unwrap()
}

async fn run(t: &dyn Translator, r: TranslateRequest) -> Result<String, EngineError> {
    let mut s = t.translate(r).await?;
    let mut out = vec![];
    while let Some(item) = s.next().await {
        out.push(item?);
    }
    match out.as_slice() {
        [Chunk::Text { text }] => Ok(text.clone()),
        other => panic!("expected one text chunk, got {other:?}"),
    }
}

/// Decodes an `application/x-www-form-urlencoded` value.
fn form_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

fn form_q(r: &Request) -> String {
    let body = std::str::from_utf8(&r.body).unwrap();
    let q = body.split('&').find_map(|kv| kv.strip_prefix("q=")).expect("q in form");
    form_decode(q)
}

/// Google's reply shape: one `[translated, original, …]` entry per sentence, here one per line.
fn gtx_reply(translated: &str) -> ResponseTemplate {
    let sentences: Vec<Value> =
        translated.split_inclusive('\n').map(|s| json!([s, s, null, null, 10])).collect();
    ResponseTemplate::new(200).set_body_json(json!([sentences, null, "en", null, null, null, 1.0, [], [["en"], null, [1.0], ["en"]]]))
}

/// Echoes the request's `q` back (with `f` applied), split into sentences like Google does.
fn echo(f: fn(&str) -> String) -> impl Fn(&Request) -> ResponseTemplate {
    move |r: &Request| gtx_reply(&f(&form_q(r)))
}

#[tokio::test]
async fn posts_gtx_form() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/translate_a/single"))
        .and(query_param("client", "gtx"))
        .and(query_param("dt", "t"))
        .and(query_param("sl", "en"))
        .and(query_param("tl", "zh-CN"))
        .respond_with(gtx_reply("修复 ⟦0⟧ ⟦1⟧重要⟦2⟧\n你好 & 世界"))
        .mount(&server)
        .await;
    let segs = vec![
        r#"Fix <span translate="no" data-k="0">x</span> <strong data-d="1">important</strong>"#.to_string(),
        "Hello &amp; world".to_string(),
    ];
    let out = engine(&server.uri()).translate_html(segs.clone(), en(), zh_hans()).await.unwrap();
    assert_eq!(
        out,
        vec![
            r#"修复 <span translate="no" data-k="0">x</span> <strong data-d="1">重要</strong>"#.to_string(),
            "你好 &amp; 世界".to_string(),
        ]
    );
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 1);
    let joined = format!("{}\n{}", tokenize(&segs[0]).text, tokenize(&segs[1]).text);
    assert_eq!(form_q(&reqs[0]), joined);
    let ct = reqs[0].headers.get("content-type").unwrap().to_str().unwrap();
    assert!(ct.starts_with("application/x-www-form-urlencoded"), "{ct}");
}

#[tokio::test]
async fn auto_source_sends_auto() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(query_param("sl", "auto"))
        .and(query_param("tl", "en"))
        .respond_with(gtx_reply("Hello"))
        .mount(&server)
        .await;
    let out = run(&mt(&server.uri()), req("你好", SourceChoice::Auto, "en-US")).await.unwrap();
    assert_eq!(out, "Hello");
}

#[tokio::test]
async fn sorry_page_is_unavailable() {
    let server = MockServer::start().await;
    let sorry = "<html><head><title>Sorry...</title></head><body>We're sorry... but your computer or network may be sending automated queries.</body></html>";
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string(sorry))
        .mount(&server)
        .await;
    let err = run(&mt(&server.uri()), req("Hello", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
    assert_eq!(
        err.to_string(),
        "Google Translate (free) is unavailable right now — try again later or switch engine (Ctrl+E)"
    );
}

#[tokio::test]
async fn http_429_retries_once_then_unavailable() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(429)).mount(&server).await;
    let err = run(&mt(&server.uri()), req("Hello", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn http_429_then_ok_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST")).respond_with(gtx_reply("你好")).mount(&server).await;
    let out = run(&mt(&server.uri()), req("Hello", en(), "zh-Hans")).await.unwrap();
    assert_eq!(out, "你好");
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn http_403_is_unavailable() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(403)).mount(&server).await;
    let err = run(&mt(&server.uri()), req("Hello", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

/// Like Google merging lines: a multi-line `q` comes back as one line; a single line is echoed
/// with `f` applied.
fn merge_lines(f: fn(&str) -> String) -> impl Fn(&Request) -> ResponseTemplate {
    move |r: &Request| {
        let q = form_q(r);
        gtx_reply(&if q.contains('\n') { q.replace('\n', " ") } else { f(&q) })
    }
}

#[tokio::test]
async fn line_count_mismatch_retries_small_group_per_segment() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(merge_lines(|q| format!("T:{q}"))).mount(&server).await;
    let out = run(&mt(&server.uri()), req("A\n\nB\n\nC\n", en(), "zh-Hans")).await.unwrap();
    assert_eq!(out, "T:A\n\nT:B\n\nT:C\n");
    let qs: Vec<String> = server.received_requests().await.unwrap().iter().map(form_q).collect();
    assert_eq!(qs, ["A\nB\nC", "A", "B", "C"]);
}

#[tokio::test]
async fn line_count_mismatch_on_large_group_is_unavailable_without_retries() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(gtx_reply("only one")).mount(&server).await;
    let md: String = (0..20).map(|i| format!("P{i}")).collect::<Vec<_>>().join("\n\n");
    let err = run(&mt(&server.uri()), req(&md, en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn line_count_mismatch_in_per_segment_retry_is_unavailable() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(gtx_reply("a\nb\nc")).mount(&server).await;
    let err = run(&mt(&server.uri()), req("A\n\nB\n", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
    // The group, then the first segment alone; the second is not tried.
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn line_count_mismatch_on_single_segment_is_unavailable_without_retry() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(gtx_reply("a\nb")).mount(&server).await;
    let err = run(&mt(&server.uri()), req("A", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn non_json_error_page_is_unavailable() {
    let server = MockServer::start().await;
    let page = "<html><body>Our systems have detected unusual traffic from your computer network.</body></html>";
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503).set_body_string(page))
        .mount(&server)
        .await;
    let err = run(&mt(&server.uri()), req("Hello", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Unavailable(NAME.into()));
}

#[tokio::test]
async fn json_error_body_is_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({"error": {"code": 500, "message": "Internal error"}})))
        .mount(&server)
        .await;
    let err = run(&mt(&server.uri()), req("Hello", en(), "zh-Hans")).await.err().unwrap();
    assert_eq!(err, EngineError::Api(NAME.into(), "HTTP 500".into()));
}

#[tokio::test]
async fn batches_by_char_budget() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(echo(str::to_string)).mount(&server).await;
    // 50 ASCII paragraphs of exactly 300 chars: 15 of them fill 4,500 bytes of HTML, and the
    // newlines joining them would push the request past 4,500 chars.
    let md: String = (0..50)
        .map(|i| format!("P{i:02} {}", "x".repeat(296)))
        .collect::<Vec<_>>()
        .join("\n\n");
    let out = run(&mt(&server.uri()), req(&md, en(), "zh-Hans")).await.unwrap();
    assert_eq!(out, md, "order or content changed");
    let reqs = server.received_requests().await.unwrap();
    assert!(reqs.len() >= 4, "{} requests", reqs.len());
    for r in &reqs {
        let q = form_q(r);
        assert!(q.chars().count() <= 4_500, "request of {} chars", q.chars().count());
    }
}

#[tokio::test]
async fn end_to_end_markdown() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(echo(|q| q.replace("Hello", "你好").replace("there", "那里")))
        .mount(&server)
        .await;
    let code = "```rust\nlet Hello = 1; // Hello\n```\n";
    let md = format!("# Hello `x`\n\n{code}\nHello **there**, see [docs](https://x.y/Hello).\nnext line\n");
    let out = run(&mt(&server.uri()), req(&md, en(), "zh-Hans")).await.unwrap();
    assert!(out.contains(code), "code block changed: {out}");
    assert_eq!(out, format!("# 你好 `x`\n\n{code}\n你好 **那里**, see [docs](https://x.y/Hello).\nnext line\n"));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 1);
    assert!(!form_q(&reqs[0]).contains("let Hello"));
}

#[test]
fn engine_limits() {
    let e = engine("http://unused");
    assert_eq!(e.display_name(), NAME);
    assert_eq!(e.max_segments(), 128);
    assert_eq!(e.max_batch_bytes(), 4_500);
}
