use futures::StreamExt;
use translator_core::{
    http_client, Chunk, ClaudeEngine, EngineError, OpenAiEngine, SourceChoice, SourceLang,
    TargetLang, TranslateRequest, Translator,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn req(text: &str) -> TranslateRequest {
    TranslateRequest {
        text: text.into(),
        source: SourceChoice::Lang(SourceLang::parse("en").unwrap()),
        target: TargetLang::parse("zh-Hans").unwrap(),
    }
}

fn sse(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(body)
}

fn claude(base: &str, key: Option<&str>) -> ClaudeEngine {
    ClaudeEngine {
        base_url: base.into(),
        model: "claude-haiku-5-5".into(),
        api_key: key.map(Into::into),
        client: http_client(None).unwrap(),
    }
}

fn openai(base: &str, key: Option<&str>) -> OpenAiEngine {
    OpenAiEngine {
        name: "Local".into(),
        base_url: base.into(),
        model: "m1".into(),
        api_key: key.map(Into::into),
        client: http_client(None).unwrap(),
    }
}

async fn collect(t: &dyn Translator, text: &str) -> (Vec<Chunk>, Option<EngineError>) {
    let mut s = t.translate(req(text)).await.expect("stream");
    let mut chunks = vec![];
    let mut err = None;
    while let Some(item) = s.next().await {
        match item {
            Ok(c) => chunks.push(c),
            Err(e) => err = Some(e),
        }
    }
    (chunks, err)
}

fn t(s: &str) -> Chunk {
    Chunk::Text { text: s.into() }
}

const CLAUDE_OK: &str = concat!(
    "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\"}}\n\n",
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"你\"}}\n\n",
    "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"好\"}}\n\n",
    "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n",
    "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
);

#[tokio::test]
async fn claude_streams_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "k1"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(sse(CLAUDE_OK))
        .expect(1)
        .mount(&server)
        .await;
    let e = claude(&server.uri(), Some("k1"));
    assert!(e.needs_code_protection());
    assert_eq!(e.display_name(), "Claude");
    let (chunks, err) = collect(&e, "hello").await;
    assert_eq!(chunks, vec![t("你"), t("好")]);
    assert_eq!(err, None);
    let body: serde_json::Value =
        serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    assert_eq!(body["model"], "claude-haiku-5-5");
    assert_eq!(body["stream"], true);
    // Room for a full 20,000-char input: claude-haiku-5-5 allows 128K output; capped at 32000.
    assert_eq!(body["max_tokens"], 32000);
    assert!(body["system"].as_str().unwrap().contains("into Simplified Chinese"));
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(body["messages"][0]["content"], "hello");
}

#[tokio::test]
async fn claude_missing_key_makes_no_request() {
    let server = MockServer::start().await;
    let e = claude(&server.uri(), None);
    let r = e.translate(req("hi")).await;
    assert!(matches!(r, Err(EngineError::MissingKey(ref n)) if n == "Claude"));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn claude_401_is_invalid_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string("{}"))
        .mount(&server)
        .await;
    let r = claude(&server.uri(), Some("bad")).translate(req("hi")).await;
    assert!(matches!(r, Err(EngineError::InvalidKey(ref n)) if n == "Claude"));
}

#[tokio::test]
async fn claude_max_tokens_marks_truncated() {
    let server = MockServer::start().await;
    let body = concat!(
        "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"a\"}}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n\n",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    );
    Mock::given(method("POST")).respond_with(sse(body)).mount(&server).await;
    let (chunks, err) = collect(&claude(&server.uri(), Some("k")), "x").await;
    assert_eq!(chunks, vec![t("a"), Chunk::Truncated]);
    assert_eq!(err, None);
}

#[tokio::test]
async fn claude_error_event_is_api_error() {
    let server = MockServer::start().await;
    let body = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
    Mock::given(method("POST")).respond_with(sse(body)).mount(&server).await;
    let (_, err) = collect(&claude(&server.uri(), Some("k")), "x").await;
    assert_eq!(err, Some(EngineError::Api("Claude".into(), "Overloaded".into())));
}

const OPENAI_OK: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n",
    "data: {\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\n\n",
    "data: {\"choices\":[{\"delta\":{\"content\":\"好\"},\"finish_reason\":\"stop\"}]}\n\n",
    "data: [DONE]\n\n",
);

