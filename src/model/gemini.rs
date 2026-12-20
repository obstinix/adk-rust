//! A [`Model`] for the Gemini Developer API (REST, API key).
//!
//! Uses `models/{model}:generateContent` and, for streaming,
//! `models/{model}:streamGenerateContent?alt=sse`. The API key is sent in the
//! `x-goog-api-key` header, never in the URL.
//!
//! Not yet supported: Vertex AI endpoints and OAuth, retries, context
//! caching, and streamed function-call arguments.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use futures::stream::{self, BoxStream, StreamExt};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::sse::{DEFAULT_MAX_EVENT_BYTES, SseDecoder};
use super::{
    FinishReason, LlmRequest, LlmResponse, LlmResponseStream, Model, StreamAggregator,
    UsageMetadata,
};
use crate::types::{Content, null_as_default};
use crate::{Error, Result};

const PROVIDER: &str = "gemini";
const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const DEFAULT_API_VERSION: &str = "v1beta";
/// Largest non-streaming response body accepted: 64 MiB.
const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

/// An API key that never appears in `Debug` output.
#[derive(Clone)]
struct ApiKey(String);

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

/// A Gemini model reached through the Gemini Developer API.
///
/// ```no_run
/// use adkit::model::{Gemini, LlmRequest, Model};
/// use adkit::types::Content;
/// use futures::StreamExt;
///
/// # async fn demo() -> adkit::Result<()> {
/// let model = Gemini::from_env("gemini-2.5-flash")?;
/// let mut responses = model.generate(LlmRequest::new([Content::user("Hi!")]));
/// while let Some(response) = responses.next().await {
///     println!("{}", response?.text_content());
/// }
/// # Ok(())
/// # }
/// ```
///
/// Cloning is cheap and shares the HTTP connection pool.
#[derive(Clone, Debug)]
pub struct Gemini {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    model: String,
    api_key: ApiKey,
    base_url: String,
    api_version: String,
    http: reqwest::Client,
    max_event_bytes: usize,
}

impl Gemini {
    /// A client for `model` (e.g. `"gemini-2.5-flash"`) using `api_key`.
    pub fn new(model: impl Into<String>, api_key: impl Into<String>) -> Result<Self> {
        GeminiBuilder::new(model).api_key(api_key).build()
    }

    /// A client for `model` reading the key from `GOOGLE_API_KEY` or, if that
    /// is unset or empty, `GEMINI_API_KEY`.
    pub fn from_env(model: impl Into<String>) -> Result<Self> {
        let key = ["GOOGLE_API_KEY", "GEMINI_API_KEY"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|v| !v.trim().is_empty())
            .ok_or_else(|| Error::Configuration("set GOOGLE_API_KEY or GEMINI_API_KEY".into()))?;
        Self::new(model, key)
    }

    /// A builder for more options (base URL, timeout, HTTP client).
    pub fn builder(model: impl Into<String>) -> GeminiBuilder {
        GeminiBuilder::new(model)
    }
}

/// Builds a [`Gemini`] client.
#[derive(Debug)]
pub struct GeminiBuilder {
    model: String,
    api_key: Option<ApiKey>,
    base_url: String,
    api_version: String,
    timeout: Option<Duration>,
    http: Option<reqwest::Client>,
    max_event_bytes: usize,
}

impl GeminiBuilder {
    fn new(model: impl Into<String>) -> Self {
        GeminiBuilder {
            model: model.into(),
            api_key: None,
            base_url: DEFAULT_BASE_URL.into(),
            api_version: DEFAULT_API_VERSION.into(),
            timeout: None,
            http: None,
            max_event_bytes: DEFAULT_MAX_EVENT_BYTES,
        }
    }

    /// Sets the API key.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(ApiKey(key.into()));
        self
    }

    /// Overrides `https://generativelanguage.googleapis.com` (e.g. for a proxy
    /// or a test server).
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// Overrides the API version path segment (default `v1beta`).
    pub fn api_version(mut self, version: impl Into<String>) -> Self {
        self.api_version = version.into();
        self
    }

    /// Sets a timeout for each whole request, including reading a stream.
    /// Ignored when [`http_client`](Self::http_client) is given.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Uses a preconfigured HTTP client (proxies, custom TLS, timeouts).
    pub fn http_client(mut self, client: reqwest::Client) -> Self {
        self.http = Some(client);
        self
    }

    /// Builds the client. Fails if the API key is missing or the model name
    /// is invalid.
    pub fn build(self) -> Result<Gemini> {
        let api_key = self
            .api_key
            .filter(|k| !k.0.trim().is_empty())
            .ok_or_else(|| Error::Configuration("Gemini API key is missing".into()))?;
        let model = normalize_model_name(&self.model)?;
        let http = match self.http {
            Some(c) => c,
            None => {
                let mut b = reqwest::Client::builder()
                    .user_agent(concat!("adkit/", env!("CARGO_PKG_VERSION")));
                if let Some(t) = self.timeout {
                    b = b.timeout(t);
                }
                b.build().map_err(|e| Error::Transport(Box::new(e)))?
            }
        };
        Ok(Gemini {
            inner: Arc::new(Inner {
                model,
                api_key,
                base_url: self.base_url.trim_end_matches('/').to_owned(),
                api_version: self.api_version.trim_matches('/').to_owned(),
                http,
                max_event_bytes: self.max_event_bytes,
            }),
        })
    }
}

