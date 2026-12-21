//! Workflow agents: deterministic orchestration of sub-agents.

use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;
use futures::stream::select_all;

use super::{
    Agent, AgentCallback, CallbackContext, EventStream, InvocationContext, OpenCalls,
    agent_callback, validate_agent_name, validate_agent_tree, with_agent_callbacks,
};
use crate::Result;
use crate::types::Content;

/// What every workflow agent has: a name, sub-agents and agent callbacks.
struct Parts {
    name: String,
    description: String,
    sub_agents: Vec<Arc<dyn Agent>>,
    before_agent: Vec<AgentCallback>,
    after_agent: Vec<AgentCallback>,
}

impl Parts {
    fn new(name: String) -> Self {
        Parts {
            name,
            description: String::new(),
            sub_agents: Vec::new(),
            before_agent: Vec::new(),
            after_agent: Vec::new(),
        }
    }

    fn validate(&self, agent: &dyn Agent) -> Result<()> {
        validate_agent_name(&self.name)?;
        validate_agent_tree(agent)
    }
}

/// Runs `sub` traced, attributing its author-less events to it.
fn run_sub(sub: &Arc<dyn Agent>, ctx: InvocationContext) -> EventStream {
    super::run_traced(sub, ctx)
}

/// Builder methods shared by the workflow agent builders.
macro_rules! workflow_builder_methods {
    () => {
        /// Describes the agent.
        pub fn description(mut self, description: impl Into<String>) -> Self {
            self.parts.description = description.into();
            self
        }

        /// Adds a sub-agent.
        pub fn sub_agent(self, agent: impl Agent) -> Self {
            self.shared_sub_agent(Arc::new(agent))
        }

        /// Adds a sub-agent that is already shared.
        pub fn shared_sub_agent(mut self, agent: Arc<dyn Agent>) -> Self {
            self.parts.sub_agents.push(agent);
            self
        }

        /// Runs before the agent. Returning content skips the agent, uses the
        /// content as the reply and ends the invocation.
        pub fn before_agent<F, Fut>(mut self, f: F) -> Self
        where
            F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
        {
            self.parts.before_agent.push(agent_callback(f));
            self
        }

        /// Runs after the agent finishes. Returned content is emitted as an
        /// additional reply.
        pub fn after_agent<F, Fut>(mut self, f: F) -> Self
        where
            F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
        {
            self.parts.after_agent.push(agent_callback(f));
            self
        }
    };
}

fn debug_agent(f: &mut fmt::Formatter<'_>, kind: &str, parts: &Parts) -> fmt::Result {
    f.debug_struct(kind)
        .field("name", &parts.name)
        .field(
            "sub_agents",
            &parts
                .sub_agents
                .iter()
                .map(|a| a.name())
                .collect::<Vec<_>>(),
        )
        .finish_non_exhaustive()
}

// ---- SequentialAgent --------------------------------------------------------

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
    parts: Arc<Parts>,
}

impl fmt::Debug for SequentialAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_agent(f, "SequentialAgent", &self.parts)
    }
}

impl SequentialAgent {
    /// A builder for a sequential agent named `name`.
    pub fn builder(name: impl Into<String>) -> SequentialAgentBuilder {
        SequentialAgentBuilder {
            parts: Parts::new(name.into()),
        }
    }
}

impl Agent for SequentialAgent {
    fn name(&self) -> &str {
        &self.parts.name
    }

    fn description(&self) -> &str {
        &self.parts.description
    }

    fn sub_agents(&self) -> &[Arc<dyn Agent>] {
        &self.parts.sub_agents
    }

    fn resumes_sub_agents(&self) -> bool {
        true
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let parts = self.parts.clone();
        with_agent_callbacks(
            ctx,
            parts.before_agent.clone(),
            parts.after_agent.clone(),
            move |ctx| {
                Box::pin(try_stream! {
                    let start = parts.sub_agents.iter().position(|s| ctx.resumes(s)).unwrap_or(0);
                    for (i, sub) in parts.sub_agents.iter().enumerate().skip(start) {
                        if ctx.is_ended() {
                            break;
                        }
                        let ctx = if i == start { ctx.clone() } else { ctx.resuming(Vec::new()) };
                        let mut waiting = OpenCalls::default();
                        let mut events = run_sub(sub, ctx.with_agent(sub.clone()));
                        while let Some(event) = events.next().await {
                            let event = event?;
                            waiting.observe(&event);
                            yield event;
                        }
                        if !waiting.is_empty() {
                            break;
                        }
                    }
                })
            },
        )
    }
}

