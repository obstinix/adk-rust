//! Serving an agent over A2A: [`A2aExecutor`] and [`A2aServer`].

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ::a2a::event::{StreamResponse, TaskArtifactUpdateEvent, TaskStatusUpdateEvent};
use ::a2a::{
    A2AError, AgentCapabilities, AgentCard, AgentInterface, AgentSkill, Artifact, Message,
    Part as A2aPart, Role as A2aRole, TRANSPORT_PROTOCOL_HTTP_JSON, TRANSPORT_PROTOCOL_JSONRPC,
    TaskState, TaskStatus,
};
use a2a_server::agent_card::agent_card_router;
use a2a_server::jsonrpc::jsonrpc_router;
use a2a_server::rest::rest_router;
use a2a_server::{
    AgentExecutor, DefaultRequestHandler, ExecutorContext, InMemoryTaskStore, StaticAgentCard,
};
use futures::StreamExt;
use futures::stream::BoxStream;
use serde_json::Value;

use super::convert::{meta_key, to_a2a_parts, to_content};
use crate::agent::{Agent, RunConfig, StreamingMode};
use crate::runner::Runner;
use crate::session::Event;
use crate::types::Role;

type Meta = HashMap<String, Value>;

/// Runs an adkit [`Runner`] for each A2A request: an A2A
/// [`AgentExecutor`](a2a_server::AgentExecutor) for the official `a2a-rs`
/// server.
///
/// Each A2A context is one session: the session id is the context id and
/// the user id is the authenticated caller's name, or `A2A_USER_{context id}`.
/// For every complete event with content the executor sends an artifact
/// update with the event's parts; streamed fragments are sent as chunks of
/// one artifact. The task then ends:
///
/// - `input-required` when an event had a long-running function call (for
///   example a graph workflow's request for input), with those calls as the
///   status message. The client answers with a function response, or text,
///   in the same context.
/// - `failed` when the run failed or the model reported an error. Model
///   errors are described; other failures say only "agent run failed", and
///   the details go to the `tracing` log.
/// - `completed` otherwise.
///
/// Parts and metadata use ADK's conventions (`adk_type` on data parts,
/// `adk_author`, `adk_invocation_id`, ...), so ADK clients in other languages
/// can read the results.
#[derive(Clone, Debug)]
pub struct A2aExecutor {
    runner: Runner,
    streaming: StreamingMode,
}

impl A2aExecutor {
    /// An executor running `runner`'s agent, without model streaming.
    pub fn new(runner: Runner) -> Self {
        A2aExecutor {
            runner,
            streaming: StreamingMode::None,
        }
    }

    /// Sets the model streaming mode. With [`StreamingMode::Sse`], streaming
    /// A2A clients receive text as it is generated.
    pub fn streaming(mut self, mode: StreamingMode) -> Self {
        self.streaming = mode;
        self
    }
}

fn status_event(
    task_id: &str,
    context_id: &str,
    state: TaskState,
    message: Option<Message>,
    metadata: Option<Meta>,
) -> StreamResponse {
    StreamResponse::StatusUpdate(TaskStatusUpdateEvent {
        task_id: task_id.to_owned(),
        context_id: context_id.to_owned(),
        status: TaskStatus {
            state,
            message,
            timestamp: None,
        },
        metadata,
    })
}

fn agent_message(task_id: &str, context_id: &str, parts: Vec<A2aPart>) -> Message {
    let mut message = Message::new(A2aRole::Agent, parts);
    message.task_id = Some(task_id.to_owned());
    message.context_id = Some(context_id.to_owned());
    message
}

fn error_message(task_id: &str, context_id: &str, text: String) -> Message {
    let mut part = A2aPart::text(text);
    part.metadata = Some([(meta_key("is_error_message"), Value::Bool(true))].into());
    agent_message(task_id, context_id, vec![part])
}

/// ADK's per-event metadata.
fn event_meta(base: &Meta, event: &Event) -> Meta {
    let mut meta = base.clone();
    for (key, value) in [
        ("invocation_id", event.invocation_id.as_str()),
        ("author", event.author.as_str()),
        ("branch", event.branch.as_deref().unwrap_or_default()),
    ] {
        if !value.is_empty() {
            meta.insert(meta_key(key), Value::String(value.to_owned()));
        }
    }
    if let Some(usage) = &event.usage_metadata {
        if let Ok(v) = serde_json::to_value(usage) {
            meta.insert(meta_key("usage_metadata"), v);
        }
    }
    if let Some(code) = &event.error_code {
        meta.insert(meta_key("error_code"), Value::String(code.clone()));
    }
    if let Some(custom) = &event.custom_metadata {
        meta.insert(meta_key("custom_metadata"), Value::Object(custom.clone()));
    }
    meta
}

