//! Models behind OpenAI's APIs (feature `openai`).
//!
//! - [`OpenAiResponses`] calls OpenAI's own models through the Responses API.
//! - [`OpenAi`] calls the chat completions API that OpenAI shares with many
//!   other servers.
//!
//! # Chat completions
//!
//! [`OpenAi`] covers OpenAI and the many servers that copy its
//! `POST /chat/completions` API: Ollama, vLLM, LM Studio, llama.cpp,
//! OpenRouter, Groq, Together and others. Point [`OpenAiBuilder::base_url`] at
//! the server's `/v1` URL.
//!
//! Mapping from `adkit` requests:
//!
//! - The system instruction becomes a `system` message; function calls become
//!   `tool_calls`, and function responses become `tool` messages.
//! - Images, PDFs and WAV/MP3 audio in inline data are sent as data URLs or
//!   `input_audio`; other inline data is rejected.
//! - `temperature`, `top_p`, `max_output_tokens` (`max_completion_tokens`
//!   for OpenAI itself, `max_tokens` for other servers), `stop_sequences`, `seed` and the JSON response settings
//!   (`response_format`) map directly. `top_k` is sent as `top_k`, which
//!   OpenAI itself rejects but several local servers accept.
//! - `thinking_level` is sent as `reasoning_effort`. The other thinking
//!   settings have no common field and are rejected: set the server's own
//!   field in `extra_body`.
//! - Streaming asks for usage with `stream_options.include_usage`.
//! - `reasoning_content` in responses (DeepSeek, vLLM, Ollama) becomes thought
//!   parts.
//!
//! Requests that fail in passing are retried ([`OpenAiBuilder::retry`]).
//!
//! Not supported yet: audio output.

mod responses;

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::http::{Http, Secret, StreamHandler, body_excerpt, read_limited, sse_stream};
use super::sse::DEFAULT_MAX_EVENT_BYTES;
use super::{FinishReason, LlmRequest, LlmResponse, LlmResponseStream, Model, UsageMetadata};
use crate::retry::RetryPolicy;
use crate::types::{Content, FunctionCall, Part, PartData, Role};
use crate::{Error, Result};

pub use responses::OpenAiResponses;

const PROVIDER: &str = "openai";
const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
/// Largest non-streaming response body accepted: 64 MiB.
const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

/// A model reached through an OpenAI-compatible chat completions API.
///
/// ```no_run
/// use adkit::model::openai::OpenAi;
///
/// # fn demo() -> adkit::Result<()> {
/// // OpenAI, with OPENAI_API_KEY set:
/// let gpt = OpenAi::from_env("gpt-6-luna")?;
/// // A local Ollama server, which needs no key:
/// let local = OpenAi::builder("llama3.2")
///     .base_url("http://localhost:11434/v1")
///     .build()?;
/// # Ok(())
/// # }
/// ```
///
/// Cloning is cheap and shares the HTTP connection pool.
#[derive(Clone, Debug)]
pub struct OpenAi {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    model: String,
    api_key: Option<Secret>,
    base_url: String,
    headers: Vec<(String, Secret)>,
    http: Http,
    max_event_bytes: usize,
}

impl OpenAi {
    /// A client for `model` that reads the key from `OPENAI_API_KEY` and, if
    /// set, the base URL from `OPENAI_BASE_URL`.
    pub fn from_env(model: impl Into<String>) -> Result<Self> {
        Self::builder_from_env(model)?.build()
    }

