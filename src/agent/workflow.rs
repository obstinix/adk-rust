//! Workflow agents: deterministic orchestration of sub-agents.

use std::fmt;
use std::future::Future;
use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;

use super::{
    Agent, AgentCallback, CallbackContext, EventStream, InvocationContext, agent_callback,
    validate_agent_name, validate_agent_tree, with_agent_callbacks,
};
use crate::Result;
use crate::types::Content;

/// Runs its sub-agents one after another, in order, within the same
/// invocation.
///
/// Every sub-agent sees the session as left by the previous ones: the
/// previous agents' messages appear in its history (as quoted context, since
/// they come from another agent) and their state changes, such as values
/// stored with [`output_key`](super::LlmAgentBuilder::output_key), are visible
/// to it and to its instruction template. The sequence stops early if a
/// sub-agent fails or ends the invocation (for example, through a
/// before-agent callback that returns content).
///
/// ```
/// # #[cfg(feature = "testing")]
/// # fn main() -> adkit::Result<()> {
/// use adkit::agent::{LlmAgent, SequentialAgent};
/// use adkit::testing::MockModel;
///
/// let researcher = LlmAgent::builder("researcher")
///     .model(MockModel::new("mock"))
///     .instruction("Collect facts about the user's topic.")
///     .output_key("facts")
///     .build()?;
/// let writer = LlmAgent::builder("writer")
///     .model(MockModel::new("mock"))
///     .instruction("Write a short summary of these facts: {facts}")
///     .build()?;
/// let pipeline = SequentialAgent::builder("pipeline")
///     .sub_agent(researcher)
///     .sub_agent(writer)
///     .build()?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
#[derive(Clone)]
pub struct SequentialAgent {
    inner: Arc<SequentialInner>,
}

struct SequentialInner {
    name: String,
    description: String,
    sub_agents: Vec<Arc<dyn Agent>>,
    before_agent: Vec<AgentCallback>,
    after_agent: Vec<AgentCallback>,
}

impl fmt::Debug for SequentialAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SequentialAgent")
            .field("name", &self.inner.name)
            .field(
                "sub_agents",
                &self
                    .inner
                    .sub_agents
                    .iter()
                    .map(|a| a.name())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl SequentialAgent {
    /// A builder for a sequential agent named `name`.
    pub fn builder(name: impl Into<String>) -> SequentialAgentBuilder {
        SequentialAgentBuilder {
            name: name.into(),
            description: String::new(),
            sub_agents: Vec::new(),
            before_agent: Vec::new(),
            after_agent: Vec::new(),
        }
    }
}

impl Agent for SequentialAgent {
    fn name(&self) -> &str {
        &self.inner.name
    }

    fn description(&self) -> &str {
        &self.inner.description
    }

    fn sub_agents(&self) -> &[Arc<dyn Agent>] {
        &self.inner.sub_agents
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let inner = self.inner.clone();
        with_agent_callbacks(
            ctx,
            inner.before_agent.clone(),
            inner.after_agent.clone(),
            move |ctx| {
                Box::pin(try_stream! {
                    for sub in &inner.sub_agents {
                        if ctx.is_ended() {
                            break;
                        }
                        let mut events = sub.run(ctx.with_agent(sub.clone()));
                        while let Some(event) = events.next().await {
                            let mut event = event?;
                            if event.author.is_empty() {
                                event.author = sub.name().to_owned();
                            }
                            yield event;
                        }
                    }
                })
            },
        )
    }
}

/// Builds a [`SequentialAgent`].
#[must_use]
pub struct SequentialAgentBuilder {
    name: String,
    description: String,
    sub_agents: Vec<Arc<dyn Agent>>,
    before_agent: Vec<AgentCallback>,
    after_agent: Vec<AgentCallback>,
}

impl fmt::Debug for SequentialAgentBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SequentialAgentBuilder")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl SequentialAgentBuilder {
    /// Describes the agent.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Appends a sub-agent; sub-agents run in the order added.
    pub fn sub_agent(self, agent: impl Agent) -> Self {
        self.shared_sub_agent(Arc::new(agent))
    }

    /// Appends a sub-agent that is already shared.
    pub fn shared_sub_agent(mut self, agent: Arc<dyn Agent>) -> Self {
        self.sub_agents.push(agent);
        self
    }

    /// Runs before the sequence. Returning content skips the sequence, uses
    /// the content as the reply and ends the invocation.
    pub fn before_agent<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
    {
        self.before_agent.push(agent_callback(f));
        self
    }

    /// Runs after the last sub-agent. Returned content is emitted as an
    /// additional reply.
    pub fn after_agent<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
    {
        self.after_agent.push(agent_callback(f));
        self
    }

    /// Builds the agent. Fails if the name is invalid or two agents in the
    /// tree share a name.
    pub fn build(self) -> Result<SequentialAgent> {
        validate_agent_name(&self.name)?;
        let agent = SequentialAgent {
            inner: Arc::new(SequentialInner {
                name: self.name,
                description: self.description,
                sub_agents: self.sub_agents,
                before_agent: self.before_agent,
                after_agent: self.after_agent,
            }),
        };
        validate_agent_tree(&agent)?;
        Ok(agent)
    }
}
