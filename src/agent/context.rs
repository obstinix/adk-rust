//! Execution contexts handed to agents, tools and callbacks.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::{BoxFuture, Shared};
use serde_json::Value;

use super::Agent;
use crate::artifact::{ArtifactKey, ArtifactService};
use crate::memory::{MemoryEntry, MemoryService};
use crate::platform::Platform;
use crate::plugin::Plugins;
use crate::session::{Event, EventActions, Session, SessionService};
use crate::tool::ToolConfirmation;
use crate::types::Content;
use crate::types::Part;
use crate::{Error, Result};

/// How model responses are delivered during a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StreamingMode {
    /// One complete response per model call.
    #[default]
    None,
    /// Partial responses as they are generated (server-sent events), followed
    /// by the complete response. Partial events are yielded to the caller but
    /// never stored in the session.
    Sse,
}

/// Settings for one [`Runner`](crate::runner::Runner) invocation.
///
/// ```
/// use adkit::agent::{RunConfig, StreamingMode};
///
/// let config = RunConfig::default()
///     .streaming(StreamingMode::Sse)
///     .max_llm_calls(20);
/// assert_eq!(config.max_llm_calls, 20);
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RunConfig {
    /// How model responses are delivered.
    pub streaming_mode: StreamingMode,
    /// Upper bound on model calls in one invocation (default 500), guarding
    /// against runaway tool loops. Exceeding it fails the run with
    /// [`Error::LimitExceeded`].
    pub max_llm_calls: u32,
}

impl Default for RunConfig {
    fn default() -> Self {
        RunConfig {
            streaming_mode: StreamingMode::None,
            max_llm_calls: 500,
        }
    }
}

impl RunConfig {
    /// Sets the streaming mode.
    pub fn streaming(mut self, mode: StreamingMode) -> Self {
        self.streaming_mode = mode;
        self
    }

    /// Sets the model-call limit.
    pub fn max_llm_calls(mut self, n: u32) -> Self {
        self.max_llm_calls = n;
        self
    }
}

/// The session being worked on during an invocation, shared between the
/// runner (which appends events) and agents (which read history and state).
///
/// The runner takes the session out while an append is in progress; agents
/// are suspended at that moment because the runner only appends between
/// polls of the agent's event stream.
#[derive(Clone)]
pub(crate) struct SessionHandle(Arc<Mutex<Option<Session>>>);

impl SessionHandle {
    pub(crate) fn new(session: Session) -> Self {
        SessionHandle(Arc::new(Mutex::new(Some(session))))
    }

    fn lock(&self) -> MutexGuard<'_, Option<Session>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn read<R>(&self, f: impl FnOnce(&Session) -> R) -> R {
        let guard = self.lock();
        let session = guard
            .as_ref()
            .expect("session is only taken out while the agent stream is suspended");
        f(session)
    }

    /// Appends through `service`, keeping the handle's session current.
    pub(crate) async fn append(&self, service: &dyn SessionService, event: Event) -> Result<Event> {
        let mut session = self
            .lock()
            .take()
            .ok_or_else(|| Error::InvalidArgument("concurrent append on one session".into()))?;
        let result = service.append_event(&mut session, event).await;
        *self.lock() = Some(session);
        result
    }
}

struct InvocationInner {
    invocation_id: String,
    session: SessionHandle,
    user_content: Option<Content>,
    run_config: RunConfig,
    platform: Platform,
    root: Arc<dyn Agent>,
    services: Services,
    ended: AtomicBool,
    llm_calls: AtomicU32,
    done: Shared<BoxFuture<'static, ()>>,
    done_flag: Arc<AtomicBool>,
}

/// The runner's optional services and plugins, shared by every invocation.
#[derive(Clone, Default)]
pub(crate) struct Services {
    pub(crate) artifacts: Option<Arc<dyn ArtifactService>>,
    pub(crate) memory: Option<Arc<dyn MemoryService>>,
    pub(crate) plugins: Plugins,
}

/// Fires the invocation's done signal when dropped.
pub(crate) struct DoneGuard {
    _tx: oneshot::Sender<()>,
    flag: Arc<AtomicBool>,
}

impl Drop for DoneGuard {
    fn drop(&mut self) {
        self.flag.store(true, Ordering::SeqCst);
    }
}

/// Everything an agent needs while it runs: the session, the current agent,
/// the invocation id and settings.
///
/// An invocation is one user turn: it starts with a user message and ends
/// when the root agent's event stream ends. Cloning is cheap.
#[derive(Clone)]
pub struct InvocationContext {
    inner: Arc<InvocationInner>,
    agent: Arc<dyn Agent>,
    branch: Option<String>,
    node_turn: Option<Arc<NodeTurn>>,
    resuming: Arc<[String]>,
}

