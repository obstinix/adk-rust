//! A [`Model`] for Gemini, through the Gemini Developer API (API key) or
//! Vertex AI (OAuth access tokens).
//!
//! Uses `…/models/{model}:generateContent` and, for streaming,
//! `…/models/{model}:streamGenerateContent?alt=sse`. The API key is sent in
//! the `x-goog-api-key` header, never in the URL; Vertex AI requests send
//! `Authorization: Bearer <token>` from an [`AccessTokenSource`].
//!
//! Requests that fail in passing are retried ([`GeminiBuilder::retry`]).
//!
//! Not yet supported: context caching and streamed function-call arguments.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;

use futures::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::http::{Http, Secret, StreamHandler, body_excerpt, read_limited, sse_stream};
use super::sse::DEFAULT_MAX_EVENT_BYTES;
use super::{
    FinishReason, LlmRequest, LlmResponse, LlmResponseStream, Model, StreamAggregator,
    UsageMetadata, state,
};
use crate::retry::RetryPolicy;
use crate::types::{Content, Part, PartData, null_as_default};
use crate::{Error, Result};

const PROVIDER: &str = "gemini";
const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const DEFAULT_API_VERSION: &str = "v1beta";
/// Largest non-streaming response body accepted: 64 MiB.
const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

/// Supplies OAuth access tokens for Vertex AI requests.
///
/// It is called before every request, so it should cache tokens until they
/// expire. With the `vertex` feature, [`Gemini::vertex_from_env`] uses
/// Google's Application Default Credentials.
pub trait AccessTokenSource: Send + Sync + fmt::Debug + 'static {
    /// A valid access token.
    fn access_token(&self) -> BoxFuture<'_, Result<String>>;
}

/// A fixed access token, e.g. from `gcloud auth print-access-token`. It is
/// not refreshed.
#[derive(Clone)]
pub struct StaticToken(Secret);

impl StaticToken {
    /// Wraps `token`.
    pub fn new(token: impl Into<String>) -> Self {
        StaticToken(Secret(token.into()))
    }
}

impl fmt::Debug for StaticToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StaticToken(<redacted>)")
    }
}

impl AccessTokenSource for StaticToken {
    fn access_token(&self) -> BoxFuture<'_, Result<String>> {
        Box::pin(async move { Ok(self.0.0.clone()) })
    }
}

#[derive(Debug)]
enum Auth {
    ApiKey(Secret),
    Token(Arc<dyn AccessTokenSource>),
}

/// Where a Vertex AI model lives.
#[derive(Clone, Debug)]
struct VertexLocation {
    project: String,
    location: String,
}

/// A Gemini model reached through the Gemini Developer API or Vertex AI.
///
/// ```no_run
/// use adkit::model::{Gemini, LlmRequest, Model};
/// use adkit::types::Content;
/// use futures::StreamExt;
///
/// # async fn demo() -> adkit::Result<()> {
/// let model = Gemini::from_env("gemini-3.8-flash")?;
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
    auth: Auth,
    base_url: String,
    api_version: String,
    vertex: Option<VertexLocation>,
    http: Http,
    max_event_bytes: usize,
}

impl Gemini {
    /// A client for `model` (e.g. `"gemini-3.8-flash"`) using `api_key`.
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

    /// A Vertex AI client for `model` in `project` and `location` (e.g.
    /// `"global"` or `"us-central1"`), signed in with Google's Application
    /// Default Credentials (`gcloud auth application-default login`, a
    /// service account key in `GOOGLE_APPLICATION_CREDENTIALS`, or the
    /// metadata server on Google Cloud).
    #[cfg(feature = "vertex")]
    pub fn vertex_from_env(
        model: impl Into<String>,
        project: impl Into<String>,
        location: impl Into<String>,
    ) -> Result<Self> {
        let credentials = google_cloud_auth::credentials::Builder::default()
            .with_scopes(["https://www.googleapis.com/auth/cloud-platform"])
            .build_access_token_credentials()
            .map_err(|e| Error::Configuration(format!("Google credentials: {e}")))?;
        GeminiBuilder::new(model)
            .vertex(project, location)
            .access_token_source(Adc(credentials))
            .build()
    }
}

/// Application Default Credentials as an [`AccessTokenSource`]; the
/// credentials cache and refresh the token.
#[cfg(feature = "vertex")]
#[derive(Debug)]
struct Adc(google_cloud_auth::credentials::AccessTokenCredentials);

#[cfg(feature = "vertex")]
impl AccessTokenSource for Adc {
    fn access_token(&self) -> BoxFuture<'_, Result<String>> {
        Box::pin(async move {
            self.0
                .access_token()
                .await
                .map(|t| t.token)
                .map_err(|e| Error::Configuration(format!("Google access token: {e}")))
        })
    }
}

