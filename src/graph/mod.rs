//! Graph workflows (ADK 2.0): nodes connected by edges, with routing,
//! joins, retries and human-in-the-loop pauses.
//!
//! A [`Workflow`] is an [`Agent`](crate::agent::Agent) built from
//! [`Node`]s. A run starts at [`START`] with the user's message text as
//! input. When a node finishes, its output becomes the input of the nodes its
//! outgoing edges lead to:
//!
//! - A plain edge ([`WorkflowBuilder::edge`]) is always followed.
//! - A routed edge ([`WorkflowBuilder::route`]) is followed when the node chose
//!   that route value (see [`NodeOutput::route`] and [`Event::routes`]).
//! - A default edge ([`WorkflowBuilder::default_route`]) is followed when no
//!   routed edge matched. Plain edges do not count as a match.
//!
//! If every outgoing edge is routed and none matches, that path of the
//! workflow stops there; this is a decision, not an error. Edges may form
//! loops.
//!
//! When a node leads to more than one node, those nodes run concurrently,
//! each on its own [branch](crate::session::Event::branch) so an LLM agent on
//! one branch does not see the others' messages. A join node
//! ([`WorkflowBuilder::join`]) waits until every node with an edge into it
//! has completed and receives their outputs as a JSON object keyed by node
//! name.
//!
//! # Outputs
//!
//! A node reports its output on one event ([`Event::output`]) and its route
//! choice on one event ([`Event::routes`]); a second of either fails the
//! workflow. Events a node yields are passed on (and persisted by the
//! [`Runner`](crate::runner::Runner)) as they are produced, before the next
//! node starts, so a node sees the state changes of the nodes before it.
//!
//! # Failures and retries
//!
//! A node that fails fails the workflow with [`Error::Node`], cancelling the
//! nodes still running, unless it has a [`RetryPolicy`]
//! ([`WorkflowBuilder::retry`]): it is then run again with the same input
//! after a backoff delay. Events from a failed attempt have already been
//! passed on and stay in the history. [`WorkflowBuilder::timeout`] fails a
//! node that takes too long with [`Error::Timeout`].
//!
//! # Human input
//!
//! A node pauses the workflow by yielding an event with a long-running
//! function call, usually made with [`NodeContext::request_input`] (or by an
//! [`AgentNode`]'s long-running tool). When nothing else can run, the
//! workflow saves its progress in session state and ends the turn. The
//! user's next message resumes it: a [`FunctionResponse`] whose id is the
//! request's interrupt id answers that request. When exactly one request is
//! open, a plain text reply answers it too. A reply that answers no open
//! request fails with [`Error::Workflow`] and leaves the workflow paused.
//!
//! What happens to an answered node depends on how it is configured:
//!
//! - By default the answer becomes the node's output and is handed to the
//!   nodes after it (plain and default edges only; routed edges need a route
//!   choice, which an answer does not carry). The node does not run again.
//! - With [`WorkflowBuilder::rerun_on_resume`] (always on for
//!   [`AgentNode`]s) the node runs again with the same input, and
//!   [`NodeContext::resumed_input`] returns the answer.
//!
//! A node with several open requests resumes once all of them are answered.
//! If the resumed run fails, the saved progress is kept and the same reply
//! can be sent again.
//!
//! ```
//! # #[cfg(feature = "testing")]
//! # fn main() -> adkit::Result<()> {
//! use adkit::graph::{FnNode, NodeOutput, START, Workflow};
//! use serde_json::json;
//!
//! let classify = FnNode::new("classify", |_ctx, input| async move {
//!     let urgent = input.as_str().unwrap_or("").contains("outage");
//!     Ok(NodeOutput::value(input).route(if urgent { "urgent" } else { "normal" }))
//! });
//! let page = FnNode::new("page_oncall", |_ctx, _input| async move {
//!     Ok(NodeOutput::value(json!("paged")))
//! });
//! let ticket = FnNode::new("file_ticket", |_ctx, _input| async move {
//!     Ok(NodeOutput::value(json!("ticket filed")))
//! });
//! let triage = Workflow::builder("triage")
//!     .node(classify)
//!     .node(page)
//!     .node(ticket)
//!     .edge(START, "classify")
//!     .route("classify", "urgent", "page_oncall")
//!     .default_route("classify", "file_ticket")
//!     .build()?;
//! # let _ = triage;
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "testing"))]
//! # fn main() {}
//! ```
//!
//! [`Event::output`]: crate::session::Event::output
//! [`Event::routes`]: crate::session::Event::routes
//! [`FunctionResponse`]: crate::types::FunctionResponse

