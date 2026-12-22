//! The client for OpenAI's Responses API.

use std::collections::BTreeMap;
use std::sync::Arc;

use futures::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    Inner, MAX_BODY_BYTES, MAX_STREAMED_CALLS, OpenAi, PROVIDER, STANDARD, api_error, call_id,
    partial,
};
use crate::model::http::{StreamHandler, read_limited, sse_stream};
use crate::model::{
    FinishReason, LlmRequest, LlmResponse, LlmResponseStream, Model, UsageMetadata, state,
};
use crate::types::{Content, FunctionCall, Part, PartData, Role};
use crate::{Error, Result};
use base64::Engine as _;

/// An OpenAI model reached through the Responses API
/// (`POST /responses`).
///
/// OpenAI's newer reasoning models call tools only through this API, and
/// keep their reasoning between tool calls and turns. Use
/// [`OpenAi`](super::OpenAi) for servers that offer only chat completions.
///
/// ```no_run
/// use adkit::model::openai::{OpenAi, OpenAiResponses};
///
/// # fn demo() -> adkit::Result<()> {
/// // With OPENAI_API_KEY set:
/// let gpt = OpenAiResponses::from_env("gpt-6.1-sol")?;
/// // With the builder's options:
/// let gpt = OpenAi::builder("gpt-6.1-sol")
///     .api_key("sk-...")
///     .build_responses()?;
/// # Ok(())
/// # }
/// ```
///
/// # Conversation state
///
/// Requests are sent with `store: false`, so OpenAI keeps no conversation:
/// the session does. Each reply's output items (encrypted reasoning, message
/// ids and phases, tool calls) are kept in the `thought_signature` of the
/// parts they become, and are sent back in order on the next request, as the
/// API asks. Other model clients leave them out, so a session can change
/// provider.
///
/// # Mapping
///
/// - The system instruction becomes `instructions`; function calls and
///   responses become `function_call` and `function_call_output` items,
///   matched by `call_id`.
/// - `thinking_level` sets `reasoning.effort`, and `include_thoughts` asks
///   for reasoning summaries, which arrive as thought parts. A thinking
///   budget is rejected.
/// - Messages the model marks as `commentary` (progress notes before the
///   answer) arrive as thought parts too, so the reply's text is the answer.
/// - A JSON response schema becomes `text.format`. It and tool schemas are
///   enforced (`strict`) when OpenAI's schema subset can express them
///   without changing their meaning, and are guidance otherwise.
/// - Images and files are sent inline or by URL. Audio is rejected.
/// - `top_k`, `seed` and `stop_sequences` are rejected: the API has no such
///   settings. Its other fields go in `extra_body`.
///
/// An answer cut off by the token limit keeps its text and has the finish
/// reason `MAX_TOKENS`; a refusal is reported with the error code `SAFETY`.
///
/// Cloning is cheap and shares the HTTP connection pool.
#[derive(Clone, Debug)]
pub struct OpenAiResponses {
    pub(super) inner: Arc<Inner>,
}

impl OpenAiResponses {
    /// A client for `model` that reads the key from `OPENAI_API_KEY` and, if
    /// set, the base URL from `OPENAI_BASE_URL`.
    pub fn from_env(model: impl Into<String>) -> Result<Self> {
        OpenAi::builder_from_env(model)?.build_responses()
    }
}

impl Model for OpenAiResponses {
    fn name(&self) -> &str {
        &self.inner.model
    }

    fn generate(&self, req: LlmRequest) -> LlmResponseStream {
        let inner = self.inner.clone();
        let max = inner.max_event_bytes;
        let streaming = req.stream;
        let send = async move {
            let model = req.model.as_deref().unwrap_or(&inner.model);
            inner.post("/responses", &request_body(model, &req)?).await
        };
        if streaming {
            return sse_stream(send, max, ResponseStream::default());
        }
        stream::once(async move {
            let body = read_limited(send.await?, MAX_BODY_BYTES).await?;
            let wire: WireResponse = serde_json::from_slice(&body)
                .map_err(|e| Error::InvalidResponse(format!("response: {e}")))?;
            convert(wire)
        })
        .boxed()
    }
}

