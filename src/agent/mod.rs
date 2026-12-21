//! Agents: the [`Agent`] trait, [`LlmAgent`], the workflow agents
//! [`SequentialAgent`], [`ParallelAgent`] and [`LoopAgent`], and the
//! closure-based [`FnAgent`].
//!
//! An agent produces a stream of [`Event`]s. The
//! [`Runner`](crate::runner::Runner) drives that stream and stores each
//! complete event in the session before polling for the next one, so an agent
//! always sees its earlier events (for example, tool results) in history.
//! Run agents through a runner rather than calling [`Agent::run`] directly.

mod context;
mod custom;
mod llm;
pub(crate) mod tree;
mod workflow;

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;
use futures::future::BoxFuture;
use futures::stream::BoxStream;

pub(crate) use context::NodeTurn;
pub use context::{CallbackContext, InvocationContext, RunConfig, StreamingMode, ToolContext};
pub(crate) use context::{Services, SessionHandle};
pub use custom::FnAgent;
#[cfg(feature = "gemini")]
pub(crate) use llm::GENERATED_CALL_ID_PREFIX;
pub use llm::{BeforeModel, BeforeTool, IncludeContents, LlmAgent, LlmAgentBuilder, ToolCall};
pub use workflow::{
    LoopAgent, LoopAgentBuilder, ParallelAgent, ParallelAgentBuilder, SequentialAgent,
    SequentialAgentBuilder,
};

use crate::session::Event;
use crate::types::Content;
use crate::{Error, Result};

/// The stream of events an agent produces. Dropping it cancels the agent.
pub type EventStream = BoxStream<'static, Result<Event>>;

/// Something that takes part in a conversation by producing events.
///
/// The trait is object safe; agents are held as `Arc<dyn Agent>`.
pub trait Agent: Send + Sync + 'static {
    /// Unique name within the agent tree.
    fn name(&self) -> &str;

    /// What the agent does. Other agents read this when delegating.
    fn description(&self) -> &str {
        ""
    }

    /// Child agents.
    fn sub_agents(&self) -> &[Arc<dyn Agent>] {
        &[]
    }

    /// How this agent takes part in LLM-driven transfers between agents.
    ///
    /// `None` (the default) means the agent cannot transfer control itself,
    /// which is the case for workflow and custom agents; they can still be
    /// transferred *to*. [`LlmAgent`] returns its policy.
    fn transfer_policy(&self) -> Option<TransferPolicy> {
        None
    }

    /// Whether the agent can continue from one of its sub-agents (default:
    /// no).
    ///
    /// When the user answers a function call that a sub-agent made in an
    /// earlier turn, the runner runs the sub-agent, or this agent if it
    /// returns `true`. [`InvocationContext::resumes`] then tells which
    /// sub-agent to start from.
    fn resumes_sub_agents(&self) -> bool {
        false
    }

    /// Runs the agent. Events without an author are attributed to the agent.
    fn run(&self, ctx: InvocationContext) -> EventStream;
}

/// Where an agent that can transfer control may send it, besides its own
/// sub-agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TransferPolicy {
    /// May transfer back to its parent (when the parent can transfer too).
    pub allow_transfer_to_parent: bool,
    /// May transfer to its parent's other sub-agents.
    pub allow_transfer_to_peers: bool,
}

impl Default for TransferPolicy {
    fn default() -> Self {
        TransferPolicy {
            allow_transfer_to_parent: true,
            allow_transfer_to_peers: true,
        }
    }
}

/// A before/after-agent callback: returning content ends the agent with that
/// content as its reply.
pub(crate) type AgentCallback =
    Arc<dyn Fn(CallbackContext) -> BoxFuture<'static, Result<Option<Content>>> + Send + Sync>;

pub(crate) fn agent_callback<F, Fut>(f: F) -> AgentCallback
where
    F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
{
    Arc::new(move |ctx| Box::pin(f(ctx)))
}