mod agent_node;
mod scheduler;
mod workflow;

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_stream::try_stream;
use futures::FutureExt;
use futures::future::BoxFuture;
use serde_json::Value;

pub use agent_node::AgentNode;
pub use workflow::{Workflow, WorkflowBuilder};

use crate::agent::{EventStream, InvocationContext};
use crate::session::{Event, NodeInfo, StateDelta};
use crate::types::{Content, FunctionCall, JsonObject, Part, Role};
use crate::{Error, Result};

/// The name of the implicit node every workflow run starts from. Use it as
/// the source of the first edges.
pub const START: &str = "START";

/// The function name of the call [`NodeContext::request_input`] makes, as in
/// ADK.
pub const REQUEST_INPUT_FUNCTION: &str = "adk_request_input";

/// One step of a [`Workflow`].
///
/// A node receives its input (the output of the node that triggered it, the
/// user's message text for nodes after [`START`], or a JSON object of
/// predecessor outputs for a join) and yields events. At most one event may
/// carry an [`output`](crate::session::Event::output) and at most one may carry
/// [`routes`](crate::session::Event::routes). Events with no author, branch or
/// node info get the workflow's.
///
/// [`FnNode`] covers nodes that compute one result; [`AgentNode`] runs an
/// agent. Implement the trait for anything else.
pub trait Node: Send + Sync + 'static {
    /// The node's name: an identifier, unique within its workflow.
    fn name(&self) -> &str;

    /// Whether the node runs again, rather than handing the answer on, when
    /// the user answers its request for input. See the
    /// [module documentation](self#human-input).
    fn rerun_on_resume(&self) -> bool {
        false
    }

    /// Runs one activation of the node.
    fn run(&self, ctx: NodeContext, input: Value) -> EventStream;
}

/// What a node knows about its activation.
#[derive(Clone)]
pub struct NodeContext {
    invocation: InvocationContext,
    workflow: Arc<str>,
    node: Arc<str>,
    triggered_by: Arc<str>,
    attempt: u32,
    resumed: Arc<BTreeMap<String, Value>>,
    /// Index of the first session event of this activation (kept across a
    /// pause, so a rerun sees what it did before pausing).
    history_start: usize,
}

impl fmt::Debug for NodeContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeContext")
            .field("workflow", &self.workflow)
            .field("node", &self.node)
            .field("triggered_by", &self.triggered_by)
            .field("attempt", &self.attempt)
            .finish_non_exhaustive()
    }
}

impl NodeContext {
    /// The invocation the workflow runs in, on this activation's branch.
    pub fn invocation(&self) -> &InvocationContext {
        &self.invocation
    }

    /// The workflow's name.
    pub fn workflow_name(&self) -> &str {
        &self.workflow
    }

    /// This node's name.
    pub fn node_name(&self) -> &str {
        &self.node
    }

    /// The node whose completion started this activation ([`START`] for the
    /// first nodes).
    pub fn triggered_by(&self) -> &str {
        &self.triggered_by
    }

    /// Which attempt this is: 1, or more when a [`RetryPolicy`] reruns the
    /// node.
    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    /// The value of a session state key.
    pub fn state(&self, key: &str) -> Option<Value> {
        self.invocation.state(key)
    }