    fn builder_from_env(model: impl Into<String>) -> Result<OpenAiBuilder> {
        let key = std::env::var("OPENAI_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| Error::Configuration("set OPENAI_API_KEY".into()))?;
        let mut b = Self::builder(model).api_key(key);
        if let Some(url) = std::env::var("OPENAI_BASE_URL")
            .ok()
            .filter(|u| !u.trim().is_empty())
        {
            b = b.base_url(url);
        }
        Ok(b)
    }

    /// A builder for a client for `model`.
    pub fn builder(model: impl Into<String>) -> OpenAiBuilder {
        OpenAiBuilder {
            model: model.into(),
            api_key: None,
            base_url: DEFAULT_BASE_URL.into(),
            headers: Vec::new(),
            timeout: None,
            http: None,
            retry: None,
        }
    }
}

/// Builds an [`OpenAi`] or [`OpenAiResponses`] client.
#[derive(Debug)]
pub struct OpenAiBuilder {
    model: String,
    api_key: Option<Secret>,
    base_url: String,
    headers: Vec<(String, Secret)>,
    timeout: Option<Duration>,
    http: Option<reqwest::Client>,
    retry: Option<RetryPolicy>,
}

impl OpenAiBuilder {
    /// Sets the API key, sent as `Authorization: Bearer <key>`. Local
    /// servers often need none.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(Secret(key.into()));
        self
    }

    /// Sets the API's base URL (default `https://api.openai.com/v1`).
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// Adds a header to every request (e.g. `OpenAI-Organization`). Values
    /// are redacted in `Debug` output.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), Secret(value.into())));
        self
    }

    /// Sets a timeout for each whole request, including reading a stream.
    /// Ignored when [`http_client`](Self::http_client) is given.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// When to send a failed request again. By default up to two retries,
    /// after about 0.5 s and 1 s, of errors that
    /// [may pass](Error::is_transient). A wait the server asks for
    /// (`retry-after`) is used instead, unless it is longer than the
    /// policy's [`max_delay`](RetryPolicy::max_delay). A response that has
    /// begun to arrive is never requested again.
    ///
    /// [`RetryPolicy::none`] turns retries off.
    pub fn retry(mut self, policy: RetryPolicy) -> Self {
        self.retry = Some(policy);
        self
    }

    /// Uses a preconfigured HTTP client.
    pub fn http_client(mut self, client: reqwest::Client) -> Self {
        self.http = Some(client);
        self
    }

    /// Builds a client for the chat completions API. Fails if the model name
    /// is empty.
    pub fn build(self) -> Result<OpenAi> {
        Ok(OpenAi {
            inner: self.build_inner()?,
        })
    }

    /// Builds a client for the Responses API. Fails if the model name is
    /// empty.
    pub fn build_responses(self) -> Result<OpenAiResponses> {
        Ok(OpenAiResponses {
            inner: self.build_inner()?,
        })
    }

    fn build_inner(self) -> Result<Arc<Inner>> {
        let model = self.model.trim().to_owned();
        if model.is_empty() {
            return Err(Error::InvalidArgument("the model name is empty".into()));
        }
        Ok(Arc::new(Inner {
            model,
            api_key: self.api_key.filter(|k| !k.0.trim().is_empty()),
            base_url: self.base_url.trim_end_matches('/').to_owned(),
            headers: self.headers,
            http: Http::new(self.http, self.timeout, self.retry, api_error)?,
            max_event_bytes: DEFAULT_MAX_EVENT_BYTES,
        }))
    }
}

impl Model for OpenAi {
    fn name(&self) -> &str {
        &self.inner.model
    }

    fn generate(&self, req: LlmRequest) -> LlmResponseStream {
        let inner = self.inner.clone();
        if req.stream {
            let max = inner.max_event_bytes;
            let send = async move { inner.send(&req).await };
            sse_stream(send, max, ChatStream::default())
        } else {
            stream::once(async move {
                let response = inner.send(&req).await?;
                let body = read_limited(response, MAX_BODY_BYTES).await?;
                let wire: WireCompletion = serde_json::from_slice(&body)
                    .map_err(|e| Error::InvalidResponse(format!("chat completion: {e}")))?;
                let choice = wire.choices.into_iter().next().unwrap_or_default();
                Ok(convert(Message {
                    content: choice.message.content.unwrap_or_default(),
                    reasoning: choice.message.reasoning_content.unwrap_or_default(),
                    refusal: choice.message.refusal,
                    calls: choice
                        .message
                        .tool_calls
                        .into_iter()
                        .map(|c| (c.id, c.function.name, c.function.arguments))
                        .collect(),
                    finish: choice.finish_reason,
                    usage: wire.usage,
                    model: wire.model,
                }))
            })
            .boxed()
        }
    }
}