/// Builds a [`Gemini`] client.
#[derive(Debug)]
pub struct GeminiBuilder {
    model: String,
    api_key: Option<Secret>,
    token_source: Option<Arc<dyn AccessTokenSource>>,
    base_url: Option<String>,
    api_version: Option<String>,
    vertex: Option<VertexLocation>,
    timeout: Option<Duration>,
    http: Option<reqwest::Client>,
    retry: Option<RetryPolicy>,
    max_event_bytes: usize,
}

impl GeminiBuilder {
    fn new(model: impl Into<String>) -> Self {
        GeminiBuilder {
            model: model.into(),
            api_key: None,
            token_source: None,
            base_url: None,
            api_version: None,
            vertex: None,
            timeout: None,
            http: None,
            retry: None,
            max_event_bytes: DEFAULT_MAX_EVENT_BYTES,
        }
    }

    /// Sets the API key (Gemini Developer API).
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(Secret(key.into()));
        self
    }

    /// Uses Vertex AI: the model in `project` and `location` (e.g.
    /// `"global"` or `"us-central1"`). Requires an
    /// [`access_token_source`](Self::access_token_source).
    pub fn vertex(mut self, project: impl Into<String>, location: impl Into<String>) -> Self {
        self.vertex = Some(VertexLocation {
            project: project.into(),
            location: location.into(),
        });
        self
    }

    /// Sends `Authorization: Bearer <token>` with tokens from `source`
    /// instead of an API key.
    pub fn access_token_source(mut self, source: impl AccessTokenSource) -> Self {
        self.token_source = Some(Arc::new(source));
        self
    }

    /// Overrides the API host (default
    /// `https://generativelanguage.googleapis.com`, or the Vertex AI host
    /// for the location), e.g. for a proxy or a test server.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// Overrides the API version path segment (default `v1beta`, or `v1`
    /// for Vertex AI).
    pub fn api_version(mut self, version: impl Into<String>) -> Self {
        self.api_version = Some(version.into());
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

    /// Uses a preconfigured HTTP client (proxies, custom TLS, timeouts).
    pub fn http_client(mut self, client: reqwest::Client) -> Self {
        self.http = Some(client);
        self
    }

    /// Builds the client. Fails if the credentials are missing or
    /// conflicting, or the model, project or location name is invalid.
    pub fn build(self) -> Result<Gemini> {
        let api_key = self.api_key.filter(|k| !k.0.trim().is_empty());
        let auth = match (api_key, self.token_source) {
            (Some(_), Some(_)) => {
                return Err(Error::Configuration(
                    "set either an API key or an access token source, not both".into(),
                ));
            }
            (Some(key), None) => Auth::ApiKey(key),
            (None, Some(source)) => Auth::Token(source),
            (None, None) if self.vertex.is_some() => {
                return Err(Error::Configuration(
                    "Vertex AI needs an access token source".into(),
                ));
            }
            (None, None) => {
                return Err(Error::Configuration("Gemini API key is missing".into()));
            }
        };
        if let Some(v) = &self.vertex {
            for (what, value) in [("project", &v.project), ("location", &v.location)] {
                if !is_path_segment(value) {
                    return Err(Error::InvalidArgument(format!(
                        "invalid Vertex AI {what}: {value:?}"
                    )));
                }
            }
        }
        let default_base = match &self.vertex {
            Some(v) if v.location == "global" => "https://aiplatform.googleapis.com".to_owned(),
            Some(v) => format!("https://{}-aiplatform.googleapis.com", v.location),
            None => DEFAULT_BASE_URL.to_owned(),
        };
        let default_version = if self.vertex.is_some() {
            "v1"
        } else {
            DEFAULT_API_VERSION
        };
        let base_url = self.base_url.unwrap_or(default_base);
        let api_version = self
            .api_version
            .unwrap_or_else(|| default_version.to_owned());
        let model = normalize_model_name(&self.model)?;
        let http = Http::new(self.http, self.timeout, self.retry, api_error)?;
        Ok(Gemini {
            inner: Arc::new(Inner {
                model,
                auth,
                base_url: base_url.trim_end_matches('/').to_owned(),
                api_version: api_version.trim_matches('/').to_owned(),
                vertex: self.vertex,
                http,
                max_event_bytes: self.max_event_bytes,
            }),
        })
    }
}

