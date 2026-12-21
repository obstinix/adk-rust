//! [`Runner`]: runs an agent against a session.
//!
//! The runner is where an application meets its agents. It owns the root
//! agent and the services (sessions, artifacts, memory), runs the
//! [plugins](crate::plugin), and is the only part that writes to a session.
//!
//! [`Runner::ask`] returns the reply's text. [`Runner::run`] returns the
//! turn's events as a stream; read it to the end, because work that follows
//! the last event ([`Plugin::after_run`] and
//! [compaction](crate::compaction)) happens when the stream finishes.
//! Dropping it earlier cancels the turn.

use crate::compaction::CompactionConfig;
use std::fmt;
use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;

use crate::agent::run_traced;
use crate::agent::tree::{agent_to_resume, agent_to_run};
use crate::agent::{
    Agent, EventStream, InvocationContext, RunConfig, SessionHandle, validate_agent_tree,
};
use crate::agent::{OpenCalls, Services};
use crate::artifact::ArtifactService;
use crate::memory::MemoryService;
use crate::platform::Platform;
use crate::plugin::{Plugin, Plugins};
use crate::session::{
    CreateSessionRequest, Event, GetSessionRequest, InMemorySessionService, SessionKey,
    SessionService, StateDelta,
};
use crate::telemetry;
use crate::turns::Turns;
use crate::types::{Content, Role};
use crate::{Error, Result};

/// Runs an agent for one user turn at a time and keeps the session up to
/// date.
///
/// For each call to [`run`](Self::run) the runner loads (or creates) the
/// session, stores the user's message, picks the agent to answer (the root,
/// or the agent that took over through a transfer in an earlier turn and can
/// still transfer back up the tree), runs it, and stores every
/// complete event the agent produces **before** asking the agent for the
/// next one. Partial (streaming) events are passed through without being
/// stored. Every event is also yielded to the caller.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::agent::LlmAgent;
/// use adkit::runner::Runner;
/// use adkit::testing::MockModel;
///
/// let agent = LlmAgent::builder("assistant")
///     .model(MockModel::new("mock").reply_text("Hello!"))
///     .build()?;
/// let runner = Runner::builder("my_app", agent).build()?;
/// let reply = runner.ask("user-1", "session-1", "Hi").await?;
/// assert_eq!(reply, "Hello!");
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
///
/// A session has one turn at a time; see [`BusySession`] for what happens to
/// a second one.
#[derive(Clone)]
pub struct Runner {
    app_name: String,
    agent: Arc<dyn Agent>,
    session_service: Arc<dyn SessionService>,
    platform: Platform,
    auto_create_session: bool,
    services: Services,
    compaction: Option<CompactionConfig>,
    turns: Turns,
    busy_session: BusySession,
}

/// What [`Runner::run`] does when a turn is still running in the session.
///
/// Two turns at once would each miss what the other adds to the history and
/// overwrite its state. The runner and its clones know of each other's
/// turns; separate runners, or processes, on the same storage do not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum BusySession {
    /// Fail with [`Error::SessionBusy`] and store nothing.
    #[default]
    Reject,
    /// Wait for the turns before it, in order. A turn that is neither
    /// finished nor dropped keeps the others waiting, so do not hold on to an
    /// event stream while you wait for another turn of the same session.
    Wait,
}

impl fmt::Debug for Runner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runner")
            .field("app_name", &self.app_name)
            .field("agent", &self.agent.name())
            .finish_non_exhaustive()
    }
}

impl Runner {
    /// A builder for a runner of `agent` in application `app_name`. Uses an
    /// [`InMemorySessionService`] unless another is set.
    pub fn builder(app_name: impl Into<String>, agent: impl Agent) -> RunnerBuilder {
        Self::builder_shared(app_name, Arc::new(agent))
    }

    /// Like [`builder`](Self::builder) for an agent that is already shared.
    pub fn builder_shared(app_name: impl Into<String>, agent: Arc<dyn Agent>) -> RunnerBuilder {
        RunnerBuilder {
            app_name: app_name.into(),
            agent,
            session_service: None,
            platform: Platform::system(),
            auto_create_session: true,
            plugins: Vec::new(),
            artifacts: None,
            memory: None,
            compaction: None,
            busy_session: BusySession::default(),
        }
    }

    /// The application name.
    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    /// The root agent.
    pub fn agent(&self) -> &Arc<dyn Agent> {
        &self.agent
    }

    /// The artifact service, if configured.
    pub fn artifact_service(&self) -> Option<&Arc<dyn ArtifactService>> {
        self.services.artifacts.as_ref()
    }

    /// The memory service, if configured. Call
    /// [`MemoryService::add_session_to_memory`] on it to turn a finished
    /// session into memory.
    pub fn memory_service(&self) -> Option<&Arc<dyn MemoryService>> {
        self.services.memory.as_ref()
    }

    /// The session service in use.
    pub fn session_service(&self) -> &Arc<dyn SessionService> {
        &self.session_service
    }

    /// Runs one turn with default settings. See
    /// [`run_with_config`](Self::run_with_config).
    pub fn run(
        &self,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
        message: Content,
    ) -> EventStream {
        self.run_with_config(user_id, session_id, message, RunConfig::default())
    }

