//! Shared engine contract: ids, requests, chunks, errors, HTTP helpers.

pub mod anthropic;
pub mod deepl;
pub mod google;
pub mod google_free;
pub mod mt;
pub mod openai;
pub mod prompt;
pub mod segments;
pub mod sse;
pub mod tokens;

use std::fmt;
use std::pin::Pin;
use std::str::FromStr;
use std::time::Duration;

use async_trait::async_trait;
use futures::Stream;
use serde::Serialize;

use crate::{SourceChoice, TargetLang};

pub use anthropic::ClaudeEngine;
pub use deepl::DeeplEngine;
pub use google::GoogleEngine;
pub use google_free::GoogleFreeEngine;
pub use mt::MtTranslator;
pub use openai::OpenAiEngine;
pub use prompt::system_prompt;
pub use sse::sse_events;

pub const MAX_INPUT_CHARS: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineId {
    Claude,
    DeepSeek,
    Google,
    GoogleFree,
    Deepl,
    OpenAi(String),
}

impl fmt::Display for EngineId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineId::Claude => write!(f, "claude"),
            EngineId::DeepSeek => write!(f, "deepseek"),
            EngineId::Google => write!(f, "google"),
            EngineId::GoogleFree => write!(f, "google-free"),
            EngineId::Deepl => write!(f, "deepl"),
            EngineId::OpenAi(id) => write!(f, "openai:{id}"),
        }
    }
}

impl FromStr for EngineId {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "claude" => Ok(EngineId::Claude),
            "deepseek" => Ok(EngineId::DeepSeek),
            "google" => Ok(EngineId::Google),
            "google-free" => Ok(EngineId::GoogleFree),
            "deepl" => Ok(EngineId::Deepl),
            _ => match s.strip_prefix("openai:") {
                Some(id) if !id.is_empty() => Ok(EngineId::OpenAi(id.to_string())),
                _ => Err(format!("unknown engine id: {s}")),
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct TranslateRequest {
    pub text: String,
    pub source: SourceChoice,
    pub target: TargetLang,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Chunk {
    Text { text: String },
    Truncated,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error, Serialize)]
pub enum EngineError {
    #[error("No API key set for {0} — open Settings")]
    MissingKey(String),
    #[error("Invalid API key for {0} — open Settings")]
    InvalidKey(String),
    #[error("{0} rate limit reached — try again shortly")]
    RateLimited(String),
    #[error("Can't reach {0} — is the server running?")]
    Unreachable(String),
    #[error("{0} did not respond in time")]
    Timeout(String),
    #[error("Text too long (max 20,000 characters)")]
    TooLong,
    #[error("{0} error: {1}")]
    Api(String, String),
    #[error("Connection to {0} was interrupted")]
    Interrupted(String),
    /// The service is blocking or rate-limiting us (free Google Translate).
    #[error("{0} is unavailable right now — try again later or switch engine (Ctrl+E)")]
    Unavailable(String),
}

pub type ChunkStream = Pin<Box<dyn Stream<Item = Result<Chunk, EngineError>> + Send>>;

#[async_trait]
pub trait Translator: Send + Sync {
    fn display_name(&self) -> String;
    /// True for LLM engines, which need code blocks swapped for placeholders.
    fn needs_code_protection(&self) -> bool;
    async fn translate(&self, req: TranslateRequest) -> Result<ChunkStream, EngineError>;
}

#[async_trait]
pub trait SegmentTranslator: Send + Sync {
    fn display_name(&self) -> String;
    /// Most segments the service accepts in one request.
    fn max_segments(&self) -> usize;
    /// Most bytes of segment HTML sent in one request (a lone larger segment goes alone).
    fn max_batch_bytes(&self) -> usize {
        100_000
    }
    async fn translate_html(
        &self,
        segments: Vec<String>,
        source: SourceChoice,
        target: TargetLang,
    ) -> Result<Vec<String>, EngineError>;
}

pub fn check_input(text: &str) -> Result<(), EngineError> {
    if text.chars().count() > MAX_INPUT_CHARS {
        Err(EngineError::TooLong)
    } else {
        Ok(())
    }
}

pub fn map_http_status(engine: &str, status: u16, body: &str) -> EngineError {
    match status {
        401 | 403 => EngineError::InvalidKey(engine.to_string()),
        429 => EngineError::RateLimited(engine.to_string()),
        _ => EngineError::Api(engine.to_string(), body_message(body)),
    }
}

fn body_message(body: &str) -> String {
    let from_json = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| {
        v.pointer("/error/message")
            .or_else(|| v.get("message"))
            .and_then(|m| m.as_str())
            .map(str::to_string)
    });
    let msg = from_json.unwrap_or_else(|| body.to_string());
    msg.trim().chars().take(200).collect()
}

pub fn map_reqwest_error(engine: &str, url: &str, e: &reqwest::Error) -> EngineError {
    if e.is_connect() {
        EngineError::Unreachable(url.to_string())
    } else if e.is_timeout() {
        EngineError::Timeout(engine.to_string())
    } else {
        EngineError::Interrupted(engine.to_string())
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(60))
        .build()
        .expect("reqwest client")
}
