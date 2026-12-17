//! Shared engine contract: ids, requests, chunks, errors, HTTP helpers.

pub mod anthropic;
pub mod deepl;
pub mod google;
pub mod google_free;
pub mod list;
pub mod mt;
pub mod openai;
pub mod prompt;
pub mod segments;
pub mod sse;
pub mod tokens;
pub mod vision;

use std::fmt;
use std::pin::Pin;
use std::str::FromStr;
use std::time::Duration;

use async_trait::async_trait;
use futures::Stream;
use serde::Serialize;

use crate::i18n::Msg;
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
                _ => Err(Msg::UnknownEngine.fill(&[("id", s)])),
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

/// Messages are in the interface language (see [`crate::i18n`]).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum EngineError {
    MissingKey(String),
    InvalidKey(String),
    RateLimited(String),
    /// Holds the engine's base URL; the wording depends on whether it is a local server.
    Unreachable(String),
    Timeout(String),
    TooLong,
    Api(String, String),
    Interrupted(String),
    /// The service is blocking or rate-limiting us (free Google Translate).
    Unavailable(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let engine = |m: Msg, name: &str| m.fill(&[("engine", name)]);
        let text = match self {
            EngineError::MissingKey(n) => engine(Msg::MissingKey, n),
            EngineError::InvalidKey(n) => engine(Msg::InvalidKey, n),
            EngineError::RateLimited(n) => engine(Msg::RateLimited, n),
            EngineError::Unreachable(url) => unreachable_message(url),
            EngineError::Timeout(n) => engine(Msg::Timeout, n),
            EngineError::TooLong => Msg::TooLong.text().into(),
            EngineError::Api(n, m) => Msg::ApiError.fill(&[("engine", n), ("message", m)]),
            EngineError::Interrupted(n) => engine(Msg::Interrupted, n),
            EngineError::Unavailable(n) => engine(Msg::Unavailable, n),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for EngineError {}

pub type ChunkStream = Pin<Box<dyn Stream<Item = Result<Chunk, EngineError>> + Send>>;

#[async_trait]
pub trait Translator: Send + Sync {
    fn display_name(&self) -> String;
    /// True for LLM engines, which need code blocks swapped for placeholders.
    fn needs_code_protection(&self) -> bool;
    async fn translate(&self, req: TranslateRequest) -> Result<ChunkStream, EngineError>;
    /// Translates independent paragraphs, returning one translation per item, in order.
    async fn translate_list(
        &self,
        items: Vec<String>,
        source: SourceChoice,
        target: TargetLang,
    ) -> Result<Vec<String>, EngineError> {
        list::via_markers(self, items, source, target).await
    }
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

pub(crate) fn body_message(body: &str) -> String {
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

/// "Can't reach" text for a base URL: a local server may simply not be running, while a
/// cloud service is usually blocked by the network or a missing proxy.
pub fn unreachable_message(url: &str) -> String {
    let m = if is_local_url(url) { Msg::UnreachableLocal } else { Msg::UnreachableCloud };
    m.fill(&[("url", url)])
}

/// True when the URL's host is `localhost`, a 127.0.0.0/8 address or `[::1]`.
pub fn is_local_url(url: &str) -> bool {
    let Some(host) = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)) else {
        return false;
    };
    // IPv6 hosts come in brackets; the URL parser has already lowercased names and normalised IPv4.
    match host.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => host == "localhost",
    }
}

/// The proxy URL with its password replaced by `***`, safe for errors and logs.
/// Works on raw text, so it also covers URLs that do not parse. Everything up to the last
/// `@` counts as userinfo, so a password with unencoded `/`, `?`, `#` or `@` is hidden too
/// (a path containing `@` is over-redacted, which is harmless for a proxy URL).
pub fn redact_proxy(url: &str) -> String {
    let start = url.find("://").map_or(0, |i| i + 3);
    let rest = &url[start..];
    let Some(at) = rest.rfind('@') else {
        return url.to_string();
    };
    match rest[..at].find(':') {
        Some(colon) => format!("{}***{}", &url[..start + colon + 1], &rest[at..]),
        None => url.to_string(),
    }
}

/// How a translation job reaches an engine's server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// A local server (see [`is_local_url`]): always direct, never through any proxy.
    Direct,
    /// The manual proxy from Settings › Network.
    Manual(String),
    /// The system proxy (Windows settings) and proxy environment variables. They are read when the
    /// client is built, so a client is built per job to follow a proxy tool switching them.
    System,
}

impl Route {
    /// Local servers are reached directly; anything else through the manual proxy if one is set,
    /// otherwise through the system proxy.
    pub fn for_engine(base_url: &str, proxy: Option<&str>) -> Route {
        match proxy {
            _ if is_local_url(base_url) => Route::Direct,
            Some(p) => Route::Manual(p.to_string()),
            None => Route::System,
        }
    }

    /// A new client for this route. Errors are user-facing and never contain the proxy password.
    pub fn client(&self) -> Result<reqwest::Client, String> {
        match self {
            Route::Direct => Ok(direct_client()),
            Route::Manual(p) => http_client(Some(p)),
            Route::System => http_client(None),
        }
    }
}

fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(60))
}

/// A client that uses no proxy at all (neither the system one nor the environment's), for local servers.
pub fn direct_client() -> reqwest::Client {
    client_builder().no_proxy().build().expect("HTTP client without a proxy")
}

/// The shared HTTP client. With `proxy` set, every request except to localhost goes through
/// it (this overrides the system proxy); with `None`, the system proxy (Windows settings) and proxy environment
/// variables apply. Errors are user-facing and never contain the proxy password.
pub fn http_client(proxy: Option<&str>) -> Result<reqwest::Client, String> {
    let mut builder = client_builder();
    if let Some(url) = proxy {
        // The URL is not echoed: when it does not parse, its password may not be found.
        let p = reqwest::Proxy::all(url).map_err(|_| Msg::ProxyNotUrl.text().to_string())?;
        // Local servers (e.g. Ollama) are always reached directly.
        builder = builder.proxy(p.no_proxy(reqwest::NoProxy::from_string("localhost,127.0.0.0/8,::1")));
    }
    builder.build().map_err(|e| {
        let msg = Msg::NetworkSetupFailed.fill(&[("error", &e.to_string())]);
        match proxy {
            Some(url) => msg.replace(url, &redact_proxy(url)),
            None => msg,
        }
    })
}
