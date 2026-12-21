//! Conversation content: [`Content`], [`Part`] and function calls.
//!
//! These types mirror the Gemini `Content`/`Part` JSON shape (camelCase field
//! names, binary data as base64 strings), which is also what ADK stores in
//! session events. Binary data is written as standard base64 and read as
//! either standard or URL-safe base64, with or without padding.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A JSON object, used for function arguments and responses.
pub type JsonObject = Map<String, Value>;

/// Who produced a [`Content`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Role {
    /// The end user, or function responses sent back to the model.
    User,
    /// The model.
    Model,
}

/// A message: an ordered list of [`Part`]s with an optional [`Role`].
///
/// ```
/// use adkit::types::{Content, Part, Role};
///
/// let png = vec![0x89, 0x50, 0x4e, 0x47];
/// let message = Content::new(
///     Role::User,
///     [Part::text("What is this?"), Part::inline_data("image/png", png)],
/// );
/// assert_eq!(message.text(), "What is this?");
/// assert_eq!(Content::user("Hi").role, Some(Role::User));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    /// Who produced this content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// The parts of the message, in order.
    #[serde(default, deserialize_with = "null_as_default")]
    pub parts: Vec<Part>,
}

impl Content {
    /// Content with the given role and parts.
    pub fn new(role: Role, parts: impl IntoIterator<Item = Part>) -> Self {
        Content {
            role: Some(role),
            parts: parts.into_iter().collect(),
        }
    }

    /// A user message with a single text part.
    pub fn user(text: impl Into<String>) -> Self {
        Content::new(Role::User, [Part::text(text)])
    }

    /// A model message with a single text part.
    pub fn model(text: impl Into<String>) -> Self {
        Content::new(Role::Model, [Part::text(text)])
    }

    /// The concatenated text of all non-thought text parts.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter(|p| !p.thought)
            .filter_map(Part::as_text)
            .collect()
    }

    /// The function calls in this content, in order.
    pub fn function_calls(&self) -> impl Iterator<Item = &FunctionCall> {
        self.parts.iter().filter_map(|p| match &p.data {
            PartData::FunctionCall(c) => Some(c),
            _ => None,
        })
    }

    /// The function responses in this content, in order.
    pub fn function_responses(&self) -> impl Iterator<Item = &FunctionResponse> {
        self.parts.iter().filter_map(|p| match &p.data {
            PartData::FunctionResponse(r) => Some(r),
            _ => None,
        })
    }
}

/// One piece of a [`Content`]: its payload ([`PartData`]) plus metadata.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// The payload. Exactly one kind per part.
    #[serde(flatten)]
    pub data: PartData,
    /// Whether this part is model reasoning ("thought") rather than answer.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "null_as_default"
    )]
    pub thought: bool,
    /// Opaque signature the model attaches to thoughts, to be sent back as is.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "base64_opt")]
    pub thought_signature: Option<Vec<u8>>,
}

impl Part {
    /// A part holding `data`, with no metadata.
    pub fn new(data: PartData) -> Self {
        Part {
            data,
            thought: false,
            thought_signature: None,
        }
    }

    /// A text part.
    pub fn text(text: impl Into<String>) -> Self {
        Part::new(PartData::Text(text.into()))
    }

    /// An inline binary part.
    pub fn inline_data(mime_type: impl Into<String>, data: impl Into<Vec<u8>>) -> Self {
        Part::new(PartData::InlineData(Blob {
            mime_type: mime_type.into(),
            data: data.into(),
            display_name: None,
        }))
    }

    /// A function call part.
    pub fn function_call(call: FunctionCall) -> Self {
        Part::new(PartData::FunctionCall(call))
    }

    /// A function response part.
    pub fn function_response(response: FunctionResponse) -> Self {
        Part::new(PartData::FunctionResponse(response))
    }

    /// The text, if this is a text part.
    pub fn as_text(&self) -> Option<&str> {
        match &self.data {
            PartData::Text(t) => Some(t),
            _ => None,
        }
    }
}

/// The payload of a [`Part`]. Serialized as a single camelCase key, e.g.
/// `{"text": "hi"}` or `{"functionCall": {...}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum PartData {
    /// Plain text.
    Text(String),
    /// Binary data carried inline.
    InlineData(Blob),
    /// A reference to binary data stored elsewhere.
    FileData(FileData),
    /// A request from the model to call a function.
    FunctionCall(FunctionCall),
    /// The result of a function call.
    FunctionResponse(FunctionResponse),
    /// Code the model generated for execution.
    ExecutableCode(ExecutableCode),
    /// The result of executing [`PartData::ExecutableCode`].
    CodeExecutionResult(CodeExecutionResult),
}

/// Inline binary data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blob {
    /// IANA media type, e.g. `image/png`.
    pub mime_type: String,
    /// The raw bytes (base64 on the wire).
    #[serde(with = "base64_bytes")]
    pub data: Vec<u8>,
    /// Optional display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

/// A reference to data stored at a URI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileData {
    /// The URI of the data.
    pub file_uri: String,
    /// IANA media type, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Optional display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

/// A function call requested by the model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionCall {
    /// Call id, used to match the [`FunctionResponse`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Name of the function to call.
    pub name: String,
    /// Arguments as a JSON object.
    #[serde(default, deserialize_with = "null_as_default")]
    pub args: JsonObject,
}

impl FunctionCall {
    /// A call to `name` with `args` and no id.
    pub fn new(name: impl Into<String>, args: JsonObject) -> Self {
        FunctionCall {
            id: None,
            name: name.into(),
            args,
        }
    }

