//! [`RemoteA2aAgent`]: an agent served elsewhere, called over A2A.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use ::a2a::event::StreamResponse;
use ::a2a::{
    A2AError, AgentCard, Message, Part as A2aPart, Role as A2aRole, SendMessageRequest,
    SendMessageResponse, Task, TaskState,
};
use a2a_client::A2AClientFactory;
use a2a_client::agent_card::AgentCardResolver;
use async_stream::try_stream;
use futures::StreamExt;
use serde_json::Value;
use tokio::sync::OnceCell;

use super::convert::{long_running_ids, to_a2a_parts, to_content};
use crate::agent::{Agent, EventStream, InvocationContext, StreamingMode, validate_agent_name};
use crate::session::Event;
use crate::types::{Content, Part, PartData, Role};
use crate::{Error, Result};

/// Custom metadata keys on events from a remote agent, as in ADK.
const TASK_ID: &str = "a2a:task_id";
const CONTEXT_ID: &str = "a2a:context_id";
const TASK_STATE: &str = "a2a:task_state";

fn a2a_error(e: A2AError) -> Error {
    Error::Transport(Box::new(e))
}

enum CardSource {
    Url(String),
    Card(Box<AgentCard>),
}

/// An agent that forwards the conversation to an agent served over the
/// Agent2Agent (A2A) protocol, such as one served with
/// [`A2aServer`](super::A2aServer) or by ADK in another language.
///
/// Each turn it sends what happened since its last reply (the user's
/// messages, and other agents' messages as quoted context) as one A2A
/// message, in the A2A context of its previous replies, so the remote agent
/// keeps one conversation per session. The remote agent's messages,
/// artifacts and status messages come back as events authored by this agent,
/// with the A2A task and context ids in their custom metadata (`a2a:task_id`,
/// `a2a:context_id`).
///
/// Text the remote agent sends in a `submitted` or `working` status update
/// is marked as a thought, as ADK does: it reports progress, and the answer
/// follows as an artifact.
///
/// When the remote task needs input, its open function calls become
/// long-running calls; the user's next message (a function response or text)
/// continues the same remote task. A failed remote task becomes an event with
/// error code `A2A_TASK_FAILED`.
///
/// Responses stream when the invocation's [`StreamingMode`] is
/// [`Sse`](StreamingMode::Sse) and the agent card allows it.
///
/// ```no_run
/// # #[tokio::main]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::a2a::RemoteA2aAgent;
/// use adkit::prelude::*;
///
/// let helper = RemoteA2aAgent::builder("helper")
///     .description("Answers questions about our products.")
///     .agent_card_url("http://localhost:8080")
///     .build()?;
/// let runner = Runner::builder("app", helper).build()?;
/// println!("{}", runner.ask("user", "session", "What do you sell?").await?);
/// # Ok(())
/// # }
/// ```
pub struct RemoteA2aAgent {
    name: String,
    description: String,
    card: Arc<CardCache>,
}

/// Where the agent card comes from, and the card once fetched.
struct CardCache {
    source: CardSource,
    card: OnceCell<Arc<AgentCard>>,
}

impl CardCache {
    /// The agent card, fetched on first use.
    async fn get(&self) -> Result<Arc<AgentCard>> {
        self.card
            .get_or_try_init(|| async {
                match &self.source {
                    CardSource::Card(card) => Ok(Arc::new((**card).clone())),
                    CardSource::Url(url) => AgentCardResolver::new(None)
                        .resolve(url)
                        .await
                        .map(Arc::new)
                        .map_err(a2a_error),
                }
            })
            .await
            .cloned()
    }
}

impl fmt::Debug for RemoteA2aAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteA2aAgent")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl RemoteA2aAgent {
    /// Starts building a remote agent named `name`.
    pub fn builder(name: impl Into<String>) -> RemoteA2aAgentBuilder {
        RemoteA2aAgentBuilder {
            name: name.into(),
            description: String::new(),
            source: None,
        }
    }
}

/// Builder for [`RemoteA2aAgent`].
#[must_use = "call build() to create the agent"]
pub struct RemoteA2aAgentBuilder {
    name: String,
    description: String,
    source: Option<CardSource>,
}

impl fmt::Debug for RemoteA2aAgentBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteA2aAgentBuilder")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl RemoteA2aAgentBuilder {
    /// Describes the agent (used by other agents deciding whom to transfer
    /// to).
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Fetches the agent card from `base_url`'s
    /// `/.well-known/agent-card.json` on first use.
    pub fn agent_card_url(mut self, base_url: impl Into<String>) -> Self {
        self.source = Some(CardSource::Url(base_url.into()));
        self
    }

    /// Uses this agent card.
    pub fn agent_card(mut self, card: AgentCard) -> Self {
        self.source = Some(CardSource::Card(Box::new(card)));
        self
    }

    /// Builds the agent. Fails if the name is not a valid agent name or no
    /// agent card source was set.
    pub fn build(self) -> Result<RemoteA2aAgent> {
        validate_agent_name(&self.name)?;
        let source = self.source.ok_or_else(|| {
            Error::InvalidArgument(format!(
                "remote agent {:?} needs an agent card or agent card URL",
                self.name
            ))
        })?;
        Ok(RemoteA2aAgent {
            name: self.name,
            description: self.description,
            card: Arc::new(CardCache {
                source,
                card: OnceCell::new(),
            }),
        })
    }
}