/// Builds a [`SequentialAgent`]. Sub-agents run in the order added.
#[must_use]
pub struct SequentialAgentBuilder {
    parts: Parts,
}

impl fmt::Debug for SequentialAgentBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_agent(f, "SequentialAgentBuilder", &self.parts)
    }
}

impl SequentialAgentBuilder {
    workflow_builder_methods!();

    /// Builds the agent. Fails if the name is invalid or two agents in the
    /// tree share a name.
    pub fn build(self) -> Result<SequentialAgent> {
        let agent = SequentialAgent {
            parts: Arc::new(self.parts),
        };
        agent.parts.validate(&agent)?;
        Ok(agent)
    }
}

// ---- ParallelAgent ----------------------------------------------------------

/// Runs its sub-agents concurrently, each on its own branch.
///
/// Sub-agent `x` of parallel agent `p` runs on branch `p.x` (appended to the
/// current branch, if any). Each sees the history that led to the fan-out
/// plus its own events, but not its siblings'. Session state is shared by all
/// branches: if two write the same key, the later write wins. Events are
/// yielded as they are produced, interleaved across branches.
///
/// If a sub-agent fails, the other branches are cancelled and the error is
/// returned. If a direct sub-agent escalates (for example, with
/// [`ExitLoopTool`](crate::tool::ExitLoopTool)), the remaining branches are
/// cancelled.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::agent::{LlmAgent, ParallelAgent};
/// # use adkit::testing::MockModel;
///
/// # let model = MockModel::new("mock");
/// let search = |name: &str| {
///     LlmAgent::builder(name)
///         .model(model.clone())
///         .output_key(name) // each branch writes its own state key
///         .build()
/// };
/// let research = ParallelAgent::builder("research")
///     .sub_agent(search("papers")?)
///     .sub_agent(search("news")?)
///     .build()?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
#[derive(Clone)]
pub struct ParallelAgent {
    parts: Arc<Parts>,
}

impl fmt::Debug for ParallelAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_agent(f, "ParallelAgent", &self.parts)
    }
}

impl ParallelAgent {
    /// A builder for a parallel agent named `name`.
    pub fn builder(name: impl Into<String>) -> ParallelAgentBuilder {
        ParallelAgentBuilder {
            parts: Parts::new(name.into()),
        }
    }
}

/// `base.segment`, or `segment` when there is no base branch.
fn sub_branch(base: Option<&str>, segment: &str) -> String {
    match base {
        Some(b) if !b.is_empty() => format!("{b}.{segment}"),
        _ => segment.to_owned(),
    }
}

impl Agent for ParallelAgent {
    fn name(&self) -> &str {
        &self.parts.name
    }

    fn description(&self) -> &str {
        &self.parts.description
    }

    fn sub_agents(&self) -> &[Arc<dyn Agent>] {
        &self.parts.sub_agents
    }

    fn resumes_sub_agents(&self) -> bool {
        true
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let parts = self.parts.clone();
        with_agent_callbacks(
            ctx,
            parts.before_agent.clone(),
            parts.after_agent.clone(),
            move |ctx| {
                Box::pin(try_stream! {
                    let direct: HashSet<String> = parts.sub_agents.iter().map(|a| a.name().to_owned()).collect();
                    let resumes = parts.sub_agents.iter().any(|s| ctx.resumes(s));
                    let running = parts.sub_agents.iter().filter(|s| !resumes || ctx.resumes(s));
                    let branches = running.map(|sub| {
                        let branch = sub_branch(ctx.branch(), &format!("{}.{}", parts.name, sub.name()));
                        run_sub(sub, ctx.with_agent(sub.clone()).with_branch(branch))
                    });
                    let mut merged = select_all(branches);
                    while let Some(event) = merged.next().await {
                        let event = event?;
                        let escalated = event.actions.escalate && direct.contains(&event.author);
                        yield event;
                        if escalated {
                            break;
                        }
                    }
                })
            },
        )
    }
}

/// Builds a [`ParallelAgent`].
#[must_use]
pub struct ParallelAgentBuilder {
    parts: Parts,
}

impl fmt::Debug for ParallelAgentBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_agent(f, "ParallelAgentBuilder", &self.parts)
    }
}

impl ParallelAgentBuilder {
    workflow_builder_methods!();

    /// Builds the agent. Fails if the name is invalid or two agents in the
    /// tree share a name.
    pub fn build(self) -> Result<ParallelAgent> {
        let agent = ParallelAgent {
            parts: Arc::new(self.parts),
        };
        agent.parts.validate(&agent)?;
        Ok(agent)
    }
}

// ---- LoopAgent --------------------------------------------------------------

