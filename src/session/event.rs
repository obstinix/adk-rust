//! [`Event`]: one entry in a session's history.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{FinishReason, LlmResponse, UsageMetadata};
use crate::platform::{Platform, Timestamp};
use crate::tool::ToolConfirmation;
use crate::types::{
    Content, FunctionCall, FunctionResponse, JsonObject, PartData, is_false, null_as_default,
};

/// Pending changes to session state, keyed by (possibly scope-prefixed) key.
///
/// See [`StateScope`](crate::session::StateScope) for the meaning of the
/// `app:`, `user:` and `temp:` prefixes.
pub type StateDelta = BTreeMap<String, Value>;

/// One entry in a session's history: a message from the user, a model
/// response, a tool result, or a control signal.
///
/// Every change to an agent's world travels inside an event. State changes are
/// not written directly; they are recorded in [`EventActions::state_delta`]
/// and applied when the event is appended to the session (see
/// [`SessionService::append_event`](crate::session::SessionService::append_event)).
///
/// The JSON form uses ADK's camelCase field names. Fields this version does
/// not model are ignored when reading.
///
/// ```
/// use adkit::{Content, Event, platform::Platform};
///
/// let event = Event::new(&Platform::system(), "turn-1", "assistant")
///     .with_content(Content::model("Your order has shipped."))
///     .with_state("order_status", "shipped");
///
/// assert_eq!(event.text(), "Your order has shipped.");
/// assert_eq!(event.actions.state_delta["order_status"], "shipped");
/// assert!(event.is_final_response());
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Event {
    /// Unique id of this event.
    #[serde(default)]
    pub id: String,
    /// Id of the invocation (one user turn) that produced this event.
    #[serde(default)]
    pub invocation_id: String,
    /// `"user"`, or the name of the agent that produced this event.
    #[serde(default)]
    pub author: String,
    /// Dot-separated path of agents (e.g. `root.fanout.worker_a`) used to keep
    /// parallel sub-agents from seeing each other's history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// When the event was created.
    #[serde(default)]
    pub timestamp: Timestamp,
    /// The message carried by the event, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Content>,
    /// `true` for a streaming fragment. Partial events are never persisted.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "null_as_default"
    )]
    pub partial: bool,
    /// Whether the model finished its turn (streaming responses).
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "null_as_default"
    )]
    pub turn_complete: bool,
    /// Whether the model's output was interrupted.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "null_as_default"
    )]
    pub interrupted: bool,
    /// Why the model stopped generating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<FinishReason>,
    /// Token counts reported by the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_metadata: Option<UsageMetadata>,
    /// The exact model version that produced the content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_version: Option<String>,
    /// Provider error code, if this event reports a model error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Provider error message, if this event reports a model error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Free-form metadata attached by the application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_metadata: Option<JsonObject>,
    /// Side effects and control signals.
    #[serde(default, deserialize_with = "null_as_default")]
    pub actions: EventActions,
    /// Ids of function calls in this event whose tools run in the background.
    #[serde(
        default,
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "null_as_default"
    )]
    pub long_running_tool_ids: BTreeSet<String>,
    /// The value a graph workflow node produced, passed to the nodes after it.
    /// See [`graph`](crate::graph).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    /// Route values a graph workflow node chose; outgoing edges labelled with
    /// one of them are followed. See [`graph`](crate::graph).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_default"
    )]
    pub routes: Vec<String>,
    /// Which graph workflow node produced the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_info: Option<NodeInfo>,
}

/// Identifies the graph workflow node that produced an [`Event`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct NodeInfo {
    /// `"{workflow}/{node}"`.
    #[serde(default)]
    pub path: String,
}

impl NodeInfo {
    /// Node info with the given path.
    pub fn new(path: impl Into<String>) -> Self {
        NodeInfo { path: path.into() }
    }
}