impl AgentExecutor for A2aExecutor {
    fn execute(
        &self,
        ctx: ExecutorContext,
    ) -> BoxStream<'static, Result<StreamResponse, A2AError>> {
        let runner = self.runner.clone();
        let config = RunConfig::default().streaming(self.streaming);
        Box::pin(async_stream::stream! {
            let (task_id, context_id) = ctx.task_info();
            let user_id = ctx
                .user
                .as_ref()
                .filter(|u| u.authenticated && !u.name.is_empty())
                .map(|u| u.name.clone())
                .unwrap_or_else(|| format!("A2A_USER_{context_id}"));
            let base: Meta = [
                (meta_key("app_name"), Value::String(runner.app_name().to_owned())),
                (meta_key("user_id"), Value::String(user_id.clone())),
                (meta_key("session_id"), Value::String(context_id.clone())),
            ]
            .into();
            let parts = ctx.message.as_ref().map(|m| m.parts.clone()).unwrap_or_default();
            let content = to_content(&parts, Role::User);

            yield Ok(status_event(&task_id, &context_id, TaskState::Working, None, Some(base.clone())));

            let mut events = runner.run_with_config(user_id, context_id.clone(), content, config);
            // The artifact that streamed fragments of each author go to.
            let mut streaming_artifact: HashMap<String, String> = HashMap::new();
            let mut input_required: Vec<A2aPart> = Vec::new();
            let mut failure: Option<(String, Meta)> = None;
            let mut escalate = false;
            while let Some(item) = events.next().await {
                let event = match item {
                    Ok(event) => event,
                    Err(e) => {
                        tracing::warn!(error = %e, task_id, "A2A agent run failed");
                        let message = error_message(&task_id, &context_id, "agent run failed".into());
                        yield Ok(status_event(&task_id, &context_id, TaskState::Failed, Some(message), Some(base.clone())));
                        return;
                    }
                };
                if event.author == "user" {
                    continue;
                }
                escalate |= event.actions.escalate;
                let meta = event_meta(&base, &event);
                if (event.error_code.is_some() || event.error_message.is_some()) && failure.is_none() {
                    let text = match (&event.error_code, &event.error_message) {
                        (Some(code), Some(msg)) => format!("llm error response (code {code}): {msg:?}"),
                        (Some(code), None) => format!("llm error response (code {code})"),
                        (None, msg) => format!("llm error response: {:?}", msg.as_deref().unwrap_or_default()),
                    };
                    failure = Some((text, meta.clone()));
                }
                let Some(content) = event.content.as_ref().filter(|c| !c.parts.is_empty()) else {
                    continue;
                };
                let long_running: &BTreeSet<String> = &event.long_running_tool_ids;
                let parts = to_a2a_parts(content, long_running);
                if !event.partial {
                    for (part, ours) in parts.iter().zip(&content.parts) {
                        let is_open_call = matches!(&ours.data, crate::types::PartData::FunctionCall(c)
                            if c.id.as_ref().is_some_and(|id| long_running.contains(id)));
                        if is_open_call {
                            input_required.push(part.clone());
                        }
                    }
                }
                let mut meta = meta;
                if event.partial {
                    // `lastChunk: false` does not survive serialization; ADK
                    // also marks fragments in metadata.
                    meta.insert(meta_key("partial"), Value::Bool(true));
                }
                let previous = streaming_artifact.get(&event.author).cloned();
                let artifact_id = previous.clone().unwrap_or_else(::a2a::new_artifact_id);
                if event.partial {
                    streaming_artifact.insert(event.author.clone(), artifact_id.clone());
                } else {
                    streaming_artifact.remove(&event.author);
                }
                yield Ok(StreamResponse::ArtifactUpdate(TaskArtifactUpdateEvent {
                    task_id: task_id.clone(),
                    context_id: context_id.clone(),
                    artifact: Artifact {
                        artifact_id,
                        name: None,
                        description: None,
                        parts,
                        metadata: Some(meta),
                        extensions: None,
                    },
                    append: Some(event.partial && previous.is_some()),
                    last_chunk: Some(!event.partial),
                    metadata: None,
                }));
            }

            let mut final_meta = base.clone();
            if escalate {
                final_meta.insert(meta_key("escalate"), Value::Bool(true));
            }
            let end = if let Some((text, mut meta)) = failure {
                meta.extend(final_meta);
                status_event(&task_id, &context_id, TaskState::Failed, Some(error_message(&task_id, &context_id, text)), Some(meta))
            } else if !input_required.is_empty() {
                let message = agent_message(&task_id, &context_id, input_required);
                status_event(&task_id, &context_id, TaskState::InputRequired, Some(message), Some(final_meta))
            } else {
                status_event(&task_id, &context_id, TaskState::Completed, None, Some(final_meta))
            };
            yield Ok(end);
        })
    }

    fn cancel(&self, ctx: ExecutorContext) -> BoxStream<'static, Result<StreamResponse, A2AError>> {
        let (task_id, context_id) = ctx.task_info();
        Box::pin(futures::stream::once(async move {
            Ok(status_event(
                &task_id,
                &context_id,
                TaskState::Canceled,
                None,
                None,
            ))
        }))
    }
}