impl Inner {
    /// OpenAI deprecated `max_tokens`, and its reasoning models reject it.
    /// Compatible servers often know only the old name.
    fn max_tokens_field(&self) -> &'static str {
        if self.base_url == DEFAULT_BASE_URL {
            "max_completion_tokens"
        } else {
            "max_tokens"
        }
    }

    async fn send(&self, req: &LlmRequest) -> Result<reqwest::Response> {
        let model = req.model.as_deref().unwrap_or(&self.model);
        let body = request_body(model, req, self.max_tokens_field())?;
        self.post("/chat/completions", &body).await
    }

    async fn post(&self, path: &str, body: &Value) -> Result<reqwest::Response> {
        let mut request = self
            .http
            .post(format!("{}{path}", self.base_url))
            .body(serde_json::to_vec(body)?);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(&key.0);
        }
        for (name, value) in &self.headers {
            request = request.header(name, &value.0);
        }
        self.http.send(request).await
    }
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
        code: Option<Value>,
        #[serde(default, rename = "type")]
        kind: Option<String>,
    }
    match serde_json::from_slice::<Envelope>(body) {
        Ok(env) => Error::Api {
            provider: PROVIDER,
            status,
            code: match env.error.code {
                Some(Value::String(s)) => Some(s),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => env.error.kind,
            },
            message: env.error.message,
        },
        Err(_) => Error::Api {
            provider: PROVIDER,
            status,
            code: None,
            message: body_excerpt(body),
        },
    }
}

/// The JSON body of a chat completions request.
fn request_body(model: &str, req: &LlmRequest, max_tokens_field: &str) -> Result<Value> {
    let mut messages = Vec::new();
    if let Some(si) = &req.system_instruction {
        let text = si.text();
        if !text.is_empty() {
            messages.push(json!({"role": "system", "content": text}));
        }
    }
    for content in &req.contents {
        match content.role {
            Some(Role::Model) => messages.push(assistant_message(content)),
            _ => user_messages(content, &mut messages)?,
        }
    }

    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("messages".into(), Value::Array(messages));
    if !req.tools.is_empty() {
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({"type": "function", "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.parameters_json_schema.clone()
                        .unwrap_or_else(|| json!({"type": "object", "properties": {}})),
                }})
            })
            .collect();
        body.insert("tools".into(), Value::Array(tools));
    }
    let c = &req.config;
    let mut put = |k: &str, v: Value| {
        body.insert(k.into(), v);
    };
    if let Some(t) = c.temperature {
        put("temperature", json!(t));
    }
    if let Some(p) = c.top_p {
        put("top_p", json!(p));
    }
    if let Some(k) = c.top_k {
        put("top_k", json!(k));
    }
    if let Some(n) = c.max_output_tokens {
        put(max_tokens_field, json!(n));
    }
    if !c.stop_sequences.is_empty() {
        put("stop", json!(c.stop_sequences));
    }
    if let Some(s) = c.seed {
        put("seed", json!(s));
    }
    if let Some(schema) = &c.response_json_schema {
        put(
            "response_format",
            json!({"type": "json_schema", "json_schema": {"name": "response", "schema": schema}}),
        );
    } else if c.response_mime_type.as_deref() == Some("application/json") {
        put("response_format", json!({"type": "json_object"}));
    }
    if let Some(thinking) = &c.thinking_config {
        if thinking.thinking_budget.is_some() || thinking.include_thoughts == Some(true) {
            return Err(Error::InvalidArgument(
                "chat completions have no common field for a thinking budget or for thoughts; set the server's own in extra_body".into(),
            ));
        }
        if let Some(level) = &thinking.thinking_level {
            put("reasoning_effort", json!(level.to_ascii_lowercase()));
        }
    }
    if req.stream {
        put("stream", json!(true));
        put("stream_options", json!({"include_usage": true}));
    }
    for (k, v) in &req.extra_body {
        body.insert(k.clone(), v.clone());
    }
    Ok(Value::Object(body))
}

