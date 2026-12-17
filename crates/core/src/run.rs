//! Orchestration of one translation request: input check, code and formula protection, streaming,
//! restoration and post-checks, reported as a stream of UI updates.

use std::sync::Arc;

use async_stream::stream;
use futures::{Stream, StreamExt};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::engine::{check_input, Chunk, TranslateRequest, Translator};
use crate::protect::{check_inline_code, is_only_placeholders, protect, StreamRestorer};

/// One event of a running translation (wire contract with the UI).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Update {
    Chunk { text: String },
    Truncated,
    Notice { text: String },
    Done,
    Error { message: String },
}

/// Runs a request to completion. Cancellation ends the stream without `Done` or `Error`.
pub fn run_translation(
    engine: Arc<dyn Translator>,
    req: TranslateRequest,
    cancel: CancellationToken,
) -> impl Stream<Item = Update> + Send {
    stream! {
        if cancel.is_cancelled() {
            return;
        }
        if let Err(e) = check_input(&req.text) {
            yield Update::Error { message: e.to_string() };
            return;
        }

        let input = req.text.clone();
        let mut restorer = None;
        let mut send = req;
        if engine.needs_code_protection() {
            let p = protect(&input);
            if is_only_placeholders(&p) {
                yield Update::Chunk { text: input };
                yield Update::Done;
                return;
            }
            send.text = p.text;
            restorer = Some(StreamRestorer::with_math(p.blocks, p.math));
        }

        let started = tokio::select! {
            biased;
            _ = cancel.cancelled() => return,
            r = engine.translate(send) => r,
        };
        let mut chunks = match started {
            Ok(s) => s,
            Err(e) => {
                yield Update::Error { message: e.to_string() };
                return;
            }
        };

        let mut full_output = String::new();
        loop {
            let next = tokio::select! {
                biased;
                _ = cancel.cancelled() => return,
                n = chunks.next() => n,
            };
            match next {
                None => break,
                Some(Err(e)) => {
                    yield Update::Error { message: e.to_string() };
                    return;
                }
                Some(Ok(Chunk::Truncated)) => yield Update::Truncated,
                Some(Ok(Chunk::Text { text })) => {
                    let out = match restorer.as_mut() {
                        Some(r) => r.push(&text),
                        None => text,
                    };
                    if !out.is_empty() {
                        full_output.push_str(&out);
                        yield Update::Chunk { text: out };
                    }
                }
            }
        }

        if cancel.is_cancelled() {
            return;
        }
        let mut notices = Vec::new();
        if let Some(r) = restorer {
            let (rest, moved) = r.finish();
            if !rest.is_empty() {
                full_output.push_str(&rest);
                yield Update::Chunk { text: rest };
            }
            notices.extend(moved);
        }
        notices.extend(check_inline_code(&input, &full_output));
        for text in notices {
            if cancel.is_cancelled() {
                return;
            }
            yield Update::Notice { text };
        }
        if cancel.is_cancelled() {
            return;
        }
        yield Update::Done;
    }
}
