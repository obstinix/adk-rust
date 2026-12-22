//! The model layer: the [`Model`] trait and its request and response types.
//!
//! A [`Model`] turns an [`LlmRequest`] into a stream of [`LlmResponse`]s:
//!
//! - With `stream: false` the stream yields exactly one response, with
//!   `partial == false`.
//! - With `stream: true` it yields zero or more `partial` fragments as they
//!   arrive, then exactly one final response (`partial == false`) holding the
//!   whole aggregated message. Only the final response belongs in history.
//!
//! Dropping the stream cancels the request.

mod aggregator;
#[cfg(feature = "anthropic")]
pub mod anthropic;
#[cfg(feature = "gemini")]
pub mod gemini;
#[cfg(any(feature = "gemini", feature = "openai"))]
mod http;
#[cfg(feature = "openai")]
pub mod openai;
#[cfg(any(feature = "gemini", feature = "openai"))]
mod sse;

use std::fmt;

use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use aggregator::StreamAggregator;
#[cfg(feature = "gemini")]
pub use gemini::{AccessTokenSource, Gemini, StaticToken};

pub use crate::retry::RetryPolicy;

use crate::Result;
use crate::types::{Content, JsonObject, Role};

/// What a part's `thought_signature` starts with when a client keeps state of
/// its own there: an item of the OpenAI Responses API, or a block of the
/// Claude API. Clients of other providers must leave it out, since a provider
/// refuses a signature that is not its own.
#[cfg(any(feature = "gemini", feature = "openai", feature = "anthropic"))]
#[allow(dead_code, reason = "each client uses the ones it can meet")]
mod state {
    use crate::types::Part;

    pub(super) const OPENAI: &[u8] = b"{\"openai\":";
    pub(super) const CLAUDE: &[u8] = b"{\"anthropic\":";

    /// Whether `part` carries the state that starts with `marker`.
    pub(super) fn is(part: &Part, marker: &[u8]) -> bool {
        let signature = part.thought_signature.as_deref();
        signature.is_some_and(|s| s.starts_with(marker))
    }
}

/// The stream returned by [`Model::generate`].
pub type LlmResponseStream = BoxStream<'static, Result<LlmResponse>>;

/// A large language model.
///
/// Implementations must follow the streaming contract described in the
/// [module documentation](self). The trait is object safe, so agents hold
/// models as `Arc<dyn Model>`.
pub trait Model: Send + Sync + 'static {
    /// The model's default name, e.g. `"gemini-3.8-flash"`.
    fn name(&self) -> &str;

    /// Sends `req` and returns the response stream. No work happens until the
    /// stream is polled.
    fn generate(&self, req: LlmRequest) -> LlmResponseStream;
}

/// A request to a [`Model`].
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct LlmRequest {
    /// Overrides the model's default name for this request.
    pub model: Option<String>,
    /// System instruction.
    pub system_instruction: Option<Content>,
    /// The conversation so far, oldest first.
    pub contents: Vec<Content>,
    /// Functions the model may call.
    pub tools: Vec<FunctionDeclaration>,
    /// Sampling and output settings.
    pub config: GenerateConfig,
    /// Whether to stream partial responses.
    pub stream: bool,
    /// Provider-specific fields merged into the top level of the request body
    /// (for Gemini, e.g. `safetySettings` or `toolConfig`). Keys set here
    /// override the fields `adkit` writes.
    pub extra_body: JsonObject,
}

impl LlmRequest {
    /// A request with the given conversation and default settings.
    pub fn new(contents: impl IntoIterator<Item = Content>) -> Self {
        LlmRequest {
            contents: contents.into_iter().collect(),
            ..Default::default()
        }
    }

    /// Sets the system instruction from text.
    pub fn with_system_instruction(mut self, text: impl Into<String>) -> Self {
        let mut content = Content::user(text);
        content.role = None;
        self.system_instruction = Some(content);
        self
    }

    /// Adds a function the model may call.
    pub fn with_tool(mut self, tool: FunctionDeclaration) -> Self {
        self.tools.push(tool);
        self
    }

    /// Sets the generation settings.
    pub fn with_config(mut self, config: GenerateConfig) -> Self {
        self.config = config;
        self
    }

    /// Enables or disables streaming.
    pub fn with_stream(mut self, stream: bool) -> Self {
        self.stream = stream;
        self
    }
}

/// A function the model may call.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct FunctionDeclaration {
    /// Function name: letters, digits, `_` and `-`, at most 64 characters.
    pub name: String,
    /// What the function does and when to call it.
    pub description: String,
    /// JSON Schema of the arguments object. `None` means no arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters_json_schema: Option<Value>,
}

impl FunctionDeclaration {
    /// A declaration with no parameters.
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        FunctionDeclaration {
            name: name.into(),
            description: description.into(),
            parameters_json_schema: None,
        }
    }

    /// Sets the JSON Schema of the arguments object.
    pub fn with_parameters(mut self, schema: Value) -> Self {
        self.parameters_json_schema = Some(schema);
        self
    }
}

/// Sampling and output settings. Unset fields use the provider's defaults.
///
/// ```
/// use adkit::model::GenerateConfig;
///
/// let mut config = GenerateConfig::default().temperature(0.2).max_output_tokens(400);
/// config.stop_sequences = vec!["END".into()];
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct GenerateConfig {
    /// Randomness, usually 0.0–2.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// Nucleus sampling probability mass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    /// Sample from the `top_k` most likely tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Maximum tokens to generate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,
    /// Stop when any of these strings is generated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop_sequences: Vec<String>,
    /// Seed for reproducible sampling, where supported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Output media type, e.g. `"application/json"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_mime_type: Option<String>,
    /// JSON Schema the output must follow (with `response_mime_type =
    /// "application/json"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_json_schema: Option<Value>,
    /// Reasoning ("thinking") settings for models that support them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_config: Option<ThinkingConfig>,
}

