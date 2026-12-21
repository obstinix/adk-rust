//! HTTP plumbing shared by the REST model clients.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use futures::StreamExt;

use super::sse::SseDecoder;
use super::{LlmResponse, LlmResponseStream};
use crate::retry::RetryPolicy;
use crate::{Error, Result};

/// A credential that never appears in `Debug` output.
#[derive(Clone)]
pub(super) struct Secret(pub(super) String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// How long to wait for a connection, unless the caller brings a client.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest error body read.
const MAX_ERROR_BYTES: usize = 64 * 1024;

/// Sends requests to one provider and retries those that fail in passing.
#[derive(Debug)]
pub(super) struct Http {
    client: reqwest::Client,
    retry: RetryPolicy,
    /// Reads the provider's error format.
    api_error: fn(u16, &[u8]) -> Error,
}

impl Http {
    /// Uses the `given` client, or a new one with the `adkit` user agent and
    /// an optional whole-request timeout.
    pub(super) fn new(
        given: Option<reqwest::Client>,
        timeout: Option<Duration>,
        retry: Option<RetryPolicy>,
        api_error: fn(u16, &[u8]) -> Error,
    ) -> Result<Self> {
        let client = match given {
            Some(c) => c,
            None => {
                let mut b = reqwest::Client::builder()
                    .user_agent(concat!("adkit/", env!("CARGO_PKG_VERSION")))
                    .connect_timeout(CONNECT_TIMEOUT);
                if let Some(t) = timeout {
                    b = b.timeout(t);
                }
                b.build().map_err(|e| Error::Transport(Box::new(e)))?
            }
        };
        Ok(Http {
            client,
            retry: retry.unwrap_or_else(default_retry),
            api_error,
        })
    }

    pub(super) fn post(&self, url: String) -> reqwest::RequestBuilder {
        self.client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
    }

    /// Sends `request` until it succeeds, fails for good or runs out of
    /// attempts. Only the response head has arrived when this returns, so a
    /// response that has started to stream is never requested again.
    pub(super) async fn send(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let mut failed = 0;
        loop {
            let attempt = request.try_clone().ok_or_else(|| {
                Error::InvalidArgument("the request body cannot be sent twice".into())
            })?;
            let (error, asked) = match attempt.send().await {
                Ok(r) if r.status().is_success() => return Ok(r),
                Ok(r) => {
                    let status = r.status().as_u16();
                    let header = retry_after(r.headers());
                    let body = read_limited(r, MAX_ERROR_BYTES).await.unwrap_or_default();
                    let asked = header.or_else(|| retry_info(&body));
                    ((self.api_error)(status, &body), asked)
                }
                Err(e) => (transport(e), None),
            };
            failed += 1;
            // A provider that asks for a longer wait than the policy allows
            // would only refuse again: report the error now.
            let too_long = asked.is_some_and(|d| d > self.retry.longest_delay());
            if too_long || !self.retry.should_retry(&error, failed, Error::is_transient) {
                return Err(error);
            }
            let delay = asked.unwrap_or_else(|| self.retry.delay(failed));
            tracing::warn!(attempt = failed, ?delay, error = %error, "model request failed; retrying");
            futures_timer::Delay::new(delay).await;
        }
    }
}

fn default_retry() -> RetryPolicy {
    RetryPolicy::new()
        .max_attempts(3)
        .initial_delay(Duration::from_millis(500))
        .max_delay(Duration::from_secs(30))
        .jitter(0.25)
}

/// The wait asked for by `retry-after-ms` or by `retry-after` in seconds.
fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let number =
        |name: &str| -> Option<f64> { headers.get(name)?.to_str().ok()?.trim().parse().ok() };
    let seconds = number("retry-after-ms")
        .map(|ms| ms / 1000.0)
        .or_else(|| number("retry-after"))?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// The wait in the `google.rpc.RetryInfo` detail of a Google API error.
fn retry_info(body: &[u8]) -> Option<Duration> {
    let body: serde_json::Value = serde_json::from_slice(body).ok()?;
    let details = body.pointer("/error/details")?.as_array()?;
    let delay = details.iter().find_map(|d| d.get("retryDelay")?.as_str())?;
    Duration::try_from_secs_f64(delay.strip_suffix('s')?.parse().ok()?).ok()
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