/// Whether `s` is safe as one URL path segment.
fn is_path_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Strips a `models/` prefix and checks the name is safe in a URL path.
fn normalize_model_name(name: &str) -> Result<String> {
    let name = name.trim();
    let name = name.strip_prefix("models/").unwrap_or(name);
    let valid = is_path_segment(name);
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
        let resource = match &self.vertex {
            Some(v) => format!(
                "projects/{}/locations/{}/publishers/google/models/{model}",
                v.project, v.location
            ),
            None => format!("models/{model}"),
        };
        let method = if req.stream {
            "streamGenerateContent?alt=sse"
        } else {
            "generateContent"
        };
        let url = format!("{}/{}/{resource}:{method}", self.base_url, self.api_version);
        let body = serde_json::to_vec(&request_body(req)?)?;
        let request = self.http.post(url).body(body);
        let request = match &self.auth {
            Auth::ApiKey(key) => request.header("x-goog-api-key", &key.0),
            Auth::Token(source) => request.bearer_auth(source.access_token().await?),
        };
        self.http.send(request).await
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
        Err(_) => Error::Api {
            provider: PROVIDER,
            status,
            code: None,
            message: body_excerpt(body),
        },
    }
}

/// `content` without the function call ids adkit made up, since Gemini pairs
/// calls and responses by position when it gave no id itself, and without
/// state that belongs to another provider.
fn own_content(content: &Content) -> Content {
    let foreign = |p: &Part| state::is(p, state::OPENAI) || state::is(p, state::CLAUDE);
    let mut content = content.clone();
    content.parts.retain(|p| !(p.thought && foreign(p)));
    for part in &mut content.parts {
        if foreign(part) {
            part.thought_signature = None;
        }
        let id = match &mut part.data {
            PartData::FunctionCall(c) => &mut c.id,
            PartData::FunctionResponse(r) => &mut r.id,
            _ => continue,
        };
        if id
            .as_deref()
            .is_some_and(|i| i.starts_with(crate::agent::GENERATED_CALL_ID_PREFIX))
        {
            *id = None;
        }
    }
    content
}

/// The JSON body of a `generateContent` request.
fn request_body(req: &LlmRequest) -> Result<Value> {
    let mut body = Map::new();
    let contents: Vec<Content> = req.contents.iter().map(own_content).collect();
    body.insert("contents".into(), serde_json::to_value(contents)?);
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

fn stream_generate(inner: Arc<Inner>, req: LlmRequest) -> LlmResponseStream {
    let max = inner.max_event_bytes;
    let send = async move { inner.send(&req).await };
    sse_stream(send, max, GeminiStream(StreamAggregator::new()))
}

struct GeminiStream(StreamAggregator);

impl StreamHandler for GeminiStream {
    fn event(&mut self, data: &str) -> Result<Vec<LlmResponse>> {
        Ok(vec![handle_event(data, &mut self.0)?])
    }

    fn finish(self) -> Result<Vec<LlmResponse>> {
        Ok(self.0.finish().into_iter().collect())
    }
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
    fn only_ids_from_gemini_are_sent_back() {
        use crate::types::{FunctionCall, JsonObject, Part, Role};
        let call = |id| Part::function_call(FunctionCall::new("f", JsonObject::new()).with_id(id));
        let request = LlmRequest::new([Content::new(Role::Model, [call("adk-1"), call("g-1")])]);
        let body = request_body(&request).unwrap();
        let parts = &body["contents"][0]["parts"];
        assert_eq!(parts[0]["functionCall"].get("id"), None);
        assert_eq!(parts[1]["functionCall"]["id"], "g-1");
    }

    #[test]
    fn state_of_other_providers_is_left_out() {
        use crate::types::{FunctionCall, JsonObject, Role};
        let signed = |mut part: Part, thought, signature: &[u8]| {
            part.thought = thought;
            part.thought_signature = Some(signature.to_vec());
            part
        };
        let call = || Part::function_call(FunctionCall::new("f", JsonObject::new()));
        let request = LlmRequest::new([Content::new(
            Role::Model,
            [
                signed(Part::text("x"), true, b"{\"openai\":{}}"),
                signed(Part::text(""), true, b"{\"anthropic\":{}}"),
                signed(call(), false, b"{\"openai\":{}}"),
                signed(call(), false, b"gemini"),
            ],
        )]);
        let parts = &request_body(&request).unwrap()["contents"][0]["parts"];
        assert_eq!(parts.as_array().unwrap().len(), 2);
        assert_eq!(parts[0].get("thoughtSignature"), None);
        assert_ne!(parts[1].get("thoughtSignature"), None);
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
    fn thinking_level_is_sent() {
        let mut req = LlmRequest::new([Content::user("hi")]);
        req.config.thinking_config = Some(crate::model::ThinkingConfig {
            thinking_level: Some("LOW".into()),
            ..Default::default()
        });
        assert_eq!(
            request_body(&req).unwrap()["generationConfig"],
            json!({"thinkingConfig": {"thinkingLevel": "LOW"}})
        );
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
