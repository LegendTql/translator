use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures::{stream, StreamExt};
use tokio_util::sync::CancellationToken;
use translator_core::run::{run_translation, Update};
use translator_core::{
    Chunk, ChunkStream, EngineError, SourceChoice, SourceLang, TargetLang, TranslateRequest, Translator,
};

struct FakeEngine {
    protect: bool,
    script: Mutex<Vec<Result<Chunk, EngineError>>>,
    calls: Mutex<Vec<String>>,
    hang: bool,
}

impl FakeEngine {
    fn new(protect: bool, script: Vec<Result<Chunk, EngineError>>) -> Arc<Self> {
        Arc::new(Self { protect, script: Mutex::new(script), calls: Mutex::new(vec![]), hang: false })
    }
    fn hanging() -> Arc<Self> {
        Arc::new(Self { protect: false, script: Mutex::new(vec![]), calls: Mutex::new(vec![]), hang: true })
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl Translator for FakeEngine {
    fn display_name(&self) -> String {
        "Fake".into()
    }
    fn needs_code_protection(&self) -> bool {
        self.protect
    }
    async fn translate(&self, req: TranslateRequest) -> Result<ChunkStream, EngineError> {
        self.calls.lock().unwrap().push(req.text);
        if self.hang {
            std::future::pending::<()>().await;
        }
        let items = std::mem::take(&mut *self.script.lock().unwrap());
        Ok(Box::pin(stream::iter(items)))
    }
}

fn text(s: &str) -> Result<Chunk, EngineError> {
    Ok(Chunk::Text { text: s.into() })
}

fn req(text: &str) -> TranslateRequest {
    TranslateRequest {
        text: text.into(),
        source: SourceChoice::Lang(SourceLang::parse("en").unwrap()),
        target: TargetLang::parse("zh-Hans").unwrap(),
    }
}

async fn collect(engine: Arc<FakeEngine>, input: &str) -> Vec<Update> {
    run_translation(engine, req(input), CancellationToken::new()).collect().await
}

fn chunk(s: &str) -> Update {
    Update::Chunk { text: s.into() }
}

#[tokio::test]
async fn code_only_input_makes_no_call() {
    let e = FakeEngine::new(true, vec![]);
    let ups = collect(e.clone(), "```\nlet x = 1;\n```").await;
    assert_eq!(ups, vec![chunk("```\nlet x = 1;\n```"), Update::Done]);
    assert!(e.calls().is_empty());
}

#[tokio::test]
async fn restores_code_blocks_for_llm() {
    let e = FakeEngine::new(true, vec![text("你好\n\n@@CODE_"), text("BLOCK_1@@\n\n再见")]);
    let ups = collect(e.clone(), "hello\n\n```\ncode\n```\n\nbye").await;
    assert_eq!(e.calls(), vec!["hello\n\n@@CODE_BLOCK_1@@\n\nbye".to_string()]);
    let joined: String = ups
        .iter()
        .filter_map(|u| match u {
            Update::Chunk { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(joined, "你好\n\n```\ncode\n```\n\n再见");
    assert_eq!(ups.last(), Some(&Update::Done));
    assert!(!ups.contains(&chunk("")));
}

#[tokio::test]
async fn inline_code_change_emits_notice() {
    let e = FakeEngine::new(false, vec![text("使用 `foo_bar` 函数")]);
    let ups = collect(e, "use `fooBar` now").await;
    assert_eq!(ups.len(), 3);
    assert_eq!(ups[0], chunk("使用 `foo_bar` 函数"));
    assert!(matches!(&ups[1], Update::Notice { text } if text.contains("`fooBar`")));
    assert_eq!(ups[2], Update::Done);
}

#[tokio::test]
async fn error_after_chunks_keeps_chunks() {
    let err = EngineError::Interrupted("Fake".into());
    let e = FakeEngine::new(false, vec![text("part"), Err(err.clone())]);
    let ups = collect(e, "hello").await;
    assert_eq!(ups, vec![chunk("part"), Update::Error { message: err.to_string() }]);
}

#[tokio::test]
async fn too_long_errors_before_call() {
    let e = FakeEngine::new(false, vec![text("x")]);
    let ups = collect(e.clone(), &"a".repeat(20_001)).await;
    assert_eq!(ups, vec![Update::Error { message: EngineError::TooLong.to_string() }]);
    assert!(e.calls().is_empty());
}

#[tokio::test]
async fn truncated_is_forwarded_then_done() {
    let e = FakeEngine::new(false, vec![text("a"), Ok(Chunk::Truncated)]);
    let ups = collect(e, "hello").await;
    assert_eq!(ups, vec![chunk("a"), Update::Truncated, Update::Done]);
}

#[tokio::test]
async fn cancel_stops_without_done() {
    let e = FakeEngine::hanging();
    let cancel = CancellationToken::new();
    let mut s = Box::pin(run_translation(e, req("hello"), cancel.clone()));
    let c2 = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        c2.cancel();
    });
    let next = tokio::time::timeout(std::time::Duration::from_secs(2), s.next()).await.expect("prompt stop");
    assert_eq!(next, None);
}

#[tokio::test]
async fn cancel_mid_stream_emits_nothing_more() {
    let e = FakeEngine::new(false, vec![text("a"), text("b")]);
    let cancel = CancellationToken::new();
    let mut s = Box::pin(run_translation(e, req("hello"), cancel.clone()));
    assert_eq!(s.next().await, Some(chunk("a")));
    cancel.cancel();
    assert_eq!(s.next().await, None);
}

#[test]
fn update_wire_shape() {
    let j = |u: Update| serde_json::to_string(&u).unwrap();
    assert_eq!(j(chunk("hi")), r#"{"kind":"chunk","text":"hi"}"#);
    assert_eq!(j(Update::Truncated), r#"{"kind":"truncated"}"#);
    assert_eq!(j(Update::Notice { text: "n".into() }), r#"{"kind":"notice","text":"n"}"#);
    assert_eq!(j(Update::Done), r#"{"kind":"done"}"#);
    assert_eq!(j(Update::Error { message: "m".into() }), r#"{"kind":"error","message":"m"}"#);
}

const MOVED_INPUT: &str = "hi `x`\n\n```\ncode\n```";

#[tokio::test]
async fn cancel_before_tail_emits_nothing_more() {
    let e = FakeEngine::new(true, vec![text("你好 `y`")]);
    let cancel = CancellationToken::new();
    let mut s = Box::pin(run_translation(e, req(MOVED_INPUT), cancel.clone()));
    assert_eq!(s.next().await, Some(chunk("你好 `y`")));
    cancel.cancel();
    assert_eq!(s.next().await, None);
}

#[tokio::test]
async fn moved_block_notice_precedes_inline_code_notice() {
    let e = FakeEngine::new(true, vec![text("你好 `y`")]);
    let ups = collect(e, MOVED_INPUT).await;
    assert_eq!(ups.len(), 5, "{ups:?}");
    assert_eq!(ups[1], chunk("\n\n```\ncode\n```"));
    assert!(matches!(&ups[2], Update::Notice { text } if text.contains("code block")));
    assert!(matches!(&ups[3], Update::Notice { text } if text.contains("`x`")));
    assert_eq!(ups[4], Update::Done);
}

#[tokio::test]
async fn pre_cancelled_token_emits_nothing() {
    let e = FakeEngine::new(false, vec![text("a")]);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let ups: Vec<Update> = run_translation(e.clone(), req("hello"), cancel).collect().await;
    assert!(ups.is_empty());
    assert!(e.calls().is_empty());
}

#[tokio::test]
async fn cancel_during_tail_emits_nothing_more() {
    let e = FakeEngine::new(true, vec![text("你好 `y`")]);
    let cancel = CancellationToken::new();
    let mut s = Box::pin(run_translation(e, req(MOVED_INPUT), cancel.clone()));
    assert_eq!(s.next().await, Some(chunk("你好 `y`")));
    assert_eq!(s.next().await, Some(chunk("\n\n```\ncode\n```")));
    cancel.cancel();
    assert_eq!(s.next().await, None);
}

#[tokio::test]
async fn restores_math_for_llm() {
    let e = FakeEngine::new(true, vec![text("设 @@MA"), text("TH_1@@ 为正，价格 $5。")]);
    let ups = collect(e.clone(), "Let $x$ be positive, price $5.").await;
    assert_eq!(e.calls(), vec!["Let @@MATH_1@@ be positive, price $5.".to_string()]);
    let joined: String = ups
        .iter()
        .filter_map(|u| match u {
            Update::Chunk { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(joined, "设 $x$ 为正，价格 $5。");
    assert_eq!(ups.last(), Some(&Update::Done));
}

#[tokio::test]
async fn math_only_input_makes_no_call() {
    let e = FakeEngine::new(true, vec![]);
    let ups = collect(e.clone(), "$$\nE = mc^2\n$$").await;
    assert_eq!(ups, vec![chunk("$$\nE = mc^2\n$$"), Update::Done]);
    assert!(e.calls().is_empty());
}