    /// The user's answer to the request with this interrupt id, when the node
    /// is rerun after a pause (see [`WorkflowBuilder::rerun_on_resume`]).
    pub fn resumed_input(&self, interrupt_id: &str) -> Option<&Value> {
        self.resumed.get(interrupt_id)
    }

    /// Whether this activation is a rerun after the user answered its
    /// requests.
    pub fn is_resumed(&self) -> bool {
        !self.resumed.is_empty()
    }

    /// Index of the first session event of this activation.
    pub(crate) fn history_start(&self) -> usize {
        self.history_start
    }

    /// A new event from this node: authored by the workflow, on this
    /// activation's branch, with this node's [`NodeInfo`].
    pub fn new_event(&self) -> Event {
        let mut event = self.invocation.new_event();
        event.node_info = Some(NodeInfo::new(format!("{}/{}", self.workflow, self.node)));
        event
    }

    /// An event asking the user for input. Yielding it pauses the workflow
    /// once nothing else can run (see the [module documentation](self#human-input)).
    ///
    /// The event carries an [`adk_request_input`](REQUEST_INPUT_FUNCTION)
    /// function call whose id, the interrupt id, is marked long-running. Its
    /// arguments are `interruptId`, `message` and, if set, `payload`.
    pub fn request_input(&self, request: RequestInput) -> Event {
        let id = request
            .interrupt_id
            .unwrap_or_else(|| self.invocation.platform().new_id());
        let mut args = JsonObject::new();
        args.insert("interruptId".into(), Value::String(id.clone()));
        args.insert("message".into(), Value::String(request.message));
        if let Some(payload) = request.payload {
            args.insert("payload".into(), payload);
        }
        let call = FunctionCall::new(REQUEST_INPUT_FUNCTION, args).with_id(id.clone());
        let mut event = self
            .new_event()
            .with_content(Content::new(Role::Model, [Part::function_call(call)]));
        event.long_running_tool_ids.insert(id);
        event
    }
}

/// A request for input from the user; see [`NodeContext::request_input`].
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct RequestInput {
    /// The interrupt id. Generated when `None`. Give a fixed id to a node
    /// that is rerun on resume, so it can find the answer with
    /// [`NodeContext::resumed_input`].
    pub interrupt_id: Option<String>,
    /// What to ask.
    pub message: String,
    /// Data to show alongside the question.
    pub payload: Option<Value>,
}

impl RequestInput {
    /// A request with this message.
    pub fn new(message: impl Into<String>) -> Self {
        RequestInput {
            message: message.into(),
            ..RequestInput::default()
        }
    }

    /// Sets the interrupt id.
    pub fn id(mut self, interrupt_id: impl Into<String>) -> Self {
        self.interrupt_id = Some(interrupt_id.into());
        self
    }

    /// Sets the payload.
    pub fn payload(mut self, payload: impl Into<Value>) -> Self {
        self.payload = Some(payload.into());
        self
    }
}

/// What an [`FnNode`] produced.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct NodeOutput {
    /// The output passed to the next nodes.
    pub output: Option<Value>,
    /// Chosen route values.
    pub routes: Vec<String>,
    /// A message to record in the history (visible to LLM agents).
    pub content: Option<Content>,
    /// State changes.
    pub state: StateDelta,
    /// A request for user input; when set, the node pauses instead of
    /// producing `output` and `routes`.
    pub request: Option<RequestInput>,
}

impl NodeOutput {
    /// Nothing: no output, routes, message or state change.
    pub fn new() -> Self {
        NodeOutput::default()
    }

    /// The given output.
    pub fn value(output: impl Into<Value>) -> Self {
        NodeOutput {
            output: Some(output.into()),
            ..NodeOutput::default()
        }
    }

    /// Asks the user for input; see [`NodeContext::request_input`].
    pub fn request_input(request: RequestInput) -> Self {
        NodeOutput {
            request: Some(request),
            ..NodeOutput::default()
        }
    }

    /// Adds a chosen route value.
    pub fn route(mut self, route: impl ToString) -> Self {
        self.routes.push(route.to_string());
        self
    }