/// The id sent for a function call or response: the provider's id, or the
/// function name when the history has none.
fn call_id(id: Option<&String>, name: &str) -> String {
    id.cloned().unwrap_or_else(|| name.to_owned())
}

fn assistant_message(content: &Content) -> Value {
    let mut text = String::new();
    let mut calls = Vec::new();
    for part in content.parts.iter().filter(|p| !p.thought) {
        match &part.data {
            PartData::Text(t) => text.push_str(t),
            PartData::FunctionCall(fc) => calls.push(json!({
                "id": call_id(fc.id.as_ref(), &fc.name),
                "type": "function",
                "function": {"name": fc.name, "arguments": Value::Object(fc.args.clone()).to_string()},
            })),
            _ => {}
        }
    }
    let mut msg = json!({"role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text) }});
    if !calls.is_empty() {
        msg["tool_calls"] = Value::Array(calls);
    }
    msg
}

/// A user content's function responses become `tool` messages, followed by
/// one `user` message with its other parts.
fn user_messages(content: &Content, out: &mut Vec<Value>) -> Result<()> {
    let mut parts = Vec::new();
    for part in content.parts.iter().filter(|p| !p.thought) {
        match &part.data {
            PartData::FunctionResponse(fr) => out.push(json!({
                "role": "tool",
                "tool_call_id": call_id(fr.id.as_ref(), &fr.name),
                "content": Value::Object(fr.response.clone()).to_string(),
            })),
            PartData::Text(t) => parts.push(json!({"type": "text", "text": t})),
            PartData::InlineData(blob) => parts.push(inline_part(&blob.mime_type, &blob.data)?),
            PartData::FileData(file) => {
                let image = file
                    .mime_type
                    .as_deref()
                    .is_none_or(|m| m.starts_with("image/"));
                if !image {
                    return Err(Error::InvalidArgument(format!(
                        "OpenAI-compatible APIs accept file URLs only for images, not {:?}",
                        file.mime_type
                    )));
                }
                parts.push(json!({"type": "image_url", "image_url": {"url": file.file_uri}}));
            }
            other => {
                return Err(Error::InvalidArgument(format!(
                    "OpenAI-compatible APIs cannot take this part: {other:?}"
                )));
            }
        }
    }
    if parts.is_empty() {
        return Ok(());
    }
    let all_text = parts.iter().all(|p| p["type"] == "text");
    let content = if all_text {
        json!(
            parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<String>()
        )
    } else {
        Value::Array(parts)
    };
    out.push(json!({"role": "user", "content": content}));
    Ok(())
}

fn inline_part(mime: &str, data: &[u8]) -> Result<Value> {
    let b64 = STANDARD.encode(data);
    Ok(match mime {
        m if m.starts_with("image/") => {
            json!({"type": "image_url", "image_url": {"url": format!("data:{m};base64,{b64}")}})
        }
        "application/pdf" => json!({"type": "file", "file": {
            "filename": "document.pdf",
            "file_data": format!("data:application/pdf;base64,{b64}"),
        }}),
        "audio/wav" | "audio/x-wav" => {
            json!({"type": "input_audio", "input_audio": {"data": b64, "format": "wav"}})
        }
        "audio/mpeg" | "audio/mp3" => {
            json!({"type": "input_audio", "input_audio": {"data": b64, "format": "mp3"}})
        }
        other => {
            return Err(Error::InvalidArgument(format!(
                "OpenAI-compatible APIs cannot take inline data of type {other:?}"
            )));
        }
    })
}

#[derive(Deserialize, Default)]
struct WireCompletion {
    #[serde(default)]
    choices: Vec<WireChoice>,
    #[serde(default)]
    usage: Option<WireUsage>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize, Default)]
struct WireChoice {
    #[serde(default)]
    message: WireMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct WireMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
    #[serde(default)]
    refusal: Option<String>,
    #[serde(default, deserialize_with = "crate::types::null_as_default")]
    tool_calls: Vec<WireToolCall>,
}

#[derive(Deserialize)]
struct WireToolCall {
    #[serde(default)]
    id: Option<String>,
    function: WireFunction,
}

#[derive(Deserialize, Default)]
struct WireFunction {
    #[serde(default)]
    name: String,
    #[serde(default)]
    arguments: String,
}

#[derive(Deserialize, Clone, Default)]
struct WireUsage {
    #[serde(default)]
    prompt_tokens: Option<u32>,
    #[serde(default)]
    completion_tokens: Option<u32>,
    #[serde(default)]
    total_tokens: Option<u32>,
    #[serde(default)]
    prompt_tokens_details: Option<WireDetails>,
    #[serde(default)]
    completion_tokens_details: Option<WireDetails>,
}

#[derive(Deserialize, Clone, Default)]
struct WireDetails {
    #[serde(default)]
    cached_tokens: Option<u32>,
    #[serde(default)]
    reasoning_tokens: Option<u32>,
}

impl From<WireUsage> for UsageMetadata {
    fn from(u: WireUsage) -> Self {
        let reasoning = u
            .completion_tokens_details
            .and_then(|d| d.reasoning_tokens)
            .filter(|n| *n > 0);
        UsageMetadata {
            prompt_token_count: u.prompt_tokens,
            candidates_token_count: u
                .completion_tokens
                .map(|c| c.saturating_sub(reasoning.unwrap_or(0))),
            thoughts_token_count: reasoning,
            cached_content_token_count: u.prompt_tokens_details.and_then(|d| d.cached_tokens),
            total_token_count: u.total_tokens,
        }
    }
}

/// A complete assistant message, from a response or assembled from a
/// stream.
struct Message {
    content: String,
    reasoning: String,
    refusal: Option<String>,
    calls: Vec<(Option<String>, String, String)>,
    finish: Option<String>,
    usage: Option<WireUsage>,
    model: Option<String>,
}

fn finish_reason(raw: &str) -> FinishReason {
    FinishReason::new(match raw {
        "stop" | "tool_calls" | "function_call" => FinishReason::STOP,
        "length" => FinishReason::MAX_TOKENS,
        "content_filter" => FinishReason::SAFETY,
        other => return FinishReason::new(other.to_ascii_uppercase()),
    })
}

/// Maps a complete message to the final [`LlmResponse`], following the same
/// rules as the Gemini client: content when there is any or the model
/// stopped normally, otherwise an error response.
fn convert(m: Message) -> LlmResponse {
    let finish = m.finish.as_deref().map(finish_reason);
    let mut out = LlmResponse {
        turn_complete: true,
        usage_metadata: m.usage.map(Into::into),
        model_version: m.model,
        finish_reason: finish.clone(),
        ..Default::default()
    };
    if let Some(refusal) = m.refusal.filter(|r| !r.is_empty()) {
        out.error_code = Some(FinishReason::SAFETY.into());
        out.error_message = Some(refusal);
        return out;
    }
    let mut parts = Vec::new();
    if !m.reasoning.is_empty() {
        let mut p = Part::text(m.reasoning);
        p.thought = true;
        parts.push(p);
    }
    if !m.content.is_empty() {
        parts.push(Part::text(m.content));
    }
    for (id, name, arguments) in m.calls {
        let args = if arguments.trim().is_empty() {
            Map::new()
        } else {
            match serde_json::from_str::<Value>(&arguments) {
                Ok(Value::Object(o)) => o,
                _ => {
                    out.error_code = Some(FinishReason::MALFORMED_FUNCTION_CALL.into());
                    out.error_message = Some(format!(
                        "the model's arguments for {name:?} are not a JSON object: {arguments}"
                    ));
                    return out;
                }
            }
        };
        let mut call = FunctionCall::new(name, args);
        call.id = id;
        parts.push(Part::function_call(call));
    }
    let stopped = finish.as_ref().is_none_or(FinishReason::is_stop);
    if parts.is_empty() && !stopped {
        out.error_code = finish.map(|f| f.as_str().to_owned());
        return out;
    }
    out.content = Some(Content::new(Role::Model, parts));
    out
}

/// Assembles a streamed completion, yielding text and reasoning fragments
/// as partial responses.
#[derive(Default)]
struct ChatStream {
    content: String,
    reasoning: String,
    refusal: String,
    /// Tool calls by stream index: id, name, argument text.
    calls: Vec<(Option<String>, String, String)>,
    finish: Option<String>,
    usage: Option<WireUsage>,
    model: Option<String>,
    done: bool,
}

#[derive(Deserialize)]
struct WireChunk {
    #[serde(default)]
    choices: Vec<WireChunkChoice>,
    #[serde(default)]
    usage: Option<WireUsage>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Deserialize)]