impl Agent for RemoteA2aAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let cache = self.card.clone();
        let name = self.name.clone();
        let stream = try_stream! {
            let card = cache.get().await?;
            let (parts, context_id, task_id) = outgoing(&ctx, &name);
            if parts.is_empty() {
                return;
            }
            let client = A2AClientFactory::builder()
                .build()
                .create_from_card(&card)
                .await
                .map_err(a2a_error)?;
            let mut message = Message::new(A2aRole::User, parts);
            message.message_id = ctx.platform().new_id();
            message.context_id = context_id;
            message.task_id = task_id;
            let request = SendMessageRequest {
                message,
                configuration: None,
                metadata: None,
                tenant: None,
            };
            let mut converter = Converter { ctx: ctx.clone(), seen_calls: BTreeSet::new() };
            let streaming = ctx.run_config().streaming_mode == StreamingMode::Sse
                && card.capabilities.streaming == Some(true);
            if streaming {
                let mut responses = client
                    .send_streaming_message(&request)
                    .await
                    .map_err(a2a_error)?;
                while let Some(response) = responses.next().await {
                    for event in converter.convert(response.map_err(a2a_error)?) {
                        yield event;
                    }
                }
            } else {
                let response = match client.send_message(&request).await.map_err(a2a_error)? {
                    SendMessageResponse::Task(task) => StreamResponse::Task(task),
                    SendMessageResponse::Message(message) => StreamResponse::Message(message),
                };
                for event in converter.convert(response) {
                    yield event;
                }
            }
        };
        Box::pin(stream)
    }
}