/// Runs its sub-agents in order, repeatedly.
///
/// The loop ends when a sub-agent emits an event that escalates
/// ([`EventActions::escalate`](crate::session::EventActions::escalate), set
/// for example by [`ExitLoopTool`](crate::tool::ExitLoopTool)); after
/// `max_iterations` passes, if set; when a sub-agent fails; or when the
/// invocation is ended. On escalation, the escalating sub-agent finishes and
/// the rest of the pass is skipped.
///
/// Without `max_iterations` the loop only ends by escalation, so give LLM
/// sub-agents a way to escalate. The invocation-wide model-call limit
/// ([`RunConfig::max_llm_calls`](super::RunConfig)) still applies.
///
/// The loop also stops when a sub-agent waits for the user, and continues
/// from that sub-agent once the user has answered. Passes are then counted
/// from the start again.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::agent::{LlmAgent, LoopAgent};
/// use adkit::tool::ExitLoopTool;
/// # use adkit::testing::MockModel;
///
/// # let model = MockModel::new("mock");
/// let critic = LlmAgent::builder("critic")
///     .model(model)
///     .instruction("Improve the draft. Call exit_loop when nothing is left to improve.")
///     .tool(ExitLoopTool::new())
///     .build()?;
/// let polish = LoopAgent::builder("polish")
///     .sub_agent(critic)
///     .max_iterations(5)
///     .build()?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
#[derive(Clone)]
pub struct LoopAgent {
    parts: Arc<Parts>,
    max_iterations: Option<u32>,
}

impl fmt::Debug for LoopAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_agent(f, "LoopAgent", &self.parts)
    }
}

impl LoopAgent {
    /// A builder for a loop agent named `name`.
    pub fn builder(name: impl Into<String>) -> LoopAgentBuilder {
        LoopAgentBuilder {
            parts: Parts::new(name.into()),
            max_iterations: None,
        }
    }
}

impl Agent for LoopAgent {
    fn name(&self) -> &str {
        &self.parts.name
    }

    fn description(&self) -> &str {
        &self.parts.description
    }

    fn sub_agents(&self) -> &[Arc<dyn Agent>] {
        &self.parts.sub_agents
    }

    fn resumes_sub_agents(&self) -> bool {
        true
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let parts = self.parts.clone();
        let max_iterations = self.max_iterations;
        with_agent_callbacks(
            ctx,
            parts.before_agent.clone(),
            parts.after_agent.clone(),
            move |ctx| {
                Box::pin(try_stream! {
                    if parts.sub_agents.is_empty() {
                        return;
                    }
                    let mut start = parts.sub_agents.iter().position(|s| ctx.resumes(s)).unwrap_or(0);
                    let mut ctx = ctx;
                    let mut iteration: u32 = 0;
                    'passes: while max_iterations.is_none_or(|m| iteration < m) {
                        for sub in parts.sub_agents.iter().skip(start) {
                            if ctx.is_ended() {
                                break 'passes;
                            }
                            let mut escalated = false;
                            let mut waiting = OpenCalls::default();
                            let mut events = run_sub(sub, ctx.with_agent(sub.clone()));
                            while let Some(event) = events.next().await {
                                let event = event?;
                                escalated |= event.actions.escalate;
                                waiting.observe(&event);
                                yield event;
                            }
                            if escalated || !waiting.is_empty() {
                                break 'passes;
                            }
                            ctx = ctx.resuming(Vec::new());
                        }
                        start = 0;
                        iteration += 1;
                    }
                })
            },
        )
    }
}

/// Builds a [`LoopAgent`]. Sub-agents run in the order added.
#[must_use]
pub struct LoopAgentBuilder {
    parts: Parts,
    max_iterations: Option<u32>,
}

impl fmt::Debug for LoopAgentBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_agent(f, "LoopAgentBuilder", &self.parts)
    }
}

impl LoopAgentBuilder {
    workflow_builder_methods!();

    /// Stops after `n` passes over the sub-agents.
    pub fn max_iterations(mut self, n: u32) -> Self {
        self.max_iterations = Some(n);
        self
    }

    /// Builds the agent. Fails if the name is invalid or two agents in the
    /// tree share a name.
    pub fn build(self) -> Result<LoopAgent> {
        let agent = LoopAgent {
            parts: Arc::new(self.parts),
            max_iterations: self.max_iterations,
        };
        agent.parts.validate(&agent)?;
        Ok(agent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names() {
        assert_eq!(sub_branch(None, "p.a"), "p.a");
        assert_eq!(sub_branch(Some(""), "p.a"), "p.a");
        assert_eq!(sub_branch(Some("root.x"), "p.a"), "root.x.p.a");
    }
}