impl Event {
    /// An empty event with a fresh id and the current time from `platform`.
    pub fn new(
        platform: &Platform,
        invocation_id: impl Into<String>,
        author: impl Into<String>,
    ) -> Self {
        Event {
            id: platform.new_id(),
            invocation_id: invocation_id.into(),
            author: author.into(),
            branch: None,
            timestamp: platform.now(),
            content: None,
            partial: false,
            turn_complete: false,
            interrupted: false,
            finish_reason: None,
            usage_metadata: None,
            model_version: None,
            error_code: None,
            error_message: None,
            custom_metadata: None,
            actions: EventActions::default(),
            long_running_tool_ids: BTreeSet::new(),
            output: None,
            routes: Vec::new(),
            node_info: None,
        }
    }

    /// Copies the model output fields of `response` (content, partial,
    /// turn_complete, finish reason, usage, model version, error) into this
    /// event.
    pub fn with_llm_response(mut self, response: LlmResponse) -> Self {
        self.content = response.content;
        self.partial = response.partial;
        self.turn_complete = response.turn_complete;
        self.finish_reason = response.finish_reason;
        self.usage_metadata = response.usage_metadata;
        self.model_version = response.model_version;
        self.error_code = response.error_code;
        self.error_message = response.error_message;
        self
    }

    /// Sets the content.
    pub fn with_content(mut self, content: Content) -> Self {
        self.content = Some(content);
        self
    }

    /// Sets the branch.
    pub fn with_branch(mut self, branch: impl Into<String>) -> Self {
        self.branch = Some(branch.into());
        self
    }

    /// Marks the event as a streaming fragment.
    pub fn with_partial(mut self, partial: bool) -> Self {
        self.partial = partial;
        self
    }

    /// Sets the graph node output (see [`Event::output`]).
    pub fn with_output(mut self, output: impl Into<Value>) -> Self {
        self.output = Some(output.into());
        self
    }

    /// Adds a graph route value (see [`Event::routes`]).
    pub fn with_route(mut self, route: impl ToString) -> Self {
        self.routes.push(route.to_string());
        self
    }

    /// The route values the event chooses: [`Event::routes`] if set,
    /// otherwise those in [`EventActions::route`] (ADK Python's form), with
    /// numbers and booleans as text (`7`, `true`).
    pub fn route_values(&self) -> Vec<String> {
        fn text(v: &Value) -> Option<String> {
            match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                Value::Bool(b) => Some(b.to_string()),
                _ => None,
            }
        }
        if !self.routes.is_empty() {
            return self.routes.clone();
        }
        let mut values = Vec::new();
        match &self.actions.route {
            Some(Value::Array(items)) => values.extend(items.iter().filter_map(text)),
            Some(other) => values.extend(text(other)),
            None => {}
        }
        values
    }

    /// Records a state change to be applied when the event is appended.
    pub fn with_state(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.actions.state_delta.insert(key.into(), value.into());
        self
    }

    /// The concatenated text of the content's non-thought text parts.
    pub fn text(&self) -> String {
        self.content.as_ref().map(Content::text).unwrap_or_default()
    }

    /// The function calls in this event's content, in order.
    pub fn function_calls(&self) -> impl Iterator<Item = &FunctionCall> {
        self.content.iter().flat_map(Content::function_calls)
    }

    /// The function responses in this event's content, in order.
    pub fn function_responses(&self) -> impl Iterator<Item = &FunctionResponse> {
        self.content.iter().flat_map(Content::function_responses)
    }

    /// Whether the last part of the content is a code execution result,
    /// meaning the model still has to respond to it.
    pub fn has_trailing_code_execution_result(&self) -> bool {
        self.content
            .as_ref()
            .and_then(|c| c.parts.last())
            .is_some_and(|p| matches!(p.data, PartData::CodeExecutionResult(_)))
    }

    /// Whether this event is an agent's final, user-facing response for the
    /// turn.
    ///
    /// True when summarization is skipped or long-running tools are pending;
    /// when the event reports an error (and is neither partial nor carrying
    /// function calls); or when it has no function calls, no function
    /// responses, is not partial and does not end in a code execution result.
    /// With several agents in one invocation, each may produce one.
    pub fn is_final_response(&self) -> bool {
        if self.actions.skip_summarization || !self.long_running_tool_ids.is_empty() {
            return true;
        }
        let has_calls = self.function_calls().next().is_some();
        if self.error_code.as_deref().is_some_and(|c| !c.is_empty()) && !self.partial && !has_calls
        {
            return true;
        }
        !has_calls
            && self.function_responses().next().is_none()
            && !self.partial
            && !self.has_trailing_code_execution_result()
    }
}

