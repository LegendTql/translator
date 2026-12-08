use eventsource_stream::{Event, EventStream, Eventsource};
use futures::{Stream, StreamExt};

use super::EngineError;

/// Server-sent events of a streaming response; transport errors become `Interrupted(engine)`.
pub fn sse_events(
    resp: reqwest::Response,
    engine: &str,
) -> impl Stream<Item = Result<Event, EngineError>> + Send {
    let engine = engine.to_string();
    let events: EventStream<_> = resp.bytes_stream().eventsource();
    events.map(move |r| r.map_err(|_| EngineError::Interrupted(engine.clone())))
}

/// What an LLM engine wants done with one SSE event's data.
pub(crate) enum Step {
    Emit(Vec<super::Chunk>),
    /// Emit these chunks, then end the stream cleanly.
    Finish(Vec<super::Chunk>),
    Fail(EngineError),
}

/// Turns a response's SSE events into chunks. `on_event` sees each event's data.
/// A stream that ends without `Step::Finish` yields `Err(Interrupted)` after its chunks.
pub(crate) fn chunk_stream(
    resp: reqwest::Response,
    engine: &str,
    on_event: impl FnMut(&str) -> Step + Send + 'static,
) -> super::ChunkStream {
    use std::collections::VecDeque;
    let name = engine.to_string();
    let events = Box::pin(sse_events(resp, engine));
    let state = (events, VecDeque::<Result<super::Chunk, EngineError>>::new(), false, on_event);
    Box::pin(futures::stream::unfold(state, move |(mut events, mut queue, mut finished, mut on_event)| {
        let name = name.clone();
        async move {
            loop {
                if let Some(item) = queue.pop_front() {
                    return Some((item, (events, queue, finished, on_event)));
                }
                if finished {
                    return None;
                }
                match events.next().await {
                    None => {
                        finished = true;
                        queue.push_back(Err(EngineError::Interrupted(name.clone())));
                    }
                    Some(Err(e)) => {
                        finished = true;
                        queue.push_back(Err(e));
                    }
                    Some(Ok(ev)) => match on_event(&ev.data) {
                        Step::Emit(chunks) => queue.extend(chunks.into_iter().map(Ok)),
                        Step::Finish(chunks) => {
                            finished = true;
                            queue.extend(chunks.into_iter().map(Ok));
                        }
                        Step::Fail(e) => {
                            finished = true;
                            queue.push_back(Err(e));
                        }
                    },
                }
            }
        }
    }))
}
