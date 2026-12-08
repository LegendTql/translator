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