/// Side effects and control signals carried by an [`Event`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EventActions {
    /// State changes to apply when the event is appended.
    #[serde(default, deserialize_with = "null_as_default")]
    pub state_delta: StateDelta,
    /// Artifacts saved by this event: file name to new version.
    #[serde(default, deserialize_with = "null_as_default")]
    pub artifact_delta: BTreeMap<String, i64>,
    /// If set, the model is not called again to summarize a tool result.
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "null_as_default"
    )]
    pub skip_summarization: bool,
    /// If set, control passes to the named agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_to_agent: Option<String>,
    /// If set, the agent asks its parent to stop (e.g. to end a loop).
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "null_as_default"
    )]
    pub escalate: bool,
    /// Tool calls that wait for the user's confirmation, by function call
    /// id. See [`Event::confirmation_requests`].
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "null_as_default"
    )]
    pub requested_tool_confirmations: BTreeMap<String, ToolConfirmation>,
    /// If set, this event summarizes earlier events (see
    /// [`compaction`](crate::compaction)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction: Option<EventCompaction>,
    /// A graph workflow node's route choice as ADK Python records it: a
    /// string, number or boolean, or a list of them. Graph workflows write
    /// their route choices both here and to [`Event::routes`] (ADK Go's
    /// form), so both runtimes can read them; see [`Event::route_values`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Value>,
}

/// A summary that stands in for the events between two timestamps when the
/// model's history is built.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct EventCompaction {
    /// Timestamp of the first summarized event.
    pub start_timestamp: Timestamp,
    /// Timestamp of the last summarized event.
    pub end_timestamp: Timestamp,
    /// The summary.
    pub compacted_content: Content,
}

impl EventCompaction {
    /// A summary of the events from `start` to `end`, inclusive.
    pub fn new(start: Timestamp, end: Timestamp, content: Content) -> Self {
        EventCompaction {
            start_timestamp: start,
            end_timestamp: end,
            compacted_content: content,
        }
    }
}