/// What an agent sees when it runs as a graph workflow node: ADK's
/// `single_turn` mode. Its request holds the node's input, then only the
/// events of this activation, instead of the whole session history.
#[derive(Debug)]
pub(crate) struct NodeTurn {
    /// The node's input, sent as the user's message. Not stored.
    pub(crate) input: Option<Content>,
    /// Index of the first session event of this activation.
    pub(crate) history_start: usize,
}

impl fmt::Debug for InvocationContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InvocationContext")
            .field("invocation_id", &self.inner.invocation_id)
            .field("agent", &self.agent.name())
            .field("branch", &self.branch)
            .finish_non_exhaustive()
    }
}

impl InvocationContext {
    /// A new invocation context and the guard whose drop marks the
    /// invocation as done.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        invocation_id: String,
        session: SessionHandle,
        root: Arc<dyn Agent>,
        agent: Arc<dyn Agent>,
        user_content: Option<Content>,
        run_config: RunConfig,
        platform: Platform,
        services: Services,
    ) -> (Self, DoneGuard) {
        let (tx, rx) = oneshot::channel::<()>();
        let done = async move {
            let _ = rx.await;
        }
        .boxed()
        .shared();
        let done_flag = Arc::new(AtomicBool::new(false));
        let ctx = InvocationContext {
            inner: Arc::new(InvocationInner {
                invocation_id,
                session,
                user_content,
                run_config,
                platform,
                root,
                services,
                ended: AtomicBool::new(false),
                llm_calls: AtomicU32::new(0),
                done,
                done_flag: done_flag.clone(),
            }),
            agent,
            branch: None,
            node_turn: None,
            resuming: Arc::default(),
        };
        (
            ctx,
            DoneGuard {
                _tx: tx,
                flag: done_flag,
            },
        )
    }

    /// A context for running `agent` within the same invocation.
    pub fn with_agent(&self, agent: Arc<dyn Agent>) -> Self {
        InvocationContext {
            agent,
            ..self.clone()
        }
    }

    /// A context that continues from the agents named `authors`.
    pub(crate) fn resuming(&self, authors: Vec<String>) -> Self {
        InvocationContext {
            resuming: authors.into(),
            ..self.clone()
        }
    }

    /// Whether the user has just answered a function call made by `agent` or
    /// an agent below it. Agents that
    /// [resume their sub-agents](Agent::resumes_sub_agents) start there.
    pub fn resumes(&self, agent: &Arc<dyn Agent>) -> bool {
        self.resuming
            .iter()
            .any(|name| super::tree::find_agent(agent, name).is_some())
    }

    /// A context in which LLM agents run in a graph node's single turn.
    pub(crate) fn with_node_turn(&self, turn: NodeTurn) -> Self {
        InvocationContext {
            node_turn: Some(Arc::new(turn)),
            ..self.clone()
        }
    }

    /// The graph node turn this context runs in, if any.
    pub(crate) fn node_turn(&self) -> Option<&NodeTurn> {
        self.node_turn.as_deref()
    }

    /// A context whose events are recorded on `branch`.
    pub fn with_branch(&self, branch: impl Into<String>) -> Self {
        InvocationContext {
            branch: Some(branch.into()),
            ..self.clone()
        }
    }

    /// Id of this invocation.
    pub fn invocation_id(&self) -> &str {
        &self.inner.invocation_id
    }

    /// The agent currently running.
    pub fn agent(&self) -> &Arc<dyn Agent> {
        &self.agent
    }

    /// Name of the agent currently running.
    pub fn agent_name(&self) -> &str {
        self.agent.name()
    }

    /// The root of the agent tree being run.
    pub fn root_agent(&self) -> &Arc<dyn Agent> {
        &self.inner.root
    }

    /// Finds an agent by name anywhere in the agent tree.
    pub fn find_agent(&self, name: &str) -> Option<Arc<dyn Agent>> {
        super::tree::find_agent(&self.inner.root, name)
    }

    /// Counts a model call and returns the number made so far in this
    /// invocation.
    pub(crate) fn count_llm_call(&self) -> u32 {
        self.inner.llm_calls.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The branch events are recorded on, if any.
    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    /// The user message that started this invocation.
    pub fn user_content(&self) -> Option<&Content> {
        self.inner.user_content.as_ref()
    }

    /// Settings for this invocation.
    pub fn run_config(&self) -> &RunConfig {
        &self.inner.run_config
    }

    /// The clock and id source.
    pub fn platform(&self) -> &Platform {
        &self.inner.platform
    }

    /// Runs `f` with read access to the current session (state and events).
    /// Do not block inside `f`.
    pub fn with_session<R>(&self, f: impl FnOnce(&Session) -> R) -> R {
        self.inner.session.read(f)
    }

    /// A state value, including `app:`, `user:` and in-invocation `temp:` keys.
    pub fn state(&self, key: &str) -> Option<Value> {
        self.with_session(|s| s.state.get(key).cloned())
    }

    /// Application name of the session.
    pub fn app_name(&self) -> String {
        self.with_session(|s| s.app_name.clone())
    }

    /// User id of the session.
    pub fn user_id(&self) -> String {
        self.with_session(|s| s.user_id.clone())
    }

    /// Id of the session.
    pub fn session_id(&self) -> String {
        self.with_session(|s| s.id.clone())
    }

    /// A new event authored by the current agent, on the current branch.
    pub fn new_event(&self) -> Event {
        let mut event = Event::new(
            &self.inner.platform,
            &self.inner.invocation_id,
            self.agent.name(),
        );
        event.branch.clone_from(&self.branch);
        event
    }

    /// Resolves when the invocation stops: it finished, failed, or its event
    /// stream was dropped. Long-running tools and background tasks they
    /// spawn can await this to stop early (like Go's `ctx.Done()`).
    /// Work running directly inside the event stream is cancelled by the drop
    /// itself and does not need it.
    pub fn done(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        self.inner.done.clone()
    }

    /// Whether the invocation has stopped (see [`done`](Self::done)).
    pub fn is_done(&self) -> bool {
        self.inner.done_flag.load(Ordering::SeqCst)
    }

    pub(crate) fn plugins(&self) -> &Plugins {
        &self.inner.services.plugins
    }

    pub(crate) fn services(&self) -> &Services {
        &self.inner.services
    }

    /// The runner's artifact service, if one was configured.
    pub fn artifact_service(&self) -> Option<&Arc<dyn ArtifactService>> {
        self.inner.services.artifacts.as_ref()
    }

    /// The runner's memory service, if one was configured.
    pub fn memory_service(&self) -> Option<&Arc<dyn MemoryService>> {
        self.inner.services.memory.as_ref()
    }

    fn artifacts(&self) -> Result<&Arc<dyn ArtifactService>> {
        self.artifact_service().ok_or_else(|| {
            Error::Configuration("no artifact service is configured on the runner".into())
        })
    }

    fn artifact_key(&self, filename: String) -> ArtifactKey {
        self.with_session(|s| ArtifactKey::new(&s.app_name, &s.user_id, &s.id, filename))
    }

    /// Ends the invocation: agents stop at their next check.
    pub fn end_invocation(&self) {
        self.inner.ended.store(true, Ordering::SeqCst);
    }

    /// Whether [`end_invocation`](Self::end_invocation) was called.
    pub fn is_ended(&self) -> bool {
        self.inner.ended.load(Ordering::SeqCst)
    }
}

