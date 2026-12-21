//! [`AgentTool`]: an agent the model can call like a function.

use std::fmt;
use std::sync::Arc;

use futures::StreamExt;
use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::{Tool, ToolContext};
use crate::agent::{Agent, RunConfig};
use crate::model::FunctionDeclaration;
use crate::runner::Runner;
use crate::session::{InMemorySessionService, StateDelta, StateScope};
use crate::types::{Content, JsonObject, PartData};
use crate::{Error, Result};

/// Wraps an agent as a tool: the model calls it with a `request` string, the
/// agent runs to completion, and its final reply comes back as the tool
/// result.
///
/// Unlike a sub-agent reached by transfer, the wrapped agent does not take
/// over the conversation. It runs in a separate, temporary session that
/// starts with a copy of the caller's state (`temp:` values included) and an
/// empty history, so it sees only the request. State changes it makes are
/// copied back into the caller's session. The caller's runner plugins and
/// memory service apply to the nested run too; its artifact service does not
/// yet (ADK Python forwards artifacts to the caller's session). The result is the text of the
/// wrapped agent's last message (or its last error message), returned as
/// `{"result": "..."}`.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # fn main() -> adkit::Result<()> {
/// use adkit::agent::LlmAgent;
/// use adkit::testing::MockModel;
/// use adkit::tool::AgentTool;
///
/// let translator = LlmAgent::builder("translator")
///     .description("Translates text to French.")
///     .model(MockModel::new("mock"))
///     .build()?;
/// let assistant = LlmAgent::builder("assistant")
///     .model(MockModel::new("mock"))
///     .tool(AgentTool::new(translator)?)
///     .build()?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
#[derive(Clone)]
pub struct AgentTool {
    agent: Arc<dyn Agent>,
    skip_summarization: bool,
}

impl fmt::Debug for AgentTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AgentTool")
            .field("agent", &self.agent.name())
            .field("skip_summarization", &self.skip_summarization)
            .finish()
    }
}

impl AgentTool {
    /// A tool named after `agent`, described by its description.
    ///
    /// Fails if the agent tree has duplicate names.
    pub fn new(agent: impl Agent) -> Result<Self> {
        Self::shared(Arc::new(agent))
    }

    /// Like [`new`](Self::new) for an agent that is already shared.
    pub fn shared(agent: Arc<dyn Agent>) -> Result<Self> {
        super::validate_function_name(agent.name())?;
        crate::agent::validate_agent_tree(agent.as_ref())?;
        Ok(AgentTool {
            agent,
            skip_summarization: false,
        })
    }

    /// Returns the agent's reply to the user as is, without another model
    /// call to summarize it.
    #[must_use]
    pub fn skip_summarization(mut self, skip: bool) -> Self {
        self.skip_summarization = skip;
        self
    }
}

impl Tool for AgentTool {
    fn name(&self) -> &str {
        self.agent.name()
    }

    fn declaration(&self) -> FunctionDeclaration {
        FunctionDeclaration::new(self.agent.name(), self.agent.description()).with_parameters(
            json!({
                "type": "object",
                "properties": { "request": { "type": "string" } },
                "required": ["request"]
            }),
        )
    }

    fn run(&self, ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        Box::pin(async move {
            let request = match args.get("request") {
                Some(Value::String(s)) => s.clone(),
                _ => Value::Object(args.clone()).to_string(),
            };
            if self.skip_summarization {
                ctx.actions(|a| a.skip_summarization = true);
            }

            let invocation = ctx.invocation();
            let platform = invocation.platform().clone();
            let (mut state, user_id): (StateDelta, String) =
                invocation.with_session(|s| (s.state.clone(), s.user_id.clone()));
            for (k, v) in ctx.actions(|a| a.state_delta.clone()) {
                state.insert(k, v);
            }
            let temp: StateDelta = state
                .iter()
                .filter(|(k, _)| StateScope::of(k).0 == StateScope::Temp)
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();

            let service = Arc::new(InMemorySessionService::with_platform(platform.clone()));
            let mut create = crate::session::CreateSessionRequest::new(self.agent.name(), &user_id);
            create.state = state;
            let session =
                crate::session::SessionService::create_session(service.as_ref(), create).await?;

            let mut builder = Runner::builder_shared(self.agent.name(), self.agent.clone())
                .shared_session_service(service)
                .platform(platform);
            for plugin in invocation.plugins().to_vec() {
                builder = builder.shared_plugin(plugin);
            }
            if let Some(memory) = invocation.services().memory.clone() {
                builder = builder.shared_memory_service(memory);
            }
            let runner = builder.build()?;
            let config = RunConfig::default().max_llm_calls(invocation.run_config().max_llm_calls);
            let mut events =
                runner.run_internal(user_id, session.id, Content::user(request), config, temp);

            let mut last_content: Option<Content> = None;
            let mut last_error: Option<String> = None;
            while let Some(event) = events.next().await {
                let event = event?;
                if !event.actions.requested_tool_confirmations.is_empty() {
                    // The nested session ends with this call, so an answer
                    // would have nowhere to go.
                    return Err(Error::Configuration(format!(
                        "agent {:?} asked the user to confirm a tool call, which an agent called as a tool cannot do; make it a sub-agent",
                        self.agent.name()
                    )));
                }
                for (k, v) in &event.actions.state_delta {
                    ctx.set_state(k.clone(), v.clone());
                }
                if let Some(message) = event.error_message.clone() {
                    last_error = Some(message);
                }
                if event.content.is_some() {
                    last_content = event.content;
                }
            }

            let text = last_content
                .map(|c| {
                    c.parts
                        .iter()
                        .filter(|p| !p.thought)
                        .filter_map(|p| match &p.data {
                            PartData::Text(t) if !t.is_empty() => Some(t.clone()),
                            PartData::CodeExecutionResult(r) => r.output.clone(),
                            PartData::ExecutableCode(c) => Some(c.code.clone()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            if text.is_empty() {
                if let Some(error) = last_error {
                    return Ok(Value::String(error));
                }
            }
            Ok(Value::String(text))
        })
    }
}