impl EventActions {
    /// Whether no action is set.
    pub fn is_empty(&self) -> bool {
        self == &EventActions::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{ManualClock, SequentialIds};
    use crate::types::{CodeExecutionResult, Part, Role};
    use serde_json::json;

    fn platform() -> Platform {
        Platform::new(
            ManualClock::new(Timestamp::from_secs_f64(10.0)),
            SequentialIds::new("e"),
        )
    }

    fn base() -> Event {
        Event::new(&platform(), "inv", "agent")
    }

    fn call() -> Part {
        Part::function_call(FunctionCall::new("f", JsonObject::new()))
    }

    fn response() -> Part {
        Part::function_response(FunctionResponse::new("f", JsonObject::new()))
    }

    #[test]
    fn new_uses_platform() {
        let e = base();
        assert_eq!(e.id, "e-1");
        assert_eq!(e.timestamp.as_secs_f64(), 10.0);
        assert_eq!(e.author, "agent");
    }

    // Truth table for is_final_response, following ADK Python's
    // `Event.is_final_response`.
    #[test]
    fn is_final_response_truth_table() {
        let text = || Content::model("hi");
        let cases: Vec<(&str, Event, bool)> = vec![
            ("empty event", base(), true),
            ("plain text", base().with_content(text()), true),
            (
                "partial text",
                base().with_content(text()).with_partial(true),
                false,
            ),
            (
                "function call",
                base().with_content(Content::new(Role::Model, [call()])),
                false,
            ),
            (
                "function response",
                base().with_content(Content::new(Role::User, [response()])),
                false,
            ),
            (
                "trailing code result",
                base().with_content(Content::new(
                    Role::Model,
                    [Part::new(PartData::CodeExecutionResult(
                        CodeExecutionResult {
                            outcome: "OUTCOME_OK".into(),
                            output: None,
                        },
                    ))],
                )),
                false,
            ),
            (
                "code result then text",
                base().with_content(Content::new(
                    Role::Model,
                    [
                        Part::new(PartData::CodeExecutionResult(CodeExecutionResult {
                            outcome: "OUTCOME_OK".into(),
                            output: None,
                        })),
                        Part::text("done"),
                    ],
                )),
                true,
            ),
            (
                "function response with skip_summarization",
                {
                    let mut e = base().with_content(Content::new(Role::User, [response()]));
                    e.actions.skip_summarization = true;
                    e
                },
                true,
            ),
            (
                "function call with long-running id",
                {
                    let mut e = base().with_content(Content::new(Role::Model, [call()]));
                    e.long_running_tool_ids.insert("c1".into());
                    e
                },
                true,
            ),
            (
                "error, not partial, no calls",
                {
                    let mut e = base();
                    e.error_code = Some("SAFETY".into());
                    e
                },
                true,
            ),
            (
                "error but partial",
                {
                    let mut e = base().with_partial(true);
                    e.error_code = Some("SAFETY".into());
                    e
                },
                false,
            ),
            (
                "error with function call",
                {
                    let mut e = base().with_content(Content::new(Role::Model, [call()]));
                    e.error_code = Some("X".into());
                    e
                },
                false,
            ),
            (
                "empty error code is not an error",
                {
                    let mut e = base().with_content(Content::new(Role::Model, [call()]));
                    e.error_code = Some(String::new());
                    e
                },
                false,
            ),
        ];
        for (name, event, expected) in cases {
            assert_eq!(event.is_final_response(), expected, "case: {name}");
        }
    }

    #[test]
    fn minimal_json_uses_defaults_and_skips_empty_fields() {
        let e = base();
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(
            v,
            json!({
                "id": "e-1",
                "invocationId": "inv",
                "author": "agent",
                "timestamp": 10.0,
                "actions": {"stateDelta": {}, "artifactDelta": {}}
            })
        );
        let back: Event = serde_json::from_value(v).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn graph_fields_use_adk_names() {
        let mut e = base()
            .with_output(json!({"n": 1}))
            .with_route("yes")
            .with_route(7);
        e.node_info = Some(NodeInfo::new("wf/a"));
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["output"], json!({"n": 1}));
        assert_eq!(v["routes"], json!(["yes", "7"]));
        assert_eq!(v["nodeInfo"], json!({"path": "wf/a"}));
        assert_eq!(serde_json::from_value::<Event>(v).unwrap(), e);
        // `null` reads as absent.
        let mut v = serde_json::to_value(base()).unwrap();
        v["output"] = Value::Null;
        v["routes"] = Value::Null;
        v["nodeInfo"] = Value::Null;
        assert_eq!(serde_json::from_value::<Event>(v).unwrap(), base());
    }

    #[test]
    fn with_llm_response_copies_model_fields() {
        let mut r = LlmResponse::text("hi");
        r.partial = true;
        r.usage_metadata = Some(UsageMetadata {
            total_token_count: Some(4),
            ..Default::default()
        });
        r.model_version = Some("m1".into());
        let e = base().with_llm_response(r);
        assert_eq!(e.text(), "hi");
        assert!(e.partial && e.turn_complete);
        assert!(e.finish_reason.as_ref().unwrap().is_stop());
        assert_eq!(e.model_version.as_deref(), Some("m1"));
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["finishReason"], "STOP");
        assert_eq!(v["usageMetadata"]["totalTokenCount"], 4);
        assert_eq!(v["modelVersion"], "m1");
    }

    #[test]
    fn helpers_extract_text_and_calls() {
        let e = base()
            .with_content(Content::new(
                Role::Model,
                [Part::text("a"), call(), Part::text("b")],
            ))
            .with_state("k", 1);
        assert_eq!(e.text(), "ab");
        assert_eq!(e.function_calls().count(), 1);
        assert_eq!(e.actions.state_delta["k"], json!(1));
        assert!(!e.actions.is_empty());
        assert!(EventActions::default().is_empty());
    }
}