    /// Sets the message.
    pub fn message(mut self, content: Content) -> Self {
        self.content = Some(content);
        self
    }

    /// Adds a state change.
    pub fn state(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.state.insert(key.into(), value.into());
        self
    }

    /// The event reporting this output, or `None` when there is nothing to
    /// report.
    fn into_event(self, ctx: &NodeContext) -> Option<Event> {
        let mut event = match self.request {
            Some(request) => ctx.request_input(request),
            None => {
                if self.output.is_none()
                    && self.routes.is_empty()
                    && self.content.is_none()
                    && self.state.is_empty()
                {
                    return None;
                }
                let mut event = ctx.new_event();
                event.output = self.output;
                event.routes = self.routes;
                event.content = self.content;
                event
            }
        };
        event.actions.state_delta.extend(self.state);
        Some(event)
    }
}

type NodeFn = dyn Fn(NodeContext, Value) -> BoxFuture<'static, Result<NodeOutput>> + Send + Sync;

/// A node that runs an async function once per activation and reports what
/// it returns as one event.
///
/// The function may also ask for user input with
/// [`NodeOutput::request_input`].
pub struct FnNode {
    name: String,
    rerun_on_resume: bool,
    f: Arc<NodeFn>,
}

impl fmt::Debug for FnNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FnNode")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl FnNode {
    /// A node named `name` that runs `f`.
    pub fn new<F, Fut>(name: impl Into<String>, f: F) -> Self
    where
        F: Fn(NodeContext, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<NodeOutput>> + Send + 'static,
    {
        FnNode {
            name: name.into(),
            rerun_on_resume: false,
            f: Arc::new(move |ctx, input| f(ctx, input).boxed()),
        }
    }

    /// Runs the function again, with [`NodeContext::resumed_input`] set,
    /// when the user answers its request for input. Without this, the answer
    /// becomes the node's output.
    pub fn rerun_on_resume(mut self, rerun: bool) -> Self {
        self.rerun_on_resume = rerun;
        self
    }
}

impl Node for FnNode {
    fn name(&self) -> &str {
        &self.name
    }

    fn rerun_on_resume(&self) -> bool {
        self.rerun_on_resume
    }

    fn run(&self, ctx: NodeContext, input: Value) -> EventStream {
        let f = self.f.clone();
        Box::pin(try_stream! {
            let output = f(ctx.clone(), input).await?;
            if let Some(event) = output.into_event(&ctx) {
                yield event;
            }
        })
    }
}

type RetryIf = dyn Fn(&Error) -> bool + Send + Sync;

/// How often, and how long apart, a failed node is run again.
///
/// The delay before retry `n` (counting from 1) is
/// `initial_delay * backoff_factor^(n-1)`, capped at `max_delay`, then
/// moved randomly by up to `jitter` times itself in either direction. The
/// defaults match ADK: 5 attempts in total, 1 s initial delay, 60 s cap,
/// factor 2, jitter 1.0.
#[derive(Clone)]
pub struct RetryPolicy {
    max_attempts: u32,
    initial_delay: Duration,
    max_delay: Duration,
    backoff_factor: f64,
    jitter: f64,
    retry_if: Option<Arc<RetryIf>>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            max_attempts: 5,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
            backoff_factor: 2.0,
            jitter: 1.0,
            retry_if: None,
        }
    }
}

impl fmt::Debug for RetryPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RetryPolicy")
            .field("max_attempts", &self.max_attempts)
            .field("initial_delay", &self.initial_delay)
            .field("max_delay", &self.max_delay)
            .field("backoff_factor", &self.backoff_factor)
            .field("jitter", &self.jitter)
            .finish_non_exhaustive()
    }
}

impl RetryPolicy {
    /// The default policy.
    pub fn new() -> Self {
        RetryPolicy::default()
    }

    /// Total number of attempts, including the first. 1 or less means no
    /// retries.
    pub fn max_attempts(mut self, n: u32) -> Self {
        self.max_attempts = n;
        self
    }

