//! A [`Model`] for Claude, through Anthropic's official Rust SDK
//! (feature `anthropic`, which needs Rust 1.94.1).
//!
//! The SDK sends the requests, retries the failures it can retry, and
//! assembles streamed messages. This module only maps `adkit` types to the
//! Messages API:
//!
//! - The system instruction becomes `system`; consecutive contents with the
//!   same role are merged into one message.
//! - Function calls become `tool_use` blocks and function responses
//!   `tool_result` blocks (placed first in their user message, as the API
//!   requires).
//! - Thought parts that carry a signature are sent back as `thinking` blocks,
//!   so thinking survives tool use; thought parts without one are dropped.
//!   A `redacted_thinking` block becomes an empty thought part that is sent
//!   back the same way.
//! - Images (JPEG, PNG, GIF, WebP) and PDFs are sent base64 encoded, or by
//!   URL for file data; other types are rejected.
//! - `max_output_tokens` sets `max_tokens`, defaulting to 16 000 (64 000
//!   when streaming); `stop_sequences` maps directly; a JSON response schema
//!   becomes `output_config.format`, rewritten to the subset the API enforces
//!   (the rest moves into descriptions); `thinking_level` sets
//!   `output_config.effort`; `include_thoughts` asks for adaptive thinking
//!   with summarized thoughts.
//! - `temperature`, `top_p`, `top_k`, `seed`, a thinking budget, and a JSON
//!   MIME type without a schema are rejected: current Claude models do not
//!   accept them.
//! - Other API fields can be set through `extra_body`: `cache_control` turns
//!   on prompt caching for the whole request, for example.
//!
//! Not supported yet: cache breakpoints on single blocks, citations and
//! server tools.

use std::sync::Arc;

use anthropic::types::messages::{
    Base64ImageSourceMediaType, ContentBlock, ContentBlockParam, DocumentBlockParam,
    DocumentBlockParamSource, EffortLevel, ImageBlockParam, JsonOutputFormat, Message,
    MessageCreateParams, MessageParam, OutputConfig, RedactedThinkingBlockParam, StopDetails,
    StopReason, ThinkingBlockParam, ThinkingConfigAdaptive, ThinkingDisplayMode, Tool as SdkTool,
    ToolInputSchema, ToolResultBlockParam, ToolUseBlockParam,
};
use anthropic::{CallError, StreamError};
use futures::StreamExt;
use futures::stream;
use serde_json::{Map, Value, json};

use super::{
    FinishReason, LlmRequest, LlmResponse, LlmResponseStream, Model, UsageMetadata, state,
};
use crate::types::{Content, FunctionCall, Part, PartData, Role};
use crate::{Error, Result};

const PROVIDER: &str = "anthropic";
/// `max_tokens` when the request sets none.
const DEFAULT_MAX_TOKENS: i64 = 16_000;
/// `max_tokens` for a streamed request that sets none.
const DEFAULT_STREAM_MAX_TOKENS: i64 = 64_000;

/// A Claude model reached through the Claude API.
///
/// ```no_run
/// use adkit::model::anthropic::Claude;
///
/// # fn demo() -> adkit::Result<()> {
/// // Reads ANTHROPIC_API_KEY (or the other credentials the SDK supports).
/// let claude = Claude::from_env("claude-opus-5-5")?;
/// # Ok(())
/// # }
/// ```
///
/// Cloning is cheap and shares the SDK client.
#[derive(Clone, Debug)]
pub struct Claude {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    model: String,
    client: anthropic::Client,
}

impl Claude {
    /// A client for `model` with the SDK's credentials from the environment
    /// (`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, or a profile from
    /// `ant auth login`).
    pub fn from_env(model: impl Into<String>) -> Result<Self> {
        let client = anthropic::Client::from_env()
            .map_err(|e| Error::Configuration(format!("Anthropic client: {e}")))?;
        Self::new(model, client)
    }

    /// A client for `model` using a configured SDK client (for a base URL,
    /// timeouts, retries, or a cloud platform client).
    pub fn new(model: impl Into<String>, client: anthropic::Client) -> Result<Self> {
        let model = model.into().trim().to_owned();
        if model.is_empty() {
            return Err(Error::InvalidArgument("the model name is empty".into()));
        }
        Ok(Claude {
            inner: Arc::new(Inner { model, client }),
        })
    }
}