struct WireChunkChoice {
    #[serde(default)]
    delta: WireDelta,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct WireDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
    #[serde(default)]
    refusal: Option<String>,
    #[serde(default, deserialize_with = "crate::types::null_as_default")]
    tool_calls: Vec<WireToolCallDelta>,
}

#[derive(Deserialize)]
struct WireToolCallDelta {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<WireFunctionDelta>,
}

#[derive(Deserialize)]
struct WireFunctionDelta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

fn partial(text: String, thought: bool) -> LlmResponse {
    let mut part = Part::text(text);
    part.thought = thought;
    LlmResponse {
        content: Some(Content::new(Role::Model, [part])),
        partial: true,
        ..Default::default()
    }
}

/// The most tool calls accepted in one streamed message.
const MAX_STREAMED_CALLS: usize = 128;

impl StreamHandler for ChatStream {
    fn event(&mut self, data: &str) -> Result<Vec<LlmResponse>> {
        if data.trim() == "[DONE]" {
            self.done = true;
            return Ok(Vec::new());
        }
        let value: Value = serde_json::from_str(data)
            .map_err(|e| Error::InvalidResponse(format!("chat completion chunk: {e}")))?;
        if value.get("error").is_some() {
            let status = value["error"]["code"]
                .as_u64()
                .and_then(|c| u16::try_from(c).ok())
                .unwrap_or(500);
            return Err(api_error(status, data.as_bytes()));
        }
        let chunk: WireChunk = serde_json::from_value(value)
            .map_err(|e| Error::InvalidResponse(format!("chat completion chunk: {e}")))?;
        if chunk.model.is_some() {
            self.model = chunk.model;
        }
        if chunk.usage.is_some() {
            self.usage = chunk.usage;
        }
        let mut out = Vec::new();
        let Some(choice) = chunk.choices.into_iter().next() else {
            return Ok(out);
        };
        let d = choice.delta;
        if let Some(r) = d.reasoning_content.filter(|r| !r.is_empty()) {
            self.reasoning.push_str(&r);
            out.push(partial(r, true));
        }
        if let Some(t) = d.content.filter(|t| !t.is_empty()) {
            self.content.push_str(&t);
            out.push(partial(t, false));
        }
        if let Some(r) = d.refusal {
            self.refusal.push_str(&r);
        }
        for call in d.tool_calls {
            if call.index >= MAX_STREAMED_CALLS {
                return Err(Error::InvalidResponse(format!(
                    "more than {MAX_STREAMED_CALLS} streamed tool calls"
                )));
            }
            if self.calls.len() <= call.index {
                self.calls
                    .resize(call.index + 1, (None, String::new(), String::new()));
            }
            let slot = &mut self.calls[call.index];
            if call.id.is_some() {
                slot.0 = call.id;
            }
            if let Some(f) = call.function {
                if let Some(n) = f.name {
                    slot.1.push_str(&n);
                }
                if let Some(a) = f.arguments {
                    slot.2.push_str(&a);
                }
            }
        }
        if choice.finish_reason.is_some() {
            self.finish = choice.finish_reason;
        }
        Ok(out)
    }