/// The JSON body of a Responses API request.
fn request_body(model: &str, req: &LlmRequest) -> Result<Value> {
    let c = &req.config;
    for (set, what) in [
        (c.top_k.is_some(), "top_k"),
        (c.seed.is_some(), "a seed"),
        (!c.stop_sequences.is_empty(), "stop sequences"),
    ] {
        if set {
            return Err(Error::InvalidArgument(format!(
                "OpenAI's Responses API does not accept {what}; remove it from the generate config"
            )));
        }
    }

    let mut input = Vec::new();
    for content in &req.contents {
        match content.role {
            Some(Role::Model) => model_items(content, &mut input),
            _ => user_items(content, &mut input)?,
        }
    }
    let mut body = Map::new();
    let mut put = |k: &str, v: Value| {
        body.insert(k.into(), v);
    };
    put("model", json!(model));
    put("input", Value::Array(input));
    put("store", json!(false));
    if let Some(si) = &req.system_instruction {
        let text = si.text();
        if !text.is_empty() {
            put("instructions", json!(text));
        }
    }
    if !req.tools.is_empty() {
        let tools = req.tools.iter().map(|t| {
            let schema = t
                .parameters_json_schema
                .clone()
                .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
            let strict = strict_schema(&schema);
            json!({
                "type": "function",
                "name": t.name,
                "description": t.description,
                "strict": strict.is_some(),
                "parameters": strict.unwrap_or(schema),
            })
        });
        put("tools", tools.collect());
    }
    if let Some(t) = c.temperature {
        put("temperature", json!(t));
    }
    if let Some(p) = c.top_p {
        put("top_p", json!(p));
    }
    if let Some(n) = c.max_output_tokens {
        put("max_output_tokens", json!(n));
    }
    if let Some(schema) = &c.response_json_schema {
        let strict = strict_schema(schema);
        put(
            "text",
            json!({"format": {
                "type": "json_schema",
                "name": "response",
                "strict": strict.is_some(),
                "schema": strict.unwrap_or_else(|| schema.clone()),
            }}),
        );
    } else if c.response_mime_type.as_deref() == Some("application/json") {
        put("text", json!({"format": {"type": "json_object"}}));
    }
    if let Some(thinking) = &c.thinking_config {
        if thinking.thinking_budget.is_some() {
            return Err(Error::InvalidArgument(
                "OpenAI has no thinking budget; set thinking_level instead".into(),
            ));
        }
        let mut reasoning = Map::new();
        if let Some(level) = &thinking.thinking_level {
            reasoning.insert("effort".into(), json!(level.to_ascii_lowercase()));
        }
        if thinking.include_thoughts == Some(true) {
            reasoning.insert("summary".into(), json!("auto"));
        }
        if !reasoning.is_empty() {
            put("reasoning", Value::Object(reasoning));
        }
    }
    if req.stream {
        put("stream", json!(true));
    }
    for (k, v) in &req.extra_body {
        body.insert(k.clone(), v.clone());
    }
    Ok(Value::Object(body))
}

/// The output item a part came from, as this client stored it.
#[derive(Deserialize)]
struct Stored {
    openai: Map<String, Value>,
}

fn store(item: Value) -> Option<Vec<u8>> {
    let bytes = json!({ "openai": item }).to_string().into_bytes();
    debug_assert!(bytes.starts_with(state::OPENAI));
    Some(bytes)
}

fn stored(part: &Part) -> Option<Map<String, Value>> {
    let bytes = part.thought_signature.as_deref()?;
    if !state::is(part, state::OPENAI) {
        return None;
    }
    serde_json::from_slice::<Stored>(bytes)
        .ok()
        .map(|s| s.openai)
}