#[tokio::test]
async fn openai_streams_text_without_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/chat/completions")).respond_with(sse(OPENAI_OK)).mount(&server).await;
    let e = openai(&format!("{}/v1/", server.uri()), None);
    assert_eq!(e.display_name(), "Local");
    assert!(e.needs_code_protection());
    let (chunks, err) = collect(&e, "hello").await;
    assert_eq!(chunks, vec![t("你"), t("好")]);
    assert_eq!(err, None);
    let r = &server.received_requests().await.unwrap()[0];
    assert!(r.headers.get("authorization").is_none());
    let body: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(body["model"], "m1");
    assert_eq!(body["stream"], true);
    assert_eq!(body["temperature"], 0.2);
    // Reasoning models reject `max_tokens`; finish_reason "length" still flags truncation.
    assert!(body.get("max_tokens").is_none(), "{body}");
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["role"], "user");
    assert_eq!(body["messages"][1]["content"], "hello");
}

#[tokio::test]
async fn openai_sends_bearer_when_key_present() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer sk-1"))
        .respond_with(sse(OPENAI_OK))
        .expect(1)
        .mount(&server)
        .await;
    let (chunks, _) = collect(&openai(&server.uri(), Some("sk-1")), "x").await;
    assert_eq!(chunks.len(), 2);
}

#[tokio::test]
async fn openai_retries_without_temperature_when_rejected() {
    let server = MockServer::start().await;
    let rejected = r#"{"error":{"message":"Unsupported value: 'temperature' does not support 0.2 with this model. Only the default (1) value is supported."}}"#;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_string(rejected))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST")).respond_with(sse(OPENAI_OK)).mount(&server).await;
    let (chunks, err) = collect(&openai(&server.uri(), None), "x").await;
    assert_eq!((chunks, err), (vec![t("你"), t("好")], None));
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(reqs.len(), 2);
    let first: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let second: serde_json::Value = serde_json::from_slice(&reqs[1].body).unwrap();
    assert_eq!(first["temperature"], 0.2);
    assert!(second.get("temperature").is_none(), "{second}");
    assert_eq!(second["messages"], first["messages"]);
}

#[tokio::test]
async fn openai_other_400_is_not_retried() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_string(r#"{"error":{"message":"model not found"}}"#))
        .mount(&server)
        .await;
    let r = openai(&server.uri(), None).translate(req("x")).await;
    assert!(matches!(r, Err(EngineError::Api(ref n, ref m)) if n == "Local" && m == "model not found"));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn openai_length_marks_truncated() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"a\"},\"finish_reason\":\"length\"}]}\n\n",
        "data: [DONE]\n\n",
    );
    Mock::given(method("POST")).respond_with(sse(body)).mount(&server).await;
    let (chunks, err) = collect(&openai(&server.uri(), None), "x").await;
    assert_eq!(chunks, vec![t("a"), Chunk::Truncated]);
    assert_eq!(err, None);
}

#[tokio::test]
async fn stream_cut_without_stop_keeps_chunks_then_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse("event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"a\"}}\n\n"))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(sse("data: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n\n"))
        .mount(&server)
        .await;
    let (c, e) = collect(&claude(&server.uri(), Some("k")), "x").await;
    assert_eq!((c, e), (vec![t("a")], Some(EngineError::Interrupted("Claude".into()))));
    let (c, e) = collect(&openai(&server.uri(), None), "x").await;
    assert_eq!((c, e), (vec![t("b")], Some(EngineError::Interrupted("Local".into()))));
}

#[tokio::test]
async fn connection_refused_names_url() {
    let r = openai("http://127.0.0.1:9", None).translate(req("x")).await;
    assert!(matches!(r, Err(EngineError::Unreachable(ref u)) if u == "http://127.0.0.1:9"));
    let r = claude("http://127.0.0.1:9", Some("k")).translate(req("x")).await;
    assert!(matches!(r, Err(EngineError::Unreachable(ref u)) if u == "http://127.0.0.1:9"));
}

#[tokio::test]
#[ignore]
async fn smoke_claude() {
    let Ok(key) = std::env::var("ANTHROPIC_API_KEY") else {
        eprintln!("ANTHROPIC_API_KEY not set; skipping");
        return;
    };
    let e = claude("https://api.anthropic.com", Some(&key));
    let (chunks, err) = collect(&e, "Good morning").await;
    assert_eq!(err, None);
    assert!(!chunks.is_empty());
}

#[tokio::test]
#[ignore]
async fn smoke_openai() {
    let Ok(key) = std::env::var("OPENAI_API_KEY") else {
        eprintln!("OPENAI_API_KEY not set; skipping");
        return;
    };
    let e = OpenAiEngine {
        name: "OpenAI".into(),
        base_url: "https://api.openai.com/v1".into(),
        model: "gpt-4o-mini".into(),
        api_key: Some(key),
        client: http_client(None).unwrap(),
    };
    let (chunks, err) = collect(&e, "Good morning").await;
    assert_eq!(err, None);
    assert!(!chunks.is_empty());
}