    /// Delay before the first retry.
    pub fn initial_delay(mut self, delay: Duration) -> Self {
        self.initial_delay = delay;
        self
    }

    /// Longest delay between attempts, before jitter.
    pub fn max_delay(mut self, delay: Duration) -> Self {
        self.max_delay = delay;
        self
    }

    /// How much longer each delay is than the one before.
    pub fn backoff_factor(mut self, factor: f64) -> Self {
        self.backoff_factor = factor;
        self
    }

    /// Random variation of each delay, as a fraction of it (0 for none).
    pub fn jitter(mut self, jitter: f64) -> Self {
        self.jitter = jitter;
        self
    }

    /// Retries only errors for which `f` returns `true`. By default every
    /// error is retried except [`Error::Workflow`], which reports a broken
    /// graph rule that a rerun would break again.
    pub fn retry_if(mut self, f: impl Fn(&Error) -> bool + Send + Sync + 'static) -> Self {
        self.retry_if = Some(Arc::new(f));
        self
    }

    /// Whether to retry after `failed_attempts` attempts have failed, the
    /// last with `error`.
    pub(crate) fn should_retry(&self, error: &Error, failed_attempts: u32) -> bool {
        if failed_attempts >= self.max_attempts {
            return false;
        }
        match &self.retry_if {
            Some(f) => f(error),
            None => !matches!(error, Error::Workflow(_)),
        }
    }

    /// The delay before the retry that follows `failed_attempts` failures.
    pub fn delay(&self, failed_attempts: u32) -> Duration {
        if failed_attempts == 0 {
            return Duration::ZERO;
        }
        let factor = if self.backoff_factor > 0.0 {
            self.backoff_factor
        } else {
            1.0
        };
        let mut delay = self.initial_delay.as_secs_f64();
        for _ in 1..failed_attempts {
            delay *= factor;
        }
        let max = self.max_delay.as_secs_f64();
        if max > 0.0 && delay > max {
            delay = max;
        }
        if self.jitter > 0.0 {
            delay += (random_unit() * 2.0 - 1.0) * self.jitter * delay;
        }
        Duration::try_from_secs_f64(delay.max(0.0)).unwrap_or(self.max_delay)
    }
}

/// A random number in `[0, 1)`.
fn random_unit() -> f64 {
    let bits = uuid::Uuid::new_v4().as_u128() as u64 >> 11;
    bits as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delays_back_off_and_cap() {
        let policy = RetryPolicy::new()
            .initial_delay(Duration::from_secs(1))
            .max_delay(Duration::from_secs(5))
            .backoff_factor(2.0)
            .jitter(0.0);
        let delays: Vec<u64> = (0..6).map(|n| policy.delay(n).as_secs()).collect();
        assert_eq!(delays, [0, 1, 2, 4, 5, 5]);
    }

    #[test]
    fn jitter_stays_within_bounds() {
        let policy = RetryPolicy::new()
            .initial_delay(Duration::from_secs(10))
            .jitter(0.5);
        for _ in 0..200 {
            let d = policy.delay(1).as_secs_f64();
            assert!((5.0..=15.0).contains(&d), "{d}");
        }
    }

    #[test]
    fn retry_decisions() {
        let policy = RetryPolicy::new().max_attempts(3);
        let other = Error::InvalidResponse("x".into());
        assert!(policy.should_retry(&other, 1));
        assert!(policy.should_retry(&other, 2));
        assert!(!policy.should_retry(&other, 3));
        assert!(!policy.should_retry(&Error::Workflow("x".into()), 1));
        assert!(!RetryPolicy::new().max_attempts(1).should_retry(&other, 1));
        let only_timeouts = RetryPolicy::new().retry_if(|e| matches!(e, Error::Timeout(_)));
        assert!(!only_timeouts.should_retry(&other, 1));
        assert!(only_timeouts.should_retry(&Error::Timeout(Duration::from_secs(1)), 1));
    }
}