/// A model content as the output items it came from. Text and arguments are
/// taken from the parts, so changes made by callbacks are kept.
fn model_items(content: &Content, input: &mut Vec<Value>) {
    let start = input.len();
    for part in &content.parts {
        let item = stored(part);
        let kind = item.as_ref().and_then(|i| i.get("type")?.as_str());
        match &part.data {
            PartData::Text(text) if matches!(kind, Some("message")) => {
                if !text.is_empty() {
                    let mut message = item.unwrap_or_default();
                    message.insert("role".into(), json!("assistant"));
                    message.insert(
                        "content".into(),
                        json!([{"type": "output_text", "text": text, "annotations": []}]),
                    );
                    input.push(Value::Object(message));
                }
            }
            // Reasoning, and items of OpenAI's own tools, go back as they are.
            PartData::Text(_) if item.is_some() => {
                input.extend(item.map(Value::Object));
            }
            PartData::Text(text) if !part.thought && !text.is_empty() => {
                input.push(json!({"role": "assistant", "content": text}));
            }
            PartData::FunctionCall(call) => {
                let mut wire = item.unwrap_or_default();
                wire.insert("type".into(), json!("function_call"));
                wire.insert(
                    "call_id".into(),
                    json!(call_id(call.id.as_ref(), &call.name)),
                );
                wire.insert("name".into(), json!(call.name));
                wire.insert(
                    "arguments".into(),
                    json!(Value::Object(call.args.clone()).to_string()),
                );
                input.push(Value::Object(wire));
            }
            _ => {}
        }
    }
    // The API refuses reasoning that is not followed by what it led to, which
    // happens when an unanswered call was left out of the history.
    while input.len() > start && input.last().is_some_and(|i| i["type"] == "reasoning") {
        input.pop();
    }
}

/// A user content's function results, followed by a message with its other
/// parts.
fn user_items(content: &Content, input: &mut Vec<Value>) -> Result<()> {
    let mut parts = Vec::new();
    for part in content.parts.iter().filter(|p| !p.thought) {
        match &part.data {
            PartData::FunctionResponse(fr) => input.push(json!({
                "type": "function_call_output",
                "call_id": call_id(fr.id.as_ref(), &fr.name),
                "output": Value::Object(fr.response.clone()).to_string(),
            })),
            PartData::Text(t) => parts.push(json!({"type": "input_text", "text": t})),
            PartData::InlineData(blob) => {
                let mime = blob.mime_type.as_str();
                let url = format!("data:{mime};base64,{}", STANDARD.encode(&blob.data));
                parts.push(if mime.starts_with("image/") {
                    json!({"type": "input_image", "image_url": url})
                } else {
                    let name = file_name(mime, blob.display_name.as_deref())?;
                    json!({"type": "input_file", "filename": name, "file_data": url})
                });
            }
            PartData::FileData(file) => {
                let mime = file.mime_type.as_deref().unwrap_or("image/");
                parts.push(if mime.starts_with("image/") {
                    json!({"type": "input_image", "image_url": file.file_uri})
                } else {
                    reject_media(mime)?;
                    json!({"type": "input_file", "file_url": file.file_uri})
                });
            }
            other => {
                return Err(Error::InvalidArgument(format!(
                    "OpenAI's Responses API cannot take this part: {other:?}"
                )));
            }
        }
    }
    if !parts.is_empty() {
        input.push(json!({"role": "user", "content": parts}));
    }
    Ok(())
}

fn reject_media(mime: &str) -> Result<()> {
    if mime.starts_with("audio/") || mime.starts_with("video/") {
        return Err(Error::InvalidArgument(format!(
            "adkit cannot send {mime:?} to OpenAI's Responses API"
        )));
    }
    Ok(())
}

/// The API recognizes a file by its extension, so inline data without a name
/// must be of a type whose extension is known.
fn file_name(mime: &str, given: Option<&str>) -> Result<String> {
    reject_media(mime)?;
    if let Some(name) = given.filter(|n| n.contains('.')) {
        return Ok(name.to_owned());
    }
    let extension = match mime {
        "application/pdf" => "pdf",
        "application/json" => "json",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/html" => "html",
        "text/markdown" => "md",
        other => {
            return Err(Error::InvalidArgument(format!(
                "inline data of type {other:?} needs a display_name with a file extension"
            )));
        }
    };
    Ok(format!("document.{extension}"))
}

/// `schema` in the form OpenAI's strict mode requires, or `None` if that
/// would change which values it allows (an optional property, for example) or
/// if it uses a keyword the mode lacks.
///
/// Two things are changed, neither of which allows more: objects are closed
/// with `additionalProperties: false`, and annotations are left out.
fn strict_schema(schema: &Value) -> Option<Value> {
    let root = strict_node(schema)?;
    (root["type"] == "object").then_some(root)
}