    fn finish(self) -> Result<Vec<LlmResponse>> {
        let started = self.done
            || self.finish.is_some()
            || !self.content.is_empty()
            || !self.calls.is_empty()
            || self.usage.is_some();
        if !started {
            return Err(Error::InvalidResponse(
                "the chat completion stream ended without a message".into(),
            ));
        }
        Ok(vec![convert(Message {
            content: self.content,
            reasoning: self.reasoning,
            refusal: Some(self.refusal),
            calls: self.calls.into_iter().filter(|c| !c.1.is_empty()).collect(),
            finish: self.finish,
            usage: self.usage,
            model: self.model,
        })])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FunctionDeclaration, GenerateConfig};
    use crate::types::FunctionResponse;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn request_body_maps_history_and_settings() {
        let mut req = LlmRequest::new([
            Content::user("weather?"),
            Content::new(
                Role::Model,
                [Part::function_call(
                    FunctionCall::new("get_weather", obj(json!({"city": "Oslo"}))).with_id("c1"),
                )],
            ),
            Content::new(
                Role::User,
                [Part::function_response(
                    FunctionResponse::new("get_weather", obj(json!({"temp": 3}))).with_id("c1"),
                )],
            ),
        ])
        .with_system_instruction("be brief")
        .with_tool(FunctionDeclaration::new("get_weather", "weather"))
        .with_config(
            GenerateConfig::default()
                .temperature(0.5)
                .max_output_tokens(64),
        );
        req.config.response_json_schema = Some(json!({"type": "object"}));
        req.extra_body.insert("user".into(), json!("u1"));
        let body = request_body("gpt-x", &req, "max_tokens").unwrap();
        assert_eq!(
            body,
            json!({
                "model": "gpt-x",
                "messages": [
                    {"role": "system", "content": "be brief"},
                    {"role": "user", "content": "weather?"},
                    {"role": "assistant", "content": null, "tool_calls": [{
                        "id": "c1", "type": "function",
                        "function": {"name": "get_weather", "arguments": "{\"city\":\"Oslo\"}"}
                    }]},
                    {"role": "tool", "tool_call_id": "c1", "content": "{\"temp\":3}"}
                ],
                "tools": [{"type": "function", "function": {
                    "name": "get_weather", "description": "weather",
                    "parameters": {"type": "object", "properties": {}}
                }}],
                "temperature": 0.5,
                "max_tokens": 64,
                "response_format": {"type": "json_schema", "json_schema": {"name": "response", "schema": {"type": "object"}}},
                "user": "u1"
            })
        );
    }