    /// Runs one turn: stores `message` as the user's event, runs the root
    /// agent and yields its events. The message's role is set to user.
    ///
    /// If the session does not exist it is created, unless automatic
    /// creation was turned off, in which case the stream fails with
    /// [`Error::SessionNotFound`]. Dropping the stream cancels the turn;
    /// events already yielded stay stored.
    pub fn run_with_config(
        &self,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
        message: Content,
        config: RunConfig,
    ) -> EventStream {
        self.run_internal(user_id, session_id, message, config, StateDelta::new())
    }

    /// Like `run_with_config`, recording `state_delta` on the user's event.
    pub(crate) fn run_internal(
        &self,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
        message: Content,
        config: RunConfig,
        state_delta: StateDelta,
    ) -> EventStream {
        let this = self.clone();
        let user_id = user_id.into();
        let session_id = session_id.into();
        let invocation_id = format!("e-{}", this.platform.new_id());
        let span =
            telemetry::invocation_span(&this.app_name, &user_id, &session_id, &invocation_id);
        let events = try_stream! {
            let key = SessionKey::new(&this.app_name, &user_id, session_id.trim());
            let _turn = match this.busy_session {
                BusySession::Wait => this.turns.begin(&key).await,
                BusySession::Reject => {
                    this.turns.try_begin(&key).ok_or_else(|| Error::SessionBusy {
                        session_id: session_id.clone(),
                    })?
                }
            };
            let session = this.load_session(&user_id, &session_id).await?;
            let handle = SessionHandle::new(session);
            let (agent_to_run, resuming) = handle.read(|s| {
                agent_to_resume(&this.agent, &s.events, &message)
                    .unwrap_or_else(|| (agent_to_run(&this.agent, &s.events), Vec::new()))
            });
            let unknown = message.function_responses().find_map(|r| r.id.as_ref());
            if let Some(id) = unknown.filter(|_| resuming.is_empty()) {
                Err(Error::InvalidArgument(format!(
                    "the message answers function call {id:?}, which is not in this session"
                )))?;
            }
            let new_context = |message: &Content| {
                let (ctx, done) = InvocationContext::new(
                    invocation_id.clone(),
                    handle.clone(),
                    this.agent.clone(),
                    agent_to_run.clone(),
                    Some(message.clone()),
                    config.clone(),
                    this.platform.clone(),
                    this.services.clone(),
                );
                (ctx.resuming(resuming.clone()), done)
            };

            let mut message = message;
            message.role = Some(Role::User);
            let (mut ctx, mut _done) = new_context(&message);
            if !this.services.plugins.is_empty() {
                let replaced = this.services.plugins.on_user_message(&ctx, message.clone()).await?;
                if replaced != message {
                    message = replaced;
                    message.role = Some(Role::User);
                    (ctx, _done) = new_context(&message);
                }
            }
            let mut user_event = Event::new(&this.platform, &invocation_id, "user").with_content(message);
            user_event.actions.state_delta = state_delta;
            handle.append(this.session_service.as_ref(), user_event).await?;

            if let Some(content) = this.services.plugins.before_run(&ctx).await? {
                let event = Event::new(&this.platform, &invocation_id, "model").with_content(content);
                yield handle.append(this.session_service.as_ref(), event).await?;
            } else {
                let mut events = run_traced(&agent_to_run, ctx.clone());
                while let Some(event) = events.next().await {
                    let event = this.services.plugins.on_event(&ctx, event?).await?;
                    if event.partial {
                        yield event;
                    } else {
                        yield handle.append(this.session_service.as_ref(), event).await?;
                    }
                }
            }
            this.services.plugins.after_run(&ctx).await?;
            if let Some(config) = &this.compaction {
                // Best effort: the turn already succeeded.
                let events = handle.read(|s| s.events.clone());
                match config.compact(&events, &this.platform).await {
                    Ok(Some(summary)) => {
                        if let Err(e) = handle.append(this.session_service.as_ref(), summary).await {
                            tracing::warn!(error = %e, "could not store the compaction summary");
                        }
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!(error = %e, "event compaction failed"),
                }
            }
        };
        telemetry::instrument(Box::pin(events), span)
    }

    /// Runs one turn with a text message and returns the text of the last
    /// final response from an agent.
    ///
    /// Fails with [`Error::ModelError`] if that response is a model error
    /// (for example, a safety block), with [`Error::InputRequired`] if an
    /// agent waits for the user instead of replying, and with
    /// [`Error::InvalidResponse`] if no agent produced a final response.
    pub async fn ask(
        &self,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<String> {
        let mut events = self.run(user_id, session_id, Content::user(text));
        let mut last_final: Option<Event> = None;
        let mut open = OpenCalls::default();
        while let Some(event) = events.next().await {
            let event = event?;
            open.observe(&event);
            if event.author != "user"
                && event.is_final_response()
                && (event.content.is_some() || event.error_code.is_some())
            {
                last_final = Some(event);
            }
        }
        let event = last_final
            .ok_or_else(|| Error::InvalidResponse("no agent produced a final response".into()))?;
        let text = event.text();
        if text.is_empty() && !open.is_empty() {
            return Err(Error::InputRequired {
                agent: event.author,
                requests: open.into_ids().into_iter().collect(),
            });
        }
        if let Some(code) = event.error_code.filter(|c| !c.is_empty()) {
            return Err(Error::ModelError {
                code,
                message: event.error_message,
            });
        }
        Ok(text)
    }

    async fn load_session(
        &self,
        user_id: &str,
        session_id: &str,
    ) -> Result<crate::session::Session> {
        let key = SessionKey::new(&self.app_name, user_id, session_id);
        if let Some(session) = self
            .session_service
            .get_session(GetSessionRequest::new(key.clone()))
            .await?
        {
            return Ok(session);
        }
        if !self.auto_create_session {
            return Err(Error::SessionNotFound {
                app_name: key.app_name,
                user_id: key.user_id,
                session_id: key.session_id,
            });
        }
        self.session_service
            .create_session(
                CreateSessionRequest::new(&self.app_name, user_id).with_session_id(session_id),
            )
            .await
    }
}

/// Builds a [`Runner`].
#[must_use]
pub struct RunnerBuilder {
    app_name: String,
    agent: Arc<dyn Agent>,
    session_service: Option<Arc<dyn SessionService>>,
    platform: Platform,
    auto_create_session: bool,
    plugins: Vec<Arc<dyn Plugin>>,
    artifacts: Option<Arc<dyn ArtifactService>>,
    memory: Option<Arc<dyn MemoryService>>,
    compaction: Option<CompactionConfig>,
    busy_session: BusySession,
}

impl fmt::Debug for RunnerBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunnerBuilder")
            .field("app_name", &self.app_name)
            .finish_non_exhaustive()
    }
}