impl Model for Claude {
    fn name(&self) -> &str {
        &self.inner.model
    }

    fn generate(&self, req: LlmRequest) -> LlmResponseStream {
        let inner = self.inner.clone();
        let stream_mode = req.stream;
        let params = request_params(&inner.model, &req);
        if !stream_mode {
            return stream::once(async move {
                let message = inner
                    .client
                    .messages()
                    .create(params?)
                    .await
                    .map_err(call_error)?;
                Ok(convert(&message))
            })
            .boxed();
        }
        async_stream::try_stream! {
            let mut events = inner
                .client
                .messages()
                .create_stream(params?)
                .accumulate()
                .await
                .map_err(call_error)?;
            while let Some(event) = events.try_next().await.map_err(stream_error)? {
                if let Some(text) = event.text_delta().filter(|t| !t.is_empty()) {
                    yield partial(text, false);
                } else if let Some(thought) = thinking_delta(&event) {
                    yield partial(&thought, true);
                }
            }
            let message = events.final_message().await.map_err(stream_error)?;
            yield convert(&message);
        }
        .boxed()
    }
}

fn thinking_delta(event: &anthropic::types::messages::MessageStreamEvent) -> Option<String> {
    use anthropic::types::messages::{ContentBlockDelta, MessageStreamEvent};
    match event {
        MessageStreamEvent::ContentBlockDelta(e) => match &e.delta {
            ContentBlockDelta::Thinking(d) if !d.thinking.is_empty() => Some(d.thinking.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn partial(text: &str, thought: bool) -> LlmResponse {
    let mut part = Part::text(text);
    part.thought = thought;
    LlmResponse {
        content: Some(Content::new(Role::Model, [part])),
        partial: true,
        ..Default::default()
    }
}

fn call_error(e: CallError) -> Error {
    match e {
        CallError::Api(api) => Error::Api {
            provider: PROVIDER,
            status: api.status().as_u16(),
            code: api.error_type().map(|t| t.as_str().to_owned()),
            message: api
                .message()
                .map(str::to_owned)
                .unwrap_or_else(|| api.to_string()),
        },
        other => Error::Transport(Box::new(other)),
    }
}

/// The HTTP status the API uses for an error that arrived inside a stream.
fn status_of(error_type: Option<&str>) -> u16 {
    match error_type {
        Some("overloaded_error") => 529,
        Some("rate_limit_error") => 429,
        Some("timeout_error") => 504,
        Some("api_error") | None => 500,
        Some("authentication_error") => 401,
        Some("permission_error") => 403,
        Some(_) => 400,
    }
}

fn stream_error(e: StreamError) -> Error {
    match e {
        StreamError::Event(event) => Error::Api {
            provider: PROVIDER,
            status: status_of(event.error_type().map(|t| t.as_str())),
            code: event.error_type().map(|t| t.as_str().to_owned()),
            message: event
                .message()
                .map(str::to_owned)
                .unwrap_or_else(|| event.to_string()),
        },
        StreamError::Decode(d) => Error::InvalidResponse(format!("Claude stream: {d}")),
        other => Error::Transport(Box::new(other)),
    }
}

fn unsupported(what: &str) -> Error {
    Error::InvalidArgument(format!(
        "current Claude models do not accept {what}; remove it from the generate config"
    ))
}

/// The SDK parameters for `req`.
fn request_params(default_model: &str, req: &LlmRequest) -> Result<MessageCreateParams> {
    let c = &req.config;
    if c.temperature.is_some() || c.top_p.is_some() || c.top_k.is_some() {
        return Err(unsupported("temperature, top_p or top_k"));
    }
    if c.seed.is_some() {
        return Err(unsupported("a seed"));
    }
    if c.thinking_config
        .as_ref()
        .is_some_and(|t| t.thinking_budget.is_some())
    {
        return Err(unsupported("a thinking budget (use thinking_level)"));
    }
    if c.response_json_schema.is_none()
        && c.response_mime_type.as_deref() == Some("application/json")
    {
        return Err(unsupported("a JSON MIME type without a response schema"));
    }

    let model = req.model.as_deref().unwrap_or(default_model);
    let max_tokens = c.max_output_tokens.map(i64::from).unwrap_or(if req.stream {
        DEFAULT_STREAM_MAX_TOKENS
    } else {
        DEFAULT_MAX_TOKENS
    });
    let mut params = MessageCreateParams::new(model, messages(&req.contents)?, max_tokens);

    if let Some(si) = &req.system_instruction {
        let text = si.text();
        if !text.is_empty() {
            params = params.system(text);
        }
    }
    for decl in &req.tools {
        let schema = decl
            .parameters_json_schema
            .clone()
            .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
        let tool = SdkTool::new(decl.name.clone(), ToolInputSchema::from_raw(schema))
            .description(decl.description.clone());
        params = params.add_tool(tool);
    }
    for stop in &c.stop_sequences {
        params = params.add_stop_sequence(stop.clone());
    }
    let effort = c
        .thinking_config
        .as_ref()
        .and_then(|t| t.thinking_level.as_deref());
    if effort.is_some() || c.response_json_schema.is_some() {
        let mut output = OutputConfig::new();
        if let Some(level) = effort {
            output = output.effort(EffortLevel::from_raw(level.to_ascii_lowercase()));
        }
        if let Some(schema) = &c.response_json_schema {
            // The API refuses open objects and keywords it cannot enforce.
            let schema = anthropic::json_schema::transform(schema.clone());
            output = output.format(JsonOutputFormat::new(schema));
        }
        params = params.output_config(output);
    }
    if c.thinking_config.as_ref().and_then(|t| t.include_thoughts) == Some(true) {
        params =
            params.thinking(ThinkingConfigAdaptive::new().display(ThinkingDisplayMode::Summarized));
    }
    for (k, v) in &req.extra_body {
        params = params.extra_field(k.clone(), v.clone());
    }
    Ok(params)
}

/// The conversation as Messages API messages, with consecutive contents of
/// the same role merged.
fn messages(contents: &[Content]) -> Result<Vec<MessageParam>> {
    let mut merged: Vec<(bool, Vec<ContentBlockParam>, Vec<ContentBlockParam>)> = Vec::new();
    for content in contents {
        let assistant = content.role == Some(Role::Model);
        let (results, blocks) = if assistant {
            (Vec::new(), assistant_blocks(content))
        } else {
            user_blocks(content)?
        };
        match merged.last_mut() {
            Some(last) if last.0 == assistant => {
                last.1.extend(results);
                last.2.extend(blocks);
            }
            _ => merged.push((assistant, results, blocks)),
        }
    }
    Ok(merged
        .into_iter()
        .filter_map(|(assistant, mut results, blocks)| {
            // Tool results come first in a user message.
            results.extend(blocks);
            if results.is_empty() {
                None
            } else if assistant {
                Some(MessageParam::assistant(results))
            } else {
                Some(MessageParam::user(results))
            }
        })
        .collect())
}

fn assistant_blocks(content: &Content) -> Vec<ContentBlockParam> {
    let mut blocks = Vec::new();
    for part in &content.parts {
        match &part.data {
            PartData::Text(_) if part.thought && state::is(part, state::OPENAI) => {}
            PartData::Text(_) if state::is(part, state::CLAUDE) => {
                blocks.extend(redacted_thinking(part));
            }
            PartData::Text(t) if part.thought => {
                // Only signed thinking can be sent back.
                if let Some(sig) = part.thought_signature.as_ref() {
                    let signature = String::from_utf8_lossy(sig).into_owned();
                    blocks.push(
                        ThinkingBlockParam::builder()
                            .thinking(t.clone())
                            .signature(signature)
                            .build()
                            .into(),
                    );
                }
            }
            PartData::Text(t) if !t.is_empty() => blocks.push(ContentBlockParam::text(t.clone())),
            PartData::FunctionCall(fc) => blocks.push(
                ToolUseBlockParam::builder()
                    .id(fc.id.clone().unwrap_or_else(|| fc.name.clone()))
                    .name(fc.name.clone())
                    .input(Value::Object(fc.args.clone()))
                    .build()
                    .into(),
            ),
            _ => {}
        }
    }
    blocks
}

/// How a `redacted_thinking` block is kept in a part's signature.
fn redacted_state(data: &str) -> Vec<u8> {
    let state = json!({"anthropic": {"redacted_thinking": data}});
    state.to_string().into_bytes()
}

fn redacted_thinking(part: &Part) -> Option<ContentBlockParam> {
    let state: Value = serde_json::from_slice(part.thought_signature.as_deref()?).ok()?;
    let data = state["anthropic"]["redacted_thinking"].as_str()?;
    Some(RedactedThinkingBlockParam::new(data).into())
}

/// A user content's tool results and its other blocks.
fn user_blocks(content: &Content) -> Result<(Vec<ContentBlockParam>, Vec<ContentBlockParam>)> {
    let mut results = Vec::new();
    let mut blocks = Vec::new();
    for part in content.parts.iter().filter(|p| !p.thought) {
        match &part.data {
            PartData::FunctionResponse(fr) => {
                let id = fr.id.clone().unwrap_or_else(|| fr.name.clone());
                let text = Value::Object(fr.response.clone()).to_string();
                let mut result = ToolResultBlockParam::new(id).content(text);
                if fr.response.len() == 1 && fr.response.contains_key("error") {
                    result = result.is_error(true);
                }
                results.push(result.into());
            }
            PartData::Text(t) if !t.is_empty() => blocks.push(ContentBlockParam::text(t.clone())),
            PartData::Text(_) => {}
            PartData::InlineData(blob) => {
                let block: ContentBlockParam = match blob.mime_type.as_str() {
                    m @ ("image/jpeg" | "image/png" | "image/gif" | "image/webp") => {
                        ImageBlockParam::from_bytes(
                            &blob.data,
                            Base64ImageSourceMediaType::from_raw(m),
                        )
                        .into()
                    }
                    "application/pdf" => DocumentBlockParam::from_pdf_bytes(&blob.data).into(),
                    other => {
                        return Err(Error::InvalidArgument(format!(
                            "Claude cannot take inline data of type {other:?}"
                        )));
                    }
                };
                blocks.push(block);
            }
            PartData::FileData(file) => {
                let url = file.file_uri.as_str();
                let mime = file.mime_type.as_deref().unwrap_or("image/");
                blocks.push(
                    if !url.starts_with("https://") && !url.starts_with("http://") {
                        return Err(Error::InvalidArgument(format!(
                            "Claude can only fetch files from a web URL, not {url:?}"
                        )));
                    } else if mime == "application/pdf" {
                        DocumentBlockParam::new(DocumentBlockParamSource::url(url)).into()
                    } else if mime.starts_with("image/") {
                        ImageBlockParam::from_url(url).into()
                    } else {
                        return Err(Error::InvalidArgument(format!(
                            "Claude cannot take a file of type {mime:?}"
                        )));
                    },
                );
            }
            other => {
                return Err(Error::InvalidArgument(format!(
                    "Claude cannot take this part: {other:?}"
                )));
            }
        }
    }
    Ok((results, blocks))
}

fn finish_reason(reason: &StopReason) -> FinishReason {
    match reason {
        StopReason::EndTurn | StopReason::StopSequence | StopReason::ToolUse => {
            FinishReason::new(FinishReason::STOP)
        }
        StopReason::MaxTokens => FinishReason::new(FinishReason::MAX_TOKENS),
        StopReason::Refusal => FinishReason::new(FinishReason::SAFETY),
        other => FinishReason::new(other.as_str().to_ascii_uppercase()),
    }
}

/// Maps a complete message to the final [`LlmResponse`], with the same rules
/// as the other clients: content when there is any or the model stopped
/// normally, otherwise an error response. A refusal is always an error.
fn convert(m: &Message) -> LlmResponse {
    let finish = m.stop_reason.as_ref().map(finish_reason);
    let usage = &m.usage;
    let cache_read = usage.cache_read_input_tokens.unwrap_or(0);
    let prompt = usage.input_tokens + cache_read + usage.cache_creation_input_tokens.unwrap_or(0);
    let to_u32 = |n: i64| u32::try_from(n.max(0)).ok();
    let thinking = usage
        .output_tokens_details
        .as_ref()
        .map_or(0, |d| d.thinking_tokens);
    let mut out = LlmResponse {
        turn_complete: true,
        finish_reason: finish.clone(),
        usage_metadata: Some(UsageMetadata {
            prompt_token_count: to_u32(prompt),
            candidates_token_count: to_u32(usage.output_tokens - thinking),
            thoughts_token_count: to_u32(thinking).filter(|n| *n > 0),
            cached_content_token_count: usage.cache_read_input_tokens.and_then(to_u32),
            total_token_count: to_u32(prompt + usage.output_tokens),
        }),
        model_version: Some(m.model.as_str().to_owned()),
        ..Default::default()
    };
    if m.stop_reason == Some(StopReason::Refusal) {
        out.error_code = Some(FinishReason::SAFETY.into());
        let explanation = match &m.stop_details {
            Some(StopDetails::Refusal(r)) => r.explanation.clone(),
            _ => None,
        };
        out.error_message =
            Some(explanation.unwrap_or_else(|| "Claude declined the request".into()));
        return out;
    }
    let mut parts = Vec::new();
    for block in &m.content {
        match block {
            ContentBlock::Text(t) if !t.text.is_empty() => parts.push(Part::text(t.text.clone())),
            ContentBlock::Thinking(t) => {
                let mut p = Part::text(t.thinking.clone());
                p.thought = true;
                if !t.signature.is_empty() {
                    p.thought_signature = Some(t.signature.clone().into_bytes());
                }
                parts.push(p);
            }
            ContentBlock::RedactedThinking(t) => {
                let mut p = Part::text("");
                p.thought = true;
                p.thought_signature = Some(redacted_state(&t.data));
                parts.push(p);
            }
            ContentBlock::ToolUse(t) => {
                let args = match &t.input {
                    Value::Object(o) => o.clone(),
                    Value::Null => Map::new(),
                    other => {
                        out.error_code = Some(FinishReason::MALFORMED_FUNCTION_CALL.into());
                        out.error_message = Some(format!(
                            "the input for {:?} is not an object: {other}",
                            t.name
                        ));
                        return out;
                    }
                };
                parts.push(Part::function_call(
                    FunctionCall::new(t.name.clone(), args).with_id(t.id.clone()),
                ));
            }
            _ => {}
        }
    }
    let stopped = finish.as_ref().is_none_or(FinishReason::is_stop);
    if !parts.iter().any(|p| !p.thought) && !stopped {
        out.error_code = finish.map(|f| f.as_str().to_owned());
        if !parts.is_empty() {
            out.content = Some(Content::new(Role::Model, parts));
        }
        return out;
    }
    out.content = Some(Content::new(Role::Model, parts));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FunctionDeclaration, GenerateConfig};
    use crate::types::FunctionResponse;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    fn body(req: &LlmRequest) -> Value {
        serde_json::to_value(request_params("claude-test", req).unwrap()).unwrap()
    }

    #[test]
    fn request_maps_history_tools_and_settings() {
        let mut signed = Part::text("let me think");
        signed.thought = true;
        signed.thought_signature = Some(b"sig-1".to_vec());
        let mut unsigned = Part::text("dropped");
        unsigned.thought = true;
        let mut req = LlmRequest::new([
            Content::user("weather in Oslo?"),
            Content::new(
                Role::Model,
                [
                    signed,
                    unsigned,
                    Part::function_call(
                        FunctionCall::new("get_weather", obj(json!({"city": "Oslo"})))
                            .with_id("tu1"),
                    ),
                ],
            ),
            Content::new(
                Role::User,
                [Part::function_response(
                    FunctionResponse::new("get_weather", obj(json!({"temp": 3}))).with_id("tu1"),
                )],
            ),
            Content::user("and tomorrow?"),
        ])
        .with_system_instruction("be brief")
        .with_tool(FunctionDeclaration::new("get_weather", "weather"))
        .with_config(GenerateConfig::default().max_output_tokens(512));
        req.config.stop_sequences = vec!["END".into()];
        req.config.response_json_schema =
            Some(json!({"type": "object", "properties": {"n": {"type": "integer", "minimum": 0}}}));
        req.config.thinking_config = Some(crate::model::ThinkingConfig {
            thinking_level: Some("HIGH".into()),
            ..Default::default()
        });
        req.extra_body
            .insert("cache_control".into(), json!({"type": "ephemeral"}));
        req.extra_body
            .insert("metadata".into(), json!({"user_id": "u1"}));
        assert_eq!(
            body(&req),
            json!({
                "model": "claude-test",
                "max_tokens": 512,
                "messages": [
                    {"role": "user", "content": [{"type": "text", "text": "weather in Oslo?"}]},
                    {"role": "assistant", "content": [
                        {"type": "thinking", "thinking": "let me think", "signature": "sig-1"},
                        {"type": "tool_use", "id": "tu1", "name": "get_weather", "input": {"city": "Oslo"}}
                    ]},
                    {"role": "user", "content": [
                        {"type": "tool_result", "tool_use_id": "tu1", "content": "{\"temp\":3}"},
                        {"type": "text", "text": "and tomorrow?"}
                    ]}
                ],
                "system": "be brief",
                "tools": [{"name": "get_weather", "description": "weather",
                           "input_schema": {"type": "object", "properties": {}}}],
                "stop_sequences": ["END"],
                "output_config": {"effort": "high", "format": {"type": "json_schema", "schema": {
                    "type": "object", "properties": {"n": {"type": "integer", "description": "{minimum: 0}"}},
                    "additionalProperties": false}}},
                "cache_control": {"type": "ephemeral"},
                "metadata": {"user_id": "u1"}
            })
        );
    }

    #[test]
    fn defaults_and_rejections() {
        let plain = body(&LlmRequest::new([Content::user("hi")]));
        assert_eq!(plain["max_tokens"], 16_000);
        let streamed = body(&LlmRequest::new([Content::user("hi")]).with_stream(true));
        assert_eq!(streamed["max_tokens"], 64_000);

        let sampled = LlmRequest::new([]).with_config(GenerateConfig::default().temperature(0.3));
        assert!(matches!(
            request_params("m", &sampled),
            Err(Error::InvalidArgument(_))
        ));
        let zip = LlmRequest::new([Content::new(
            Role::User,
            [Part::inline_data("application/zip", vec![0])],
        )]);
        assert!(request_params("m", &zip).is_err());
    }

    #[test]
    fn errors_in_tool_results_are_flagged() {
        let req = LlmRequest::new([Content::new(
            Role::User,
            [Part::function_response(
                FunctionResponse::new("f", obj(json!({"error": "boom"}))).with_id("t"),
            )],
        )]);
        assert_eq!(body(&req)["messages"][0]["content"][0]["is_error"], true);
    }

    #[test]
    fn files_are_fetched_by_url() {
        let file = |uri: &str, mime: Option<&str>| {
            LlmRequest::new([Content::new(
                Role::User,
                [Part::new(PartData::FileData(crate::types::FileData {
                    file_uri: uri.into(),
                    mime_type: mime.map(Into::into),
                    display_name: None,
                }))],
            )])
        };
        let block = |req| body(&req)["messages"][0]["content"][0].clone();
        assert_eq!(
            block(file("https://x.test/a.png", None)),
            json!({"type": "image", "source": {"type": "url", "url": "https://x.test/a.png"}})
        );
        assert_eq!(
            block(file("https://x.test/a.pdf", Some("application/pdf"))),
            json!({"type": "document", "source": {"type": "url", "url": "https://x.test/a.pdf"}})
        );
        for refused in [
            file("gs://bucket/a.png", None),
            file("https://x.test/a.mp4", Some("video/mp4")),
        ] {
            assert!(request_params("m", &refused).is_err());
        }
    }

    #[test]
    fn errors_inside_a_stream_get_the_status_of_a_refused_request() {
        let transient = |code| {
            Error::Api {
                provider: PROVIDER,
                status: status_of(code),
                code: code.map(Into::into),
                message: String::new(),
            }
            .is_transient()
        };
        assert!(transient(Some("overloaded_error")));
        assert!(transient(Some("api_error")));
        assert!(!transient(Some("invalid_request_error")));
    }

    #[test]
    fn images_are_base64_blocks() {
        let req = LlmRequest::new([Content::new(
            Role::User,
            [Part::inline_data("image/png", vec![1, 2, 3])],
        )]);
        assert_eq!(
            body(&req)["messages"][0]["content"][0],
            json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "AQID"}})
        );
    }
}