/// Wraps an agent body with before/after-agent callbacks, as ADK's base agent
/// does:
///
/// - Plugins' before-agent hooks run first, then the agent's before
///   callbacks, in order. The first that returns content produces the
///   agent's only event and ends the invocation; the body does not run.
///   State changes made by callbacks that return nothing are emitted as an
///   event without content.
/// - After the body, unless the invocation was ended: plugins' after-agent
///   hooks, then the agent's after callbacks; the first content returned is
///   emitted as a final event.
pub(crate) fn with_agent_callbacks<B>(
    ctx: InvocationContext,
    before: Vec<AgentCallback>,
    after: Vec<AgentCallback>,
    body: B,
) -> EventStream
where
    B: FnOnce(InvocationContext) -> EventStream + Send + 'static,
{
    Box::pin(try_stream! {
        let cb_ctx = CallbackContext::new(ctx.clone(), None);
        let mut reply = ctx.plugins().before_agent(&cb_ctx).await?;
        if reply.is_none() {
            for cb in &before {
                reply = cb(cb_ctx.clone()).await?;
                if reply.is_some() {
                    break;
                }
            }
        }
        let actions = cb_ctx.take_actions();
        if let Some(content) = reply {
            let mut event = ctx.new_event().with_content(content);
            event.actions = actions;
            ctx.end_invocation();
            yield event;
            return;
        }
        if !actions.is_empty() {
            let mut event = ctx.new_event();
            event.actions = actions;
            yield event;
        }

        let mut events = body(ctx.clone());
        while let Some(event) = events.next().await {
            let mut event = event?;
            if event.author.is_empty() {
                event.author = ctx.agent_name().to_owned();
            }
            yield event;
        }

        if ctx.is_ended() {
            return;
        }
        let cb_ctx = CallbackContext::new(ctx.clone(), None);
        let mut reply = ctx.plugins().after_agent(&cb_ctx).await?;
        if reply.is_none() {
            for cb in &after {
                reply = cb(cb_ctx.clone()).await?;
                if reply.is_some() {
                    break;
                }
            }
        }
        let actions = cb_ctx.take_actions();
        if reply.is_some() || !actions.is_empty() {
            let mut event = ctx.new_event();
            event.content = reply;
            event.actions = actions;
            yield event;
        }
    })
}

/// The long-running calls that a run has made and not answered itself. If
/// any are left when it ends, it waits for the user.
#[derive(Debug, Default)]
pub(crate) struct OpenCalls(BTreeSet<String>);

impl OpenCalls {
    pub(crate) fn observe(&mut self, event: &Event) {
        if event.partial {
            return;
        }
        for id in event.function_responses().filter_map(|r| r.id.as_ref()) {
            self.0.remove(id);
        }
        self.0.extend(event.long_running_tool_ids.iter().cloned());
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn into_ids(self) -> BTreeSet<String> {
        self.0
    }
}

/// Runs `agent` inside an `invoke_agent` span, attributing its author-less
/// events to it.
pub(crate) fn run_traced(agent: &Arc<dyn Agent>, ctx: InvocationContext) -> EventStream {
    let name = agent.name().to_owned();
    let span = crate::telemetry::agent_span(&name);
    let events = agent.run(ctx).map(move |event| {
        event.map(|mut e| {
            if e.author.is_empty() {
                e.author.clone_from(&name);
            }
            e
        })
    });
    crate::telemetry::instrument(Box::pin(events), span)
}

/// Checks that `name` is a valid agent name: an identifier
/// (`[A-Za-z_][A-Za-z0-9_]*`) other than `user`.
pub(crate) fn validate_agent_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let ident = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !ident {
        return Err(Error::InvalidArgument(format!(
            "invalid agent name {name:?}: use letters, digits and '_', not starting with a digit"
        )));
    }
    if name == "user" {
        return Err(Error::InvalidArgument(
            "agent name \"user\" is reserved".into(),
        ));
    }
    Ok(())
}

/// Checks that every agent in the tree rooted at `root` has a distinct name.
pub(crate) fn validate_agent_tree(root: &dyn Agent) -> Result<()> {
    fn walk<'a>(agent: &'a dyn Agent, seen: &mut std::collections::HashSet<&'a str>) -> Result<()> {
        if !seen.insert(agent.name()) {
            return Err(Error::InvalidArgument(format!(
                "agent name {:?} is used more than once in the agent tree",
                agent.name()
            )));
        }
        for child in agent.sub_agents() {
            walk(child.as_ref(), seen)?;
        }
        Ok(())
    }
    walk(root, &mut std::collections::HashSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_names() {
        for ok in ["a", "assistant", "_x", "Agent_2"] {
            assert!(validate_agent_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "user", "2a", "a-b", "a b", "é"] {
            assert!(validate_agent_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn agent_is_object_safe() {
        fn takes(_: &dyn Agent) {}
        let _ = takes;
    }
}