fn strict_node(schema: &Value) -> Option<Value> {
    const FORMATS: [&str; 9] = [
        "date-time",
        "time",
        "date",
        "duration",
        "email",
        "hostname",
        "ipv4",
        "ipv6",
        "uuid",
    ];
    let object = schema.as_object()?;
    let every = |map: &Value| -> Option<Value> {
        let nodes = map.as_object()?.iter();
        nodes
            .map(|(k, v)| Some((k.clone(), strict_node(v)?)))
            .collect::<Option<Map<_, _>>>()
            .map(Value::Object)
    };
    if let Some(target) = object.get("$ref") {
        let plain = object
            .keys()
            .all(|k| matches!(k.as_str(), "$ref" | "description" | "title"));
        return plain.then(|| json!({ "$ref": target }));
    }
    let is_string =
        |t: &Value| t == "string" || t.as_array().is_some_and(|a| a.contains(&json!("string")));
    let mut out = Map::new();
    for (key, value) in object {
        let value = match key.as_str() {
            "$schema" | "title" => continue,
            // On numbers, a format such as `uint32` is only a note.
            "format" if !object.get("type").is_some_and(is_string) => continue,
            "format" if !FORMATS.contains(&value.as_str()?) => return None,
            "properties" | "$defs" | "definitions" => every(value)?,
            "items" => strict_node(value)?,
            "anyOf" => value
                .as_array()?
                .iter()
                .map(strict_node)
                .collect::<Option<Value>>()?,
            "additionalProperties" if value != &json!(false) => return None,
            "type"
            | "description"
            | "enum"
            | "const"
            | "required"
            | "additionalProperties"
            | "format"
            | "pattern"
            | "multipleOf"
            | "minimum"
            | "maximum"
            | "exclusiveMinimum"
            | "exclusiveMaximum"
            | "minItems"
            | "maxItems" => value.clone(),
            _ => return None,
        };
        out.insert(key.clone(), value);
    }
    let is_object =
        |t: &Value| t == "object" || t.as_array().is_some_and(|a| a.contains(&json!("object")));
    if object.get("type").is_some_and(is_object) {
        let required = object.get("required").and_then(Value::as_array);
        // An object without listed properties takes any: closing it would not
        // keep its meaning, unless it says that it takes none.
        let properties = object.get("properties")?.as_object()?;
        if !properties
            .keys()
            .all(|k| required.is_some_and(|r| r.iter().any(|v| v == k)))
        {
            return None;
        }
        out.entry("required").or_insert_with(|| json!([]));
        out.insert("additionalProperties".into(), json!(false));
    }
    Some(Value::Object(out))
}

#[derive(Deserialize, Default)]
struct WireResponse {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default, deserialize_with = "crate::types::null_as_default")]
    output: Vec<Value>,
    #[serde(default)]
    usage: Option<WireUsage>,
    #[serde(default)]
    error: Option<WireError>,
    #[serde(default)]
    incomplete_details: Option<WireIncomplete>,
}

#[derive(Deserialize, Default)]
struct WireError {
    #[serde(default)]
    code: Option<String>,
    #[serde(default, deserialize_with = "crate::types::null_as_default")]
    message: String,
}