impl RunnerBuilder {
    /// Stores sessions in `service`.
    pub fn session_service(self, service: impl SessionService) -> Self {
        self.shared_session_service(Arc::new(service))
    }

    /// Stores sessions in a shared `service`.
    pub fn shared_session_service(mut self, service: Arc<dyn SessionService>) -> Self {
        self.session_service = Some(service);
        self
    }

    /// Takes invocation ids, event ids and timestamps from `platform`.
    pub fn platform(mut self, platform: Platform) -> Self {
        self.platform = platform;
        self
    }

    /// Adds a plugin. Plugins apply to every agent the runner runs, in the
    /// order added; see [`plugin`](crate::plugin).
    pub fn plugin(self, plugin: impl Plugin) -> Self {
        self.shared_plugin(Arc::new(plugin))
    }

    /// Adds a plugin that is already shared.
    pub fn shared_plugin(mut self, plugin: Arc<dyn Plugin>) -> Self {
        self.plugins.push(plugin);
        self
    }

    /// Stores artifacts in `service`, making them available to agents, tools
    /// and callbacks.
    pub fn artifact_service(self, service: impl ArtifactService) -> Self {
        self.shared_artifact_service(Arc::new(service))
    }

    /// Stores artifacts in a shared `service`.
    pub fn shared_artifact_service(mut self, service: Arc<dyn ArtifactService>) -> Self {
        self.artifacts = Some(service);
        self
    }

    /// Searches memory in `service`.
    pub fn memory_service(self, service: impl MemoryService) -> Self {
        self.shared_memory_service(Arc::new(service))
    }

    /// Searches memory in a shared `service`.
    pub fn shared_memory_service(mut self, service: Arc<dyn MemoryService>) -> Self {
        self.memory = Some(service);
        self
    }

    /// Compacts long sessions after each invocation (see
    /// [`compaction`](crate::compaction)).
    pub fn compaction(mut self, config: CompactionConfig) -> Self {
        self.compaction = Some(config);
        self
    }

    /// Whether [`Runner::run`] creates missing sessions (default: yes).
    pub fn auto_create_session(mut self, enabled: bool) -> Self {
        self.auto_create_session = enabled;
        self
    }

    /// What happens to a turn that starts while another one is running in
    /// its session (default: it fails).
    pub fn busy_session(mut self, policy: BusySession) -> Self {
        self.busy_session = policy;
        self
    }

    /// Builds the runner. Fails if `app_name` is empty or two agents in the
    /// tree share a name.
    pub fn build(self) -> Result<Runner> {
        if self.app_name.trim().is_empty() {
            return Err(Error::InvalidArgument("app_name must not be empty".into()));
        }
        validate_agent_tree(self.agent.as_ref())?;
        let platform = self.platform;
        let session_service = self
            .session_service
            .unwrap_or_else(|| Arc::new(InMemorySessionService::with_platform(platform.clone())));
        Ok(Runner {
            app_name: self.app_name,
            agent: self.agent,
            session_service,
            platform,
            auto_create_session: self.auto_create_session,
            services: Services {
                artifacts: self.artifacts,
                memory: self.memory,
                plugins: Plugins::new(self.plugins),
            },
            compaction: self.compaction,
            turns: Turns::default(),
            busy_session: self.busy_session,
        })
    }
}