impl GenerateConfig {
    /// Sets the temperature.
    pub fn temperature(mut self, t: f64) -> Self {
        self.temperature = Some(t);
        self
    }

    /// Sets the maximum number of output tokens.
    pub fn max_output_tokens(mut self, n: u32) -> Self {
        self.max_output_tokens = Some(n);
        self
    }
}

/// Reasoning settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ThinkingConfig {
    /// Return thought summaries as `thought` parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_thoughts: Option<bool>,
    /// Token budget for thinking (`0` disables it where allowed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_budget: Option<i32>,
    /// How much to reason, e.g. `"LOW"`, `"MEDIUM"` or `"HIGH"`: Gemini 3 and
    /// later use this instead of a budget. Which levels exist depends on the
    /// model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<String>,
}

/// Why the model stopped. Wraps the provider's string so new values are not
/// an error; compare with the associated constants.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FinishReason(String);

impl FinishReason {
    /// Natural end of the message or a stop sequence.
    pub const STOP: &'static str = "STOP";
    /// The token limit was reached.
    pub const MAX_TOKENS: &'static str = "MAX_TOKENS";
    /// Blocked for safety reasons.
    pub const SAFETY: &'static str = "SAFETY";
    /// The model produced an invalid function call.
    pub const MALFORMED_FUNCTION_CALL: &'static str = "MALFORMED_FUNCTION_CALL";

    /// Wraps a provider value.
    pub fn new(reason: impl Into<String>) -> Self {
        FinishReason(reason.into())
    }

    /// The provider value.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is [`FinishReason::STOP`].
    pub fn is_stop(&self) -> bool {
        self.0 == Self::STOP
    }
}

impl fmt::Debug for FinishReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for FinishReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Token counts reported by the provider.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct UsageMetadata {
    /// Tokens in the prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_token_count: Option<u32>,
    /// Tokens in the generated candidates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidates_token_count: Option<u32>,
    /// Tokens spent on thinking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thoughts_token_count: Option<u32>,
    /// Prompt tokens served from cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_content_token_count: Option<u32>,
    /// Total tokens billed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_token_count: Option<u32>,
}

/// One response, or one streaming fragment, from a [`Model`].
///
/// A response that reports a model-side problem (safety block, token limit
/// without output, malformed call) is returned as `Ok` with `error_code`
/// set, as in ADK; `Err` is reserved for transport and protocol failures.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct LlmResponse {
    /// The generated message, if any.
    pub content: Option<Content>,
    /// `true` for a streaming fragment.
    pub partial: bool,
    /// Whether the model finished its turn.
    pub turn_complete: bool,
    /// Why generation stopped.
    pub finish_reason: Option<FinishReason>,
    /// Model-side error code (e.g. `"SAFETY"`), if the response is an error.
    pub error_code: Option<String>,
    /// Model-side error message.
    pub error_message: Option<String>,
    /// Token counts.
    pub usage_metadata: Option<UsageMetadata>,
    /// The exact model version that answered.
    pub model_version: Option<String>,
}

impl LlmResponse {
    /// A complete model response with a single text part.
    pub fn text(text: impl Into<String>) -> Self {
        LlmResponse {
            content: Some(Content::new(Role::Model, [crate::types::Part::text(text)])),
            turn_complete: true,
            finish_reason: Some(FinishReason::new(FinishReason::STOP)),
            ..Default::default()
        }
    }

    /// A complete model response with the given content.
    pub fn from_content(content: Content) -> Self {
        LlmResponse {
            content: Some(content),
            turn_complete: true,
            finish_reason: Some(FinishReason::new(FinishReason::STOP)),
            ..Default::default()
        }
    }

    /// The concatenated non-thought text of the content.
    pub fn text_content(&self) -> String {
        self.content.as_ref().map(Content::text).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn generate_config_serializes_only_set_fields() {
        let c = GenerateConfig::default()
            .temperature(0.5)
            .max_output_tokens(10);
        assert_eq!(
            serde_json::to_value(&c).unwrap(),
            json!({"temperature": 0.5, "maxOutputTokens": 10})
        );
        assert_eq!(
            serde_json::to_value(GenerateConfig::default()).unwrap(),
            json!({})
        );
    }

    #[test]
    fn finish_reason_is_transparent() {
        let r = FinishReason::new("STOP");
        assert!(r.is_stop());
        assert_eq!(serde_json::to_value(&r).unwrap(), json!("STOP"));
        let other: FinishReason = serde_json::from_value(json!("SOMETHING_NEW")).unwrap();
        assert_eq!(other.as_str(), "SOMETHING_NEW");
        assert!(!other.is_stop());
    }

    #[test]
    fn system_instruction_has_no_role() {
        let r = LlmRequest::new([]).with_system_instruction("be brief");
        let si = r.system_instruction.unwrap();
        assert_eq!(si.role, None);
        assert_eq!(si.text(), "be brief");
    }

    #[test]
    fn model_is_object_safe() {
        fn takes(_: &dyn Model) {}
        let _ = takes;
    }
}