/// Strips a `models/` prefix and checks the name is safe in a URL path.
fn normalize_model_name(name: &str) -> Result<String> {
    let name = name.trim();
    let name = name.strip_prefix("models/").unwrap_or(name);
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(name.to_owned())
    } else {
        Err(Error::InvalidArgument(format!(
            "invalid Gemini model name: {name:?}"
        )))
    }
}

impl Model for Gemini {
    fn name(&self) -> &str {
        &self.inner.model
    }

    fn generate(&self, req: LlmRequest) -> LlmResponseStream {
        let inner = self.inner.clone();
        if req.stream {
            stream_generate(inner, req)
        } else {
            stream::once(async move { inner.generate_once(req).await }).boxed()
        }
    }
}

impl Inner {
    async fn send(&self, req: &LlmRequest) -> Result<reqwest::Response> {
        let model = match &req.model {
            Some(m) => normalize_model_name(m)?,
            None => self.model.clone(),
        };
        let url = if req.stream {
            format!(
                "{}/{}/models/{model}:streamGenerateContent?alt=sse",
                self.base_url, self.api_version
            )
        } else {
            format!(
                "{}/{}/models/{model}:generateContent",
                self.base_url, self.api_version
            )
        };
        let body = serde_json::to_vec(&request_body(req)?)?;
        let response = self
            .http
            .post(url)
            .header("x-goog-api-key", &self.api_key.0)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
            .map_err(transport)?;
        if response.status().is_success() {
            Ok(response)
        } else {
            let status = response.status().as_u16();
            let body = read_limited(response, 64 * 1024).await.unwrap_or_default();
            Err(api_error(status, &body))
        }
    }

    async fn generate_once(&self, req: LlmRequest) -> Result<LlmResponse> {
        let response = self.send(&req).await?;
        let body = read_limited(response, MAX_BODY_BYTES).await?;
        let wire: WireResponse = serde_json::from_slice(&body)
            .map_err(|e| Error::InvalidResponse(format!("Gemini response: {e}")))?;
        let mut out = convert(wire);
        out.turn_complete = true;
        Ok(out)
    }
}

fn transport(e: reqwest::Error) -> Error {
    Error::Transport(Box::new(e.without_url()))
}