    /// Sets the call id.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}

/// The result of a [`FunctionCall`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionResponse {
    /// Id of the call this answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Name of the function that was called.
    pub name: String,
    /// The result as a JSON object.
    #[serde(default, deserialize_with = "null_as_default")]
    pub response: JsonObject,
}

impl FunctionResponse {
    /// A response from `name` with no id.
    pub fn new(name: impl Into<String>, response: JsonObject) -> Self {
        FunctionResponse {
            id: None,
            name: name.into(),
            response,
        }
    }

    /// Sets the id of the call this answers.
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}

/// Code generated by the model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutableCode {
    /// Programming language, e.g. `PYTHON`.
    pub language: String,
    /// The source code.
    pub code: String,
}

/// The outcome of running [`ExecutableCode`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeExecutionResult {
    /// Outcome, e.g. `OUTCOME_OK`.
    pub outcome: String,
    /// Captured output, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

/// Deserializes `null` as `T::default()` (ADK Python may write `null` for
/// unset optional fields).
pub(crate) fn null_as_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn decode_base64(s: &str) -> Result<Vec<u8>, base64::DecodeError> {
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
    let trimmed = s.trim_end_matches('=');
    if trimmed.contains(['-', '_']) {
        URL_SAFE_NO_PAD.decode(trimmed)
    } else {
        STANDARD_NO_PAD.decode(trimmed)
    }
}

fn encode_base64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

mod base64_bytes {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::encode_base64(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        super::decode_base64(&s).map_err(serde::de::Error::custom)
    }
}

mod base64_opt {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match bytes {
            Some(b) => s.serialize_str(&super::encode_base64(b)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        match Option::<String>::deserialize(d)? {
            Some(s) => super::decode_base64(&s)
                .map(Some)
                .map_err(serde::de::Error::custom),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> JsonObject {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn text_part_serializes_as_single_key() {
        let p = Part::text("hello");
        assert_eq!(serde_json::to_value(&p).unwrap(), json!({"text": "hello"}));
    }

    #[test]
    fn content_round_trips_all_part_kinds() {
        let c = Content::new(
            Role::Model,
            [
                Part::text("a"),
                Part::inline_data("image/png", vec![0u8, 1, 2, 255]),
                Part::new(PartData::FileData(FileData {
                    file_uri: "gs://b/o".into(),
                    mime_type: Some("text/plain".into()),
                    display_name: None,
                })),
                Part::function_call(
                    FunctionCall::new("get_weather", obj(json!({"city": "Paris"}))).with_id("c1"),
                ),
                Part::function_response(
                    FunctionResponse::new("get_weather", obj(json!({"temp": 21}))).with_id("c1"),
                ),
                Part::new(PartData::ExecutableCode(ExecutableCode {
                    language: "PYTHON".into(),
                    code: "print(1)".into(),
                })),
                Part::new(PartData::CodeExecutionResult(CodeExecutionResult {
                    outcome: "OUTCOME_OK".into(),
                    output: Some("1".into()),
                })),
            ],
        );
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["role"], "model");
        assert_eq!(v["parts"][1]["inlineData"]["data"], "AAEC/w==");
        assert_eq!(v["parts"][3]["functionCall"]["args"]["city"], "Paris");
        let back: Content = serde_json::from_value(v).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn base64_accepts_url_safe_and_unpadded() {
        for encoded in ["AAEC/w==", "AAEC/w", "AAEC_w==", "AAEC_w"] {
            let p: Part =
                serde_json::from_value(json!({"inlineData": {"mimeType": "x/y", "data": encoded}}))
                    .unwrap();
            match p.data {
                PartData::InlineData(b) => assert_eq!(b.data, vec![0u8, 1, 2, 255], "{encoded}"),
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn thought_parts_are_excluded_from_text() {
        let mut thought = Part::text("thinking...");
        thought.thought = true;
        thought.thought_signature = Some(vec![9, 9]);
        let c = Content::new(Role::Model, [thought, Part::text("answer")]);
        assert_eq!(c.text(), "answer");
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["parts"][0]["thought"], true);
        assert_eq!(v["parts"][0]["thoughtSignature"], "CQk=");
        assert!(v["parts"][1].get("thought").is_none());
        assert_eq!(serde_json::from_value::<Content>(v).unwrap(), c);
    }

    #[test]
    fn nulls_are_tolerated() {
        let c: Content = serde_json::from_value(json!({
            "role": "user",
            "parts": [{"functionCall": {"name": "f", "args": null}, "thought": null, "thoughtSignature": null}]
        }))
        .unwrap();
        let call = c.function_calls().next().unwrap();
        assert!(call.args.is_empty());
        assert!(!c.parts[0].thought);

        let empty: Content = serde_json::from_value(json!({"parts": null})).unwrap();
        assert!(empty.parts.is_empty());
    }

    #[test]
    fn unknown_part_kind_is_an_error() {
        let r = serde_json::from_value::<Part>(json!({"somethingNew": {}}));
        assert!(r.is_err());
    }

    #[test]
    fn function_call_helpers() {
        let c = Content::new(
            Role::Model,
            [
                Part::text("x"),
                Part::function_call(FunctionCall::new("a", JsonObject::new())),
                Part::function_call(FunctionCall::new("b", JsonObject::new())),
            ],
        );
        let names: Vec<_> = c.function_calls().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(c.function_responses().count(), 0);
    }
}
