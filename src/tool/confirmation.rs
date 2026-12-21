//! Asking the user before a tool runs.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::session::Event;
use crate::types::{FunctionCall, FunctionResponse, JsonObject, Part, null_as_default};

/// The function name of the call that asks the user to confirm a tool call,
/// as in ADK.
pub const REQUEST_CONFIRMATION_FUNCTION: &str = "adk_request_confirmation";

/// The key of [`REQUEST_CONFIRMATION_FUNCTION`]'s arguments that holds the
/// tool call waiting for the answer.
const ORIGINAL_CALL: &str = "originalFunctionCall";
const CONFIRMATION: &str = "toolConfirmation";

/// A request to confirm a tool call, or the user's answer to it.
///
/// ```
/// use adkit::tool::ToolConfirmation;
///
/// let question = ToolConfirmation::request("Send 40 invoices?");
/// let answer = ToolConfirmation::answer(true);
/// assert!(!question.confirmed && answer.confirmed);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ToolConfirmation {
    /// What the user is asked.
    #[serde(default, deserialize_with = "null_as_default")]
    pub hint: String,
    /// Whether the user agreed.
    #[serde(default, deserialize_with = "null_as_default")]
    pub confirmed: bool,
    /// Data shown with the question, or sent with the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
}

impl ToolConfirmation {
    /// A question for the user.
    pub fn request(hint: impl Into<String>) -> Self {
        ToolConfirmation {
            hint: hint.into(),
            ..ToolConfirmation::default()
        }
    }

    /// An answer: `true` lets the tool run.
    pub fn answer(confirmed: bool) -> Self {
        ToolConfirmation {
            confirmed,
            ..ToolConfirmation::default()
        }
    }

    /// Adds data.
    #[must_use]
    pub fn with_payload(mut self, payload: impl Into<Value>) -> Self {
        self.payload = Some(payload.into());
        self
    }

    /// Reads an answer from a function response: the confirmation itself,
    /// or `{"response": …}` holding it as an object or as JSON text (the
    /// form ADK's web clients send).
    pub(crate) fn from_response(response: &JsonObject) -> Option<Self> {
        let wrapped = (response.len() == 1)
            .then(|| response.get("response"))
            .flatten();
        match wrapped {
            Some(Value::String(text)) => serde_json::from_str(text).ok(),
            Some(value) => serde_json::from_value(value.clone()).ok(),
            None => serde_json::from_value(Value::Object(response.clone())).ok(),
        }
    }
}

/// A tool call waiting for the user's decision; see
/// [`Event::confirmation_requests`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ConfirmationRequest {
    /// Id the answer must carry.
    pub id: String,
    /// The tool call to decide on.
    pub call: FunctionCall,
    /// What the user is asked.
    pub hint: String,
    /// Data to show with the question.
    pub payload: Option<Value>,
}

impl ConfirmationRequest {
    /// An answer that lets the tool run.
    pub fn approve(&self) -> Part {
        self.respond(ToolConfirmation::answer(true))
    }

    /// An answer that refuses the call. The model is told.
    pub fn reject(&self) -> Part {
        self.respond(ToolConfirmation::answer(false))
    }

    /// Any answer, for example an approval with a payload. Send it in the
    /// next user message; one message may answer several requests.
    pub fn respond(&self, answer: ToolConfirmation) -> Part {
        let response = match serde_json::to_value(answer) {
            Ok(Value::Object(map)) => map,
            _ => JsonObject::new(),
        };
        Part::function_response(
            FunctionResponse::new(REQUEST_CONFIRMATION_FUNCTION, response).with_id(&self.id),
        )
    }

    /// The function call that carries the request.
    pub(crate) fn to_part(&self) -> Part {
        let confirmation = ToolConfirmation {
            hint: self.hint.clone(),
            confirmed: false,
            payload: self.payload.clone(),
        };
        let mut args = JsonObject::new();
        args.insert(ORIGINAL_CALL.into(), json!(self.call));
        args.insert(CONFIRMATION.into(), json!(confirmation));
        Part::function_call(
            FunctionCall::new(REQUEST_CONFIRMATION_FUNCTION, args).with_id(&self.id),
        )
    }

    fn from_call(call: &FunctionCall) -> Option<Self> {
        if call.name != REQUEST_CONFIRMATION_FUNCTION {
            return None;
        }
        let original = serde_json::from_value(call.args.get(ORIGINAL_CALL)?.clone()).ok()?;
        let asked: ToolConfirmation = call
            .args
            .get(CONFIRMATION)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        Some(ConfirmationRequest {
            id: call.id.clone()?,
            call: original,
            hint: asked.hint,
            payload: asked.payload,
        })
    }
}

impl Event {
    /// The tool calls this event asks the user to confirm. Answer each with
    /// [`ConfirmationRequest::approve`] or
    /// [`reject`](ConfirmationRequest::reject) in the next user message.
    pub fn confirmation_requests(&self) -> Vec<ConfirmationRequest> {
        self.function_calls()
            .filter_map(ConfirmationRequest::from_call)
            .collect()
    }
}

/// The confirmation requests in `events` the user has not answered yet.
pub(crate) fn pending(events: &[Event]) -> Vec<ConfirmationRequest> {
    let mut open: Vec<ConfirmationRequest> = Vec::new();
    for event in events {
        for response in event.function_responses() {
            open.retain(|r| Some(&r.id) != response.id.as_ref());
        }
        open.extend(event.confirmation_requests());
    }
    open
}

/// Whether `part` belongs to the exchange with the user about a
/// confirmation, which models never see.
pub(crate) fn is_confirmation_part(part: &Part) -> bool {
    use crate::types::PartData;
    match &part.data {
        PartData::FunctionCall(c) => c.name == REQUEST_CONFIRMATION_FUNCTION,
        PartData::FunctionResponse(r) => r.name == REQUEST_CONFIRMATION_FUNCTION,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(v: Value) -> JsonObject {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn answers_are_read_in_every_form_adk_accepts() {
        let yes = |v| ToolConfirmation::from_response(&object(v)).map(|c| c.confirmed);
        assert_eq!(yes(json!({"confirmed": true})), Some(true));
        assert_eq!(yes(json!({"response": {"confirmed": true}})), Some(true));
        assert_eq!(
            yes(json!({"response": "{\"confirmed\": true, \"hint\": null}"})),
            Some(true)
        );
        assert_eq!(yes(json!({"confirmed": false})), Some(false));
        assert_eq!(yes(json!({"response": "yes"})), None);
        assert_eq!(yes(json!({"confirmed": "yes"})), None);
        assert_eq!(yes(json!({})), Some(false), "silence is not consent");
    }

    #[test]
    fn a_request_survives_the_trip_through_a_function_call() {
        let request = ConfirmationRequest {
            id: "c1".into(),
            call: FunctionCall::new("pay", object(json!({"amount": 3}))).with_id("t1"),
            hint: "Pay?".into(),
            payload: Some(json!({"limit": 5})),
        };
        let part = request.to_part();
        let crate::types::PartData::FunctionCall(call) = &part.data else {
            panic!()
        };
        assert_eq!(ConfirmationRequest::from_call(call), Some(request));
    }
}