/// The context passed to tools and callbacks.
///
/// Reads see the session state plus changes made earlier through this
/// context. Writes ([`set_state`](Self::set_state), [`actions`](Self::actions))
/// are recorded in an [`EventActions`] that the agent attaches to the event
/// it emits next (for a tool, the function response event), so they are
/// applied and persisted together with that event.
///
/// One context type serves tools and every callback, as in ADK Go 2.x.
/// Cloning shares the recorded actions.
///
/// ```
/// use adkit::tool::{FunctionTool, ToolContext};
///
/// let visits = FunctionTool::new(
///     "count_visit",
///     "Counts a visit.",
///     |_: serde_json::Value, ctx: ToolContext| async move {
///         let visits = ctx.state("user:visits").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
///         ctx.set_state("user:visits", visits);
///         Ok(visits)
///     },
/// )?;
/// # Ok::<(), adkit::Error>(())
/// ```
#[derive(Clone)]
pub struct CallbackContext {
    invocation: InvocationContext,
    function_call_id: Option<String>,
    confirmation: Option<ToolConfirmation>,
    actions: Arc<Mutex<EventActions>>,
}

/// The context passed to tools. Same type as [`CallbackContext`].
pub type ToolContext = CallbackContext;

impl fmt::Debug for CallbackContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallbackContext")
            .field("invocation", &self.invocation)
            .field("function_call_id", &self.function_call_id)
            .finish_non_exhaustive()
    }
}

impl CallbackContext {
    pub(crate) fn new(invocation: InvocationContext, function_call_id: Option<String>) -> Self {
        CallbackContext {
            invocation,
            function_call_id,
            confirmation: None,
            actions: Arc::default(),
        }
    }

    pub(crate) fn with_confirmation(mut self, confirmation: Option<ToolConfirmation>) -> Self {
        self.confirmation = confirmation;
        self
    }