#[derive(Deserialize)]
struct WireIncomplete {
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Deserialize)]
struct WireUsage {
    #[serde(default)]
    input_tokens: Option<u32>,
    #[serde(default)]
    input_tokens_details: Option<WireInputDetails>,
    #[serde(default)]
    output_tokens: Option<u32>,
    #[serde(default)]
    output_tokens_details: Option<WireOutputDetails>,
    #[serde(default)]
    total_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct WireInputDetails {
    #[serde(default)]
    cached_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct WireOutputDetails {
    #[serde(default)]
    reasoning_tokens: Option<u32>,
}

impl From<WireUsage> for UsageMetadata {
    fn from(u: WireUsage) -> Self {
        let reasoning = u
            .output_tokens_details
            .and_then(|d| d.reasoning_tokens)
            .filter(|n| *n > 0);
        UsageMetadata {
            prompt_token_count: u.input_tokens,
            candidates_token_count: u
                .output_tokens
                .map(|n| n.saturating_sub(reasoning.unwrap_or(0))),
            thoughts_token_count: reasoning,
            cached_content_token_count: u.input_tokens_details.and_then(|d| d.cached_tokens),
            total_token_count: u.total_tokens,
        }
    }
}

/// An error reported inside a successful HTTP response. The status is the one
/// OpenAI uses for the same error on a refused request.
fn response_error(error: WireError) -> Error {
    let status = match error.code.as_deref() {
        Some("rate_limit_exceeded" | "slow_down" | "insufficient_quota") => 429,
        Some("server_is_overloaded") => 503,
        Some("server_error") | None => 500,
        Some(_) => 400,
    };
    Error::Api {
        provider: PROVIDER,
        status,
        code: error.code,
        message: error.message,
    }
}

/// The texts of `item[field]` entries, joined as paragraphs.
fn joined(item: &Value, field: &str) -> String {
    let entries = item[field].as_array().into_iter().flatten();
    let texts: Vec<&str> = entries.filter_map(|e| e["text"].as_str()).collect();
    texts.join("\n\n")
}

/// The fields of `item` that identify it, without its content.
fn identity(item: &Value) -> Value {
    let kept = ["type", "id", "status", "phase"];
    let fields = kept.iter().filter(|k| !item[**k].is_null());
    fields
        .map(|k| ((*k).to_owned(), item[*k].clone()))
        .collect::<Map<_, _>>()
        .into()
}

/// Maps a finished response to the final [`LlmResponse`], with the same rules
/// as the other clients: content when there is an answer or the model stopped
/// normally, otherwise an error response. A refusal is always an error.
fn convert(wire: WireResponse) -> Result<LlmResponse> {
    let incomplete = wire.status.as_deref() == Some("incomplete");
    let finish = match wire.status.as_deref() {
        Some("completed") => FinishReason::new(FinishReason::STOP),
        Some("incomplete") => {
            let reason = wire.incomplete_details.and_then(|d| d.reason);
            FinishReason::new(match reason.as_deref() {
                Some("max_output_tokens") | None => FinishReason::MAX_TOKENS.to_owned(),
                Some("content_filter") => FinishReason::SAFETY.to_owned(),
                Some(other) => other.to_ascii_uppercase(),
            })
        }
        Some("failed") => return Err(response_error(wire.error.unwrap_or_default())),
        other => {
            return Err(Error::InvalidResponse(format!(
                "the response ended with status {other:?}"
            )));
        }
    };
    let mut out = LlmResponse {
        turn_complete: true,
        usage_metadata: wire.usage.map(Into::into),
        model_version: wire.model,
        finish_reason: Some(finish.clone()),
        ..Default::default()
    };

    let mut parts = Vec::new();
    for item in wire.output {
        match item["type"].as_str() {
            Some("message") => {
                let mut text = String::new();
                for content in item["content"].as_array().into_iter().flatten() {
                    if let Some(refusal) = content["refusal"].as_str() {
                        out.error_code = Some(FinishReason::SAFETY.into());
                        out.error_message = Some(refusal.to_owned());
                        return Ok(out);
                    }
                    text.push_str(content["text"].as_str().unwrap_or_default());
                }
                if !text.is_empty() {
                    let mut part = Part::text(text);
                    part.thought = item["phase"] == "commentary";
                    part.thought_signature = store(identity(&item));
                    parts.push(part);
                }
            }
            Some("function_call") => {
                let name = item["name"].as_str().unwrap_or_default();
                let raw = item["arguments"].as_str().unwrap_or_default();
                let args = match serde_json::from_str::<Value>(raw) {
                    Ok(Value::Object(args)) => args,
                    _ if raw.trim().is_empty() && !incomplete => Map::new(),
                    // Cut off in the middle: the token limit is the error.
                    _ if incomplete => continue,
                    _ => {
                        out.error_code = Some(FinishReason::MALFORMED_FUNCTION_CALL.into());
                        out.error_message = Some(format!(
                            "the model's arguments for {name:?} are not a JSON object: {raw}"
                        ));
                        return Ok(out);
                    }
                };
                let mut call = FunctionCall::new(name, args);
                call.id = item["call_id"].as_str().map(str::to_owned);
                let mut part = Part::function_call(call);
                part.thought_signature = store(identity(&item));
                parts.push(part);
            }
            // Reasoning, and items of OpenAI's own tools, which the next
            // request must repeat.
            Some(_) => {
                let mut text = joined(&item, "summary");
                if text.is_empty() {
                    text = joined(&item, "content");
                }
                let mut part = Part::text(text);
                part.thought = true;
                part.thought_signature = store(item);
                parts.push(part);
            }
            None => {}
        }
    }
    if !finish.is_stop() && parts.iter().all(|p| p.thought) {
        out.error_code = Some(finish.as_str().to_owned());
    }
    if !parts.is_empty() || finish.is_stop() {
        out.content = Some(Content::new(Role::Model, parts));
    }
    Ok(out)
}

/// Yields text and reasoning summaries as they arrive. The final response is
/// taken from the event that ends the stream, not assembled from fragments.
#[derive(Default)]
struct ResponseStream {
    /// Indexes of output messages that are commentary.
    commentary: Vec<u64>,
    /// Finished output items by index, for servers whose last event leaves
    /// them out.
    items: BTreeMap<u64, Value>,
    last: Option<WireResponse>,
}

impl StreamHandler for ResponseStream {
    fn event(&mut self, data: &str) -> Result<Vec<LlmResponse>> {
        let invalid = |e| Error::InvalidResponse(format!("response event: {e}"));
        if data.trim() == "[DONE]" {
            return Ok(Vec::new());
        }
        let mut event: Value = serde_json::from_str(data).map_err(invalid)?;
        let index = event["output_index"].as_u64().unwrap_or(0);
        let delta = event["delta"].as_str().unwrap_or_default();
        let fragment = |text: &str, thought| match text {
            "" => Vec::new(),
            text => vec![partial(text.to_owned(), thought)],
        };
        Ok(match event["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" => fragment(delta, self.commentary.contains(&index)),
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                fragment(delta, true)
            }
            "response.reasoning_summary_part.added"
                if event["summary_index"].as_u64().is_some_and(|i| i > 0) =>
            {
                fragment("\n\n", true)
            }
            "response.output_item.added" if event["item"]["phase"] == "commentary" => {
                self.commentary.push(index);
                Vec::new()
            }
            "response.output_item.done" => {
                if self.items.len() >= MAX_STREAMED_ITEMS {
                    return Err(Error::InvalidResponse(format!(
                        "more than {MAX_STREAMED_ITEMS} streamed output items"
                    )));
                }
                self.items.insert(index, event["item"].take());
                Vec::new()
            }
            "response.completed" | "response.incomplete" | "response.failed" => {
                let response = event["response"].take();
                self.last = Some(serde_json::from_value(response).map_err(invalid)?);
                Vec::new()
            }
            "error" => {
                // The fields are on the event itself, or in `error`.
                let nested = event["error"].take();
                if let Some(status) = nested
                    .is_object()
                    .then(|| event["status"].as_u64())
                    .flatten()
                {
                    let status = u16::try_from(status).unwrap_or(500);
                    let body = json!({ "error": nested }).to_string();
                    return Err(api_error(status, body.as_bytes()));
                }
                let error = if nested.is_object() { nested } else { event };
                return Err(response_error(
                    serde_json::from_value(error).map_err(invalid)?,
                ));
            }
            _ => Vec::new(),
        })
    }

    fn finish(self) -> Result<Vec<LlmResponse>> {
        // Without its last event, a response may have been cut off anywhere.
        let mut last = self.last.ok_or_else(|| {
            Error::InvalidResponse("the response stream ended before the response did".into())
        })?;
        if last.output.is_empty() {
            last.output = self.items.into_values().collect();
        }
        Ok(vec![convert(last)?])
    }
}

/// The most output items accepted in one streamed response: every call, and
/// as many reasoning items and messages between them.
const MAX_STREAMED_ITEMS: usize = 4 * MAX_STREAMED_CALLS;

#[cfg(test)]
mod tests;