async fn read_limited(response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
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

fn api_error(status: u16, body: &[u8]) -> Error {
    #[derive(Deserialize)]
    struct Envelope {
        error: Detail,
    }
    #[derive(Deserialize)]
    struct Detail {
        #[serde(default)]
        message: String,
        #[serde(default)]
        status: Option<String>,
    }
    match serde_json::from_slice::<Envelope>(body) {
        Ok(env) => Error::Api {
            provider: PROVIDER,
            status,
            code: env.error.status,
            message: env.error.message,
        },
        Err(_) => {
            let text = String::from_utf8_lossy(body);
            let mut message: String = text.chars().take(500).collect();
            if message.is_empty() {
                message = "no error details".into();
            }
            Error::Api {
                provider: PROVIDER,
                status,
                code: None,
                message,
            }
        }
    }
}

/// The JSON body of a `generateContent` request.
fn request_body(req: &LlmRequest) -> Result<Value> {
    let mut body = Map::new();
    body.insert("contents".into(), serde_json::to_value(&req.contents)?);
    if let Some(si) = &req.system_instruction {
        body.insert("systemInstruction".into(), serde_json::to_value(si)?);
    }
    if !req.tools.is_empty() {
        body.insert(
            "tools".into(),
            json!([{ "functionDeclarations": req.tools }]),
        );
    }
    let config = serde_json::to_value(&req.config)?;
    if config.as_object().is_some_and(|o| !o.is_empty()) {
        body.insert("generationConfig".into(), config);
    }
    for (k, v) in &req.extra_body {
        body.insert(k.clone(), v.clone());
    }
    Ok(Value::Object(body))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireResponse {
    #[serde(default, deserialize_with = "null_as_default")]
    candidates: Vec<WireCandidate>,
    #[serde(default)]
    prompt_feedback: Option<WirePromptFeedback>,
    #[serde(default)]
    usage_metadata: Option<UsageMetadata>,
    #[serde(default)]
    model_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireCandidate {
    #[serde(default)]
    content: Option<Content>,
    #[serde(default)]
    finish_reason: Option<FinishReason>,
    #[serde(default)]
    finish_message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePromptFeedback {
    #[serde(default)]
    block_reason: Option<String>,
    #[serde(default)]
    block_reason_message: Option<String>,
}

/// Maps a Gemini response to an [`LlmResponse`], following ADK Go's
/// `Genai2LLMResponse`: the first candidate's content; or an error response
/// when the candidate has no content and did not stop normally, or when the
/// prompt was blocked.
fn convert(w: WireResponse) -> LlmResponse {
    let base = LlmResponse {
        usage_metadata: w.usage_metadata,
        model_version: w.model_version,
        ..Default::default()
    };
    if let Some(c) = w.candidates.into_iter().next() {
        let has_parts = c.content.as_ref().is_some_and(|ct| !ct.parts.is_empty());
        let stopped = c.finish_reason.as_ref().is_some_and(FinishReason::is_stop);
        if has_parts || stopped {
            return LlmResponse {
                content: c.content,
                finish_reason: c.finish_reason,
                ..base
            };
        }
        return LlmResponse {
            error_code: c.finish_reason.as_ref().map(|r| r.as_str().to_owned()),
            error_message: c.finish_message,
            finish_reason: c.finish_reason,
            ..base
        };
    }
    if let Some(pf) = w.prompt_feedback {
        return LlmResponse {
            error_code: pf.block_reason,
            error_message: pf.block_reason_message,
            ..base
        };
    }
    LlmResponse {
        content: Some(Content::new(crate::types::Role::Model, [])),
        ..base
    }
}

struct StreamState {
    inner: Arc<Inner>,
    req: LlmRequest,
    body: Option<BoxStream<'static, reqwest::Result<bytes::Bytes>>>,
    decoder: Option<SseDecoder>,
    aggregator: Option<StreamAggregator>,
    queue: VecDeque<Result<LlmResponse>>,
    done: bool,
}

fn stream_generate(inner: Arc<Inner>, req: LlmRequest) -> LlmResponseStream {
    let max = inner.max_event_bytes;
    let state = StreamState {
        inner,
        req,
        body: None,
        decoder: Some(SseDecoder::new(max)),
        aggregator: Some(StreamAggregator::new()),
        queue: VecDeque::new(),
        done: false,
    };
    stream::unfold(state, |mut st| async move {
        loop {
            if let Some(item) = st.queue.pop_front() {
                if item.is_err() {
                    st.done = true;
                    st.queue.clear();
                }
                return Some((item, st));
            }
            if st.done {
                return None;
            }
            let Some(body) = st.body.as_mut() else {
                match st.inner.send(&st.req).await {
                    Ok(response) => st.body = Some(response.bytes_stream().boxed()),
                    Err(e) => {
                        st.done = true;
                        return Some((Err(e), st));
                    }
                }
                continue;
            };
            match body.next().await {
                Some(Ok(chunk)) => {
                    let decoder = st
                        .decoder
                        .as_mut()
                        .expect("decoder present until stream end");
                    match decoder.push(&chunk) {
                        Ok(events) => {
                            for data in events {
                                let item = handle_event(
                                    &data,
                                    st.aggregator.as_mut().expect("aggregator present"),
                                );
                                st.queue.push_back(item);
                            }
                        }
                        Err(e) => st.queue.push_back(Err(e)),
                    }
                }
                Some(Err(e)) => st.queue.push_back(Err(transport(e))),
                None => {
                    st.done = true;
                    let decoder = st.decoder.take().expect("decoder present until stream end");
                    let mut aggregator = st.aggregator.take().expect("aggregator present");
                    match decoder.finish() {
                        Ok(Some(data)) => st.queue.push_back(handle_event(&data, &mut aggregator)),
                        Ok(None) => {}
                        Err(e) => st.queue.push_back(Err(e)),
                    }
                    if !st.queue.iter().any(Result::is_err) {
                        if let Some(done) = aggregator.finish() {
                            st.queue.push_back(Ok(done));
                        }
                    }
                    // `done` is set; the loop drains the queue and then ends.
                    if st.queue.is_empty() {
                        return None;
                    }
                }
            }
        }
    })
    .boxed()
}

fn handle_event(data: &str, aggregator: &mut StreamAggregator) -> Result<LlmResponse> {
    let value: Value = serde_json::from_str(data)
        .map_err(|e| Error::InvalidResponse(format!("Gemini stream event: {e}")))?;
    if value.get("error").is_some() {
        let status = value["error"]["code"]
            .as_u64()
            .and_then(|c| u16::try_from(c).ok())
            .unwrap_or(500);
        return Err(api_error(status, data.as_bytes()));
    }
    let wire: WireResponse = serde_json::from_value(value)
        .map_err(|e| Error::InvalidResponse(format!("Gemini stream event: {e}")))?;
    let turn_complete = wire
        .candidates
        .first()
        .is_some_and(|c| c.finish_reason.is_some());
    let mut response = convert(wire);
    response.turn_complete = turn_complete;
    Ok(aggregator.process(response))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FunctionDeclaration, GenerateConfig};

    #[test]
    fn model_names_are_validated() {
        assert_eq!(
            normalize_model_name("models/gemini-2.5-flash").unwrap(),
            "gemini-2.5-flash"
        );
        assert_eq!(
            normalize_model_name(" gemini-2.0-pro_x.1 ").unwrap(),
            "gemini-2.0-pro_x.1"
        );
        for bad in ["", "models/", "a/b", "x?alt=1", "../v1/x", "a b", "a#b"] {
            assert!(normalize_model_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn api_key_is_redacted_in_debug() {
        let g = Gemini::new("gemini-2.5-flash", "secret-key-123").unwrap();
        let dbg = format!("{g:?}");
        assert!(!dbg.contains("secret-key-123"), "{dbg}");
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn empty_key_is_rejected() {
        let err = Gemini::new("gemini-2.5-flash", "  ").unwrap_err();
        assert!(matches!(err, Error::Configuration(_)));
    }

    #[test]
    fn request_body_layout() {
        let req = LlmRequest::new([Content::user("hi")])
            .with_system_instruction("be brief")
            .with_tool(
                FunctionDeclaration::new("f", "does f").with_parameters(json!({"type": "object"})),
            )
            .with_config(GenerateConfig::default().temperature(0.2));
        let mut req = req;
        req.extra_body.insert("safetySettings".into(), json!([]));
        let body = request_body(&req).unwrap();
        assert_eq!(
            body,
            json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "systemInstruction": {"parts": [{"text": "be brief"}]},
                "tools": [{"functionDeclarations": [
                    {"name": "f", "description": "does f", "parametersJsonSchema": {"type": "object"}}
                ]}],
                "generationConfig": {"temperature": 0.2},
                "safetySettings": []
            })
        );
        let minimal = request_body(&LlmRequest::new([])).unwrap();
        assert_eq!(minimal, json!({"contents": []}));
    }

    fn wire(v: Value) -> WireResponse {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn convert_follows_adk_rules() {
        let ok = convert(wire(json!({
            "candidates": [{"content": {"role": "model", "parts": [{"text": "hi"}]}, "finishReason": "STOP"}],
            "usageMetadata": {"totalTokenCount": 3},
            "modelVersion": "gemini-x"
        })));
        assert_eq!(ok.text_content(), "hi");
        assert!(ok.error_code.is_none());
        assert_eq!(ok.usage_metadata.unwrap().total_token_count, Some(3));
        assert_eq!(ok.model_version.as_deref(), Some("gemini-x"));

        let stopped_empty = convert(wire(json!({"candidates": [{"finishReason": "STOP"}]})));
        assert!(stopped_empty.error_code.is_none());

        let safety = convert(wire(json!({
            "candidates": [{"finishReason": "SAFETY", "finishMessage": "blocked"}]
        })));
        assert_eq!(safety.error_code.as_deref(), Some("SAFETY"));
        assert_eq!(safety.error_message.as_deref(), Some("blocked"));

        let blocked = convert(wire(json!({
            "promptFeedback": {"blockReason": "PROHIBITED_CONTENT", "blockReasonMessage": "no"}
        })));
        assert_eq!(blocked.error_code.as_deref(), Some("PROHIBITED_CONTENT"));

        let empty = convert(wire(json!({})));
        assert_eq!(empty.content.unwrap().parts.len(), 0);
        assert!(empty.error_code.is_none());
    }

    #[test]
    fn api_error_parsing() {
        let e = api_error(
            400,
            br#"{"error":{"code":400,"message":"API key not valid","status":"INVALID_ARGUMENT"}}"#,
        );
        match e {
            Error::Api {
                status,
                code,
                message,
                ..
            } => {
                assert_eq!(status, 400);
                assert_eq!(code.as_deref(), Some("INVALID_ARGUMENT"));
                assert_eq!(message, "API key not valid");
            }
            other => panic!("{other:?}"),
        }
        let e = api_error(502, b"<html>bad gateway</html>");
        assert!(e.to_string().contains("bad gateway"), "{e}");
    }
}