    #[test]
    fn openai_gets_the_current_name_of_the_token_limit() {
        let field = |url: &str| {
            let model = OpenAi::builder("m").base_url(url).build().unwrap();
            model.inner.max_tokens_field()
        };
        assert_eq!(field("https://api.openai.com/v1/"), "max_completion_tokens");
        assert_eq!(field("http://localhost:11434/v1"), "max_tokens");
        let mut req = LlmRequest::new([Content::user("hi")]);
        req.config.max_output_tokens = Some(9);
        let body = request_body("m", &req, "max_completion_tokens").unwrap();
        assert_eq!(body["max_completion_tokens"], 9);
        assert_eq!(body.get("max_tokens"), None);
    }

    #[test]
    fn images_become_data_urls_and_unknown_media_fails() {
        let req = LlmRequest::new([Content::new(
            Role::User,
            [
                Part::text("what is this?"),
                Part::inline_data("image/png", vec![1, 2, 3]),
            ],
        )]);
        let body = request_body("m", &req, "max_tokens").unwrap();
        assert_eq!(
            body["messages"][0]["content"],
            json!([
                {"type": "text", "text": "what is this?"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AQID"}}
            ])
        );
        let bad = LlmRequest::new([Content::new(
            Role::User,
            [Part::inline_data("application/zip", vec![0])],
        )]);
        assert!(matches!(
            request_body("m", &bad, "max_tokens"),
            Err(Error::InvalidArgument(_))
        ));
    }

    #[test]
    fn convert_maps_calls_usage_and_errors() {
        let ok = convert(Message {
            content: "hi".into(),
            reasoning: "hmm".into(),
            refusal: None,
            calls: vec![(Some("c1".into()), "f".into(), "{\"a\":1}".into())],
            finish: Some("tool_calls".into()),
            usage: Some(WireUsage {
                prompt_tokens: Some(10),
                completion_tokens: Some(7),
                total_tokens: Some(17),
                prompt_tokens_details: Some(WireDetails {
                    cached_tokens: Some(4),
                    reasoning_tokens: None,
                }),
                completion_tokens_details: Some(WireDetails {
                    cached_tokens: None,
                    reasoning_tokens: Some(2),
                }),
            }),
            model: Some("gpt-x-1".into()),
        });
        let content = ok.content.unwrap();
        assert!(content.parts[0].thought);
        assert_eq!(content.text(), "hi");
        let call = content.function_calls().next().unwrap();
        assert_eq!(
            (call.id.as_deref(), call.args["a"].clone()),
            (Some("c1"), json!(1))
        );
        assert!(ok.finish_reason.unwrap().is_stop());
        let usage = ok.usage_metadata.unwrap();
        assert_eq!(usage.candidates_token_count, Some(5));
        assert_eq!(usage.thoughts_token_count, Some(2));
        assert_eq!(usage.cached_content_token_count, Some(4));

        let empty = |finish: &str| Message {
            content: String::new(),
            reasoning: String::new(),
            refusal: None,
            calls: vec![],
            finish: Some(finish.into()),
            usage: None,
            model: None,
        };
        let cut = convert(empty("length"));
        assert_eq!(cut.error_code.as_deref(), Some("MAX_TOKENS"));
        let filtered = convert(empty("content_filter"));
        assert_eq!(filtered.error_code.as_deref(), Some("SAFETY"));

        let mut bad = empty("tool_calls");
        bad.calls = vec![(None, "f".into(), "[1]".into())];
        assert_eq!(
            convert(bad).error_code.as_deref(),
            Some("MALFORMED_FUNCTION_CALL")
        );
    }

    #[test]
    fn stream_assembles_text_and_tool_calls() {
        let mut s = ChatStream::default();
        let events = [
            r#"{"model":"m1","choices":[{"delta":{"role":"assistant","content":"Hel"}}]}"#,
            r#"{"choices":[{"delta":{"content":"lo"}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"f","arguments":"{\"a\""}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":":1}"}}]}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}}"#,
            "[DONE]",
        ];
        let mut partials = Vec::new();
        for e in events {
            partials.extend(s.event(e).unwrap());
        }
        let texts: Vec<String> = partials.iter().map(LlmResponse::text_content).collect();
        assert_eq!(texts, ["Hel", "lo"]);
        assert!(partials.iter().all(|p| p.partial));
        let done = s.finish().unwrap().pop().unwrap();
        assert!(!done.partial && done.turn_complete);
        let content = done.content.unwrap();
        assert_eq!(content.text(), "Hello");
        assert_eq!(content.function_calls().next().unwrap().args["a"], json!(1));
        assert_eq!(done.usage_metadata.unwrap().total_token_count, Some(7));
        assert_eq!(done.model_version.as_deref(), Some("m1"));
    }

    #[test]
    fn empty_stream_is_an_error() {
        assert!(ChatStream::default().finish().is_err());
    }

    #[test]
    fn api_errors_are_parsed() {
        let e = api_error(
            401,
            br#"{"error":{"message":"bad key","type":"invalid_request_error","code":"invalid_api_key"}}"#,
        );
        match e {
            Error::Api {
                status,
                code,
                message,
                ..
            } => {
                assert_eq!(status, 401);
                assert_eq!(code.as_deref(), Some("invalid_api_key"));
                assert_eq!(message, "bad key");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn key_is_redacted() {
        let m = OpenAi::builder("m")
            .api_key("sk-secret")
            .header("X-Org", "org-secret")
            .build()
            .unwrap();
        let dbg = format!("{m:?}");
        assert!(
            !dbg.contains("sk-secret") && !dbg.contains("org-secret"),
            "{dbg}"
        );
    }
}