/// Parts to send, and the context and task to send them in.
fn outgoing(ctx: &InvocationContext, name: &str) -> (Vec<A2aPart>, Option<String>, Option<String>) {
    ctx.with_session(|session| {
        let events = &session.events;
        let last_reply = events.iter().rposition(|e| e.author == name);
        let meta = |key: &str| {
            last_reply
                .and_then(|i| events[i].custom_metadata.as_ref())
                .and_then(|m| m.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let context_id = meta(CONTEXT_ID);
        let task_id = (meta(TASK_STATE).as_deref() == Some("input_required"))
            .then(|| meta(TASK_ID))
            .flatten();
        let start = last_reply.map_or(0, |i| i + 1);
        let none = BTreeSet::new();
        let mut parts = Vec::new();
        for event in &events[start..] {
            let Some(content) = event.content.as_ref() else {
                continue;
            };
            if event.author == "user" {
                parts.extend(to_a2a_parts(content, &none));
            } else if event.author != name {
                parts.extend(to_a2a_parts(&as_context(&event.author, content), &none));
            }
        }
        (parts, context_id, task_id)
    })
}

/// Another agent's message as quoted context, as ADK presents it to remote
/// agents.
fn as_context(author: &str, content: &Content) -> Content {
    let mut parts = vec![Part::text("For context:")];
    for part in content.parts.iter().filter(|p| !p.thought) {
        parts.push(match &part.data {
            PartData::Text(text) => Part::text(format!("[{author}] said: {text}")),
            PartData::FunctionCall(call) => Part::text(format!(
                "[{author}] called tool {} with parameters: {}",
                call.name,
                Value::Object(call.args.clone())
            )),
            PartData::FunctionResponse(response) => Part::text(format!(
                "[{author}] {} tool returned result: {}",
                response.name,
                Value::Object(response.response.clone())
            )),
            _ => part.clone(),
        });
    }
    Content::new(Role::User, parts)
}

/// Turns A2A responses into events of one invocation.
struct Converter {
    ctx: InvocationContext,
    /// Function call ids already passed on, so a status message repeating
    /// them is not passed on twice.
    seen_calls: BTreeSet<String>,
}

fn state_name(state: &TaskState) -> &'static str {
    match state {
        TaskState::Submitted => "submitted",
        TaskState::Working => "working",
        TaskState::Completed => "completed",
        TaskState::Failed => "failed",
        TaskState::Canceled => "canceled",
        TaskState::InputRequired => "input_required",
        TaskState::Rejected => "rejected",
        TaskState::AuthRequired => "auth_required",
        TaskState::Unspecified => "unspecified",
    }
}

impl Converter {
    fn event(
        &mut self,
        parts: &[A2aPart],
        task_id: Option<&str>,
        context_id: Option<&str>,
        state: Option<&TaskState>,
    ) -> Event {
        let mut event = self.ctx.new_event();
        if !parts.is_empty() {
            let content = to_content(parts, Role::Model);
            // Tool results are app-authored, as in ADK.
            let role = if content
                .parts
                .iter()
                .all(|p| matches!(p.data, PartData::FunctionResponse(_)))
            {
                Role::User
            } else {
                Role::Model
            };
            event.content = Some(Content::new(role, content.parts));
        }
        event.long_running_tool_ids = long_running_ids(parts);
        if state == Some(&TaskState::InputRequired) && event.long_running_tool_ids.is_empty() {
            // A server that does not mark its calls: every call it shows is open.
            event.long_running_tool_ids = event
                .function_calls()
                .filter_map(|c| c.id.clone())
                .collect();
        }
        self.seen_calls
            .extend(event.function_calls().filter_map(|c| c.id.clone()));
        let mut meta = serde_json::Map::new();
        if let Some(id) = task_id {
            meta.insert(TASK_ID.into(), Value::String(id.to_owned()));
        }
        if let Some(id) = context_id {
            meta.insert(CONTEXT_ID.into(), Value::String(id.to_owned()));
        }
        if let Some(state) = state {
            meta.insert(TASK_STATE.into(), Value::String(state_name(state).into()));
        }
        if !meta.is_empty() {
            event.custom_metadata = Some(meta);
        }
        event
    }

    fn failed(&mut self, mut event: Event, message: Option<&Message>) -> Event {
        event.error_code = Some("A2A_TASK_FAILED".into());
        event.error_message = Some(
            message
                .and_then(Message::text)
                .unwrap_or("the remote task failed")
                .to_owned(),
        );
        event.content = None;
        event
    }

    /// The status message's parts worth passing on: for input-required, the
    /// calls not already seen.
    fn status_parts(&self, message: Option<&Message>) -> Vec<A2aPart> {
        let Some(message) = message else {
            return Vec::new();
        };
        message
            .parts
            .iter()
            .filter(|p| match super::convert::from_a2a_part(p).data {
                PartData::FunctionCall(call) => !call
                    .id
                    .as_ref()
                    .is_some_and(|id| self.seen_calls.contains(id)),
                _ => true,
            })
            .cloned()
            .collect()
    }

    fn task(&mut self, task: Task) -> Vec<Event> {
        let state = task.status.state.clone();
        if state == TaskState::Failed {
            let event = self.event(&[], Some(&task.id), Some(&task.context_id), Some(&state));
            return vec![self.failed(event, task.status.message.as_ref())];
        }
        // One event per artifact: the server sends one artifact per event.
        let mut events: Vec<Event> = task
            .artifacts
            .iter()
            .flatten()
            .filter(|a| !a.parts.is_empty())
            .map(|a| self.event(&a.parts, Some(&task.id), Some(&task.context_id), None))
            .collect();
        if state == TaskState::InputRequired {
            let parts = self.status_parts(task.status.message.as_ref());
            let mut event =
                self.event(&parts, Some(&task.id), Some(&task.context_id), Some(&state));
            if parts.is_empty() {
                event.content = None;
            }
            events.push(event);
        }
        events
    }

    fn convert(&mut self, response: StreamResponse) -> Vec<Event> {
        match response {
            StreamResponse::Message(message) => vec![self.event(
                &message.parts,
                message.task_id.as_deref(),
                message.context_id.as_deref(),
                None,
            )],
            StreamResponse::Task(task) => self.task(task),
            StreamResponse::ArtifactUpdate(update) => {
                if update.artifact.parts.is_empty() {
                    return Vec::new();
                }
                let partial = update.last_chunk == Some(false)
                    || update
                        .artifact
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("adk_partial"))
                        .and_then(Value::as_bool)
                        == Some(true);
                let mut event = self.event(
                    &update.artifact.parts,
                    Some(&update.task_id),
                    Some(&update.context_id),
                    None,
                );
                event.partial = partial;
                vec![event]
            }
            StreamResponse::StatusUpdate(update) => {
                let state = update.status.state.clone();
                let message = update.status.message.as_ref();
                let (task_id, context_id) = (
                    Some(update.task_id.as_str()),
                    Some(update.context_id.as_str()),
                );
                match state {
                    TaskState::Failed => {
                        let event = self.event(&[], task_id, context_id, Some(&state));
                        vec![self.failed(event, message)]
                    }
                    TaskState::InputRequired => {
                        let parts = self.status_parts(message);
                        let mut event = self.event(&parts, task_id, context_id, Some(&state));
                        if parts.is_empty() {
                            // Nothing new to show, but record the state so the
                            // next message continues this task.
                            event.content = None;
                        }
                        vec![event]
                    }
                    _ => {
                        let parts = message.map(|m| m.parts.clone()).unwrap_or_default();
                        if parts.is_empty() {
                            return Vec::new();
                        }
                        let mut event = self.event(&parts, task_id, context_id, Some(&state));
                        if matches!(state, TaskState::Submitted | TaskState::Working) {
                            // As in ADK: text of an unfinished task is progress,
                            // not the answer (which follows as an artifact).
                            if let Some(content) = event.content.as_mut() {
                                for part in &mut content.parts {
                                    if matches!(part.data, PartData::Text(_)) {
                                        part.thought = true;
                                    }
                                }
                            }
                        }
                        vec![event]
                    }
                }
            }
        }
    }
}
