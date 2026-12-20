//! HTTP plumbing shared by the REST model clients.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use futures::StreamExt;

use super::sse::SseDecoder;
use super::{LlmResponse, LlmResponseStream};
use crate::{Error, Result};

/// A credential that never appears in `Debug` output.
#[derive(Clone)]
pub(super) struct Secret(pub(super) String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// The given client, or a new one with the `adkit` user agent and an
/// optional whole-request timeout.
pub(super) fn client(
    given: Option<reqwest::Client>,
    timeout: Option<Duration>,
) -> Result<reqwest::Client> {
    if let Some(c) = given {
        return Ok(c);
    }
    let mut b = reqwest::Client::builder().user_agent(concat!("adkit/", env!("CARGO_PKG_VERSION")));
    if let Some(t) = timeout {
        b = b.timeout(t);
    }
    b.build().map_err(|e| Error::Transport(Box::new(e)))
}

pub(super) fn transport(e: reqwest::Error) -> Error {
    Error::Transport(Box::new(e.without_url()))
}

/// Reads a whole body, failing if it exceeds `limit` bytes.
pub(super) async fn read_limited(response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(transport)?;
        if body.len() + chunk.len() > limit {
            return Err(Error::InvalidResponse(format!(
                "response body exceeds {limit} bytes"
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// The first 500 characters of an error body that is not the provider's
/// JSON error format.
pub(super) fn body_excerpt(body: &[u8]) -> String {
    let text: String = String::from_utf8_lossy(body).chars().take(500).collect();
    if text.is_empty() {
        "no error details".into()
    } else {
        text
    }
}

/// Turns the `data` payloads of a server-sent event stream into responses.
pub(super) trait StreamHandler: Send + 'static {
    /// Handles one event's data.
    fn event(&mut self, data: &str) -> Result<Vec<LlmResponse>>;
    /// Called once the body ends without error; returns the final responses.
    fn finish(self) -> Result<Vec<LlmResponse>>;
}

/// Sends the request when first polled, then decodes its SSE body with
/// `handler`. The first error ends the stream.
pub(super) fn sse_stream<F, H>(send: F, max_event_bytes: usize, mut handler: H) -> LlmResponseStream
where
    F: Future<Output = Result<reqwest::Response>> + Send + 'static,
    H: StreamHandler,
{
    async_stream::try_stream! {
        let response = send.await?;
        let mut body = response.bytes_stream();
        let mut decoder = SseDecoder::new(max_event_bytes);
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(transport)?;
            for data in decoder.push(&chunk)? {
                for r in handler.event(&data)? {
                    yield r;
                }
            }
        }
        if let Some(data) = decoder.finish()? {
            for r in handler.event(&data)? {
                yield r;
            }
        }
        for r in handler.finish()? {
            yield r;
        }
    }
    .boxed()
}