    fn lock(&self) -> MutexGuard<'_, EventActions> {
        self.actions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The invocation this context belongs to.
    pub fn invocation(&self) -> &InvocationContext {
        &self.invocation
    }

    /// Name of the agent currently running.
    pub fn agent_name(&self) -> &str {
        self.invocation.agent_name()
    }

    /// Id of the function call being executed (tools only).
    pub fn function_call_id(&self) -> Option<&str> {
        self.function_call_id.as_deref()
    }

    /// The user's answer, when this call runs again after a request for
    /// confirmation (tools only).
    pub fn tool_confirmation(&self) -> Option<&ToolConfirmation> {
        self.confirmation.as_ref()
    }

    /// Asks the user to confirm this tool call, from inside the tool. The
    /// turn ends; if the user agrees, the tool runs again with
    /// [`tool_confirmation`](Self::tool_confirmation) set. What this run of
    /// the tool returns stands in until then.
    ///
    /// Use it when the decision needs work, such as a price lookup.
    /// Otherwise [`FunctionTool::require_confirmation`] and
    /// [`require_confirmation_if`] are simpler.
    ///
    /// Fails with [`Error::InvalidArgument`] outside a tool call.
    ///
    /// [`FunctionTool::require_confirmation`]: crate::tool::FunctionTool::require_confirmation
    /// [`require_confirmation_if`]: crate::tool::FunctionTool::require_confirmation_if
    pub fn request_confirmation(&self, request: ToolConfirmation) -> Result<()> {
        let id = self.function_call_id.clone().ok_or_else(|| {
            Error::InvalidArgument("only a tool call can ask for confirmation".into())
        })?;
        self.lock().requested_tool_confirmations.insert(id, request);
        Ok(())
    }

    /// A state value: a change recorded through this context if any,
    /// otherwise the session's value.
    pub fn state(&self, key: &str) -> Option<Value> {
        if let Some(v) = self.lock().state_delta.get(key) {
            return Some(v.clone());
        }
        self.invocation.state(key)
    }

    /// Records a state change. Use `app:`, `user:` or `temp:` prefixes for
    /// other scopes (see [`session`](crate::session)).
    pub fn set_state(&self, key: impl Into<String>, value: impl Into<Value>) {
        self.lock().state_delta.insert(key.into(), value.into());
    }

    /// Runs `f` with mutable access to the recorded actions, e.g. to set
    /// `skip_summarization` or `escalate`.
    pub fn actions<R>(&self, f: impl FnOnce(&mut EventActions) -> R) -> R {
        f(&mut self.lock())
    }

    /// Saves `artifact` under `filename` in the current session (or for the
    /// user, if the name starts with `user:`), records the new version in the
    /// actions, and returns it.
    ///
    /// Fails with [`Error::Configuration`] if the runner has no artifact
    /// service.
    pub async fn save_artifact(&self, filename: impl Into<String>, artifact: Part) -> Result<i64> {
        let filename = filename.into();
        let service = self.invocation.artifacts()?.clone();
        let version = service
            .save_artifact(self.invocation.artifact_key(filename.clone()), artifact)
            .await?;
        self.lock().artifact_delta.insert(filename, version);
        Ok(version)
    }

    /// Loads an artifact visible to the current session: the given version,
    /// or the latest.
    pub async fn load_artifact(
        &self,
        filename: &str,
        version: Option<i64>,
    ) -> Result<Option<Part>> {
        let service = self.invocation.artifacts()?.clone();
        service
            .load_artifact(self.invocation.artifact_key(filename.to_owned()), version)
            .await
    }

    /// Names of the artifacts visible to the current session.
    pub async fn list_artifacts(&self) -> Result<Vec<String>> {
        let service = self.invocation.artifacts()?.clone();
        let (app, user, session) = self
            .invocation
            .with_session(|s| (s.app_name.clone(), s.user_id.clone(), s.id.clone()));
        service.list_artifact_keys(app, user, Some(session)).await
    }

    /// Searches the user's memory.
    ///
    /// Fails with [`Error::Configuration`] if the runner has no memory
    /// service.
    pub async fn search_memory(&self, query: impl Into<String>) -> Result<Vec<MemoryEntry>> {
        let service = self
            .invocation
            .memory_service()
            .ok_or_else(|| {
                Error::Configuration("no memory service is configured on the runner".into())
            })?
            .clone();
        let (app, user) = self
            .invocation
            .with_session(|s| (s.app_name.clone(), s.user_id.clone()));
        service.search_memory(app, user, query.into()).await
    }

    /// Takes the recorded actions, leaving none.
    pub(crate) fn take_actions(&self) -> EventActions {
        std::mem::take(&mut *self.lock())
    }
}