/// An agent card for `agent` served at `base_url` by [`A2aServer`]: its name
/// and description, one skill describing it, text in and out, streaming, and
/// the JSON-RPC (`{base_url}/jsonrpc`) and HTTP+JSON (`{base_url}/rest`)
/// interfaces.
pub fn agent_card(agent: &dyn Agent, base_url: &str) -> AgentCard {
    let base = base_url.trim_end_matches('/');
    let description = if agent.description().is_empty() {
        format!("The {} agent.", agent.name())
    } else {
        agent.description().to_owned()
    };
    AgentCard {
        name: agent.name().to_owned(),
        description: description.clone(),
        version: "0.0.1".to_owned(),
        provider: None,
        capabilities: AgentCapabilities {
            streaming: Some(true),
            push_notifications: Some(false),
            extensions: None,
            extended_agent_card: None,
        },
        skills: vec![AgentSkill {
            id: agent.name().to_owned(),
            name: agent.name().to_owned(),
            description,
            tags: vec!["adkit".to_owned()],
            examples: None,
            input_modes: None,
            output_modes: None,
            security_requirements: None,
        }],
        default_input_modes: vec!["text/plain".to_owned()],
        default_output_modes: vec!["text/plain".to_owned()],
        supported_interfaces: vec![
            AgentInterface::new(format!("{base}/jsonrpc"), TRANSPORT_PROTOCOL_JSONRPC),
            AgentInterface::new(format!("{base}/rest"), TRANSPORT_PROTOCOL_HTTP_JSON),
        ],
        security_schemes: None,
        security_requirements: None,
        documentation_url: None,
        icon_url: None,
        signatures: None,
    }
}

/// An HTTP service exposing an agent over A2A, as an `axum` router.
///
/// Serves the JSON-RPC binding under `/jsonrpc`, the HTTP+JSON binding under
/// `/rest`, and the agent card at `/.well-known/agent-card.json`. Tasks are
/// kept in memory. For other task stores, authentication or routes, build
/// the router from the `a2a-server` crate with an [`A2aExecutor`].
///
/// ```no_run
/// # #[cfg(feature = "gemini")]
/// # #[tokio::main]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::a2a::A2aServer;
/// use adkit::prelude::*;
///
/// let agent = LlmAgent::builder("helper")
///     .model(Gemini::from_env("gemini-2.5-flash")?)
///     .build()?;
/// let runner = Runner::builder("helper_app", agent).build()?;
/// let app = A2aServer::new(runner, "http://localhost:8080").router();
/// let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await.unwrap();
/// axum::serve(listener, app).await.unwrap();
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "gemini"))]
/// # fn main() {}
/// ```
#[derive(Clone, Debug)]
pub struct A2aServer {
    executor: A2aExecutor,
    card: AgentCard,
}

impl A2aServer {
    /// A server for `runner`'s agent, reachable at `base_url`, with the card
    /// from [`agent_card`].
    pub fn new(runner: Runner, base_url: &str) -> Self {
        let card = agent_card(runner.agent().as_ref(), base_url);
        A2aServer {
            executor: A2aExecutor::new(runner),
            card,
        }
    }

    /// Replaces the agent card.
    pub fn card(mut self, card: AgentCard) -> Self {
        self.card = card;
        self
    }

    /// Sets the model streaming mode; see [`A2aExecutor::streaming`].
    pub fn streaming(mut self, mode: StreamingMode) -> Self {
        self.executor = self.executor.streaming(mode);
        self
    }

    /// The agent card.
    pub fn agent_card(&self) -> &AgentCard {
        &self.card
    }

    /// The routes.
    pub fn router(self) -> axum::Router {
        let handler = Arc::new(DefaultRequestHandler::new(
            self.executor,
            InMemoryTaskStore::new(),
        ));
        axum::Router::new()
            .nest("/jsonrpc", jsonrpc_router(handler.clone()))
            .nest("/rest", rest_router(handler))
            .merge(agent_card_router(Arc::new(StaticAgentCard::new(self.card))))
    }
}
