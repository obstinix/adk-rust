//! [`LlmAgent`]: an agent driven by a language model.

mod confirm;
mod contents;
mod flow;
mod instructions;
mod transfer;

use std::fmt;
use std::future::Future;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::Value;

#[cfg(feature = "gemini")]
pub(crate) use contents::GENERATED_CALL_ID_PREFIX;
pub use contents::IncludeContents;

use super::{
    Agent, AgentCallback, CallbackContext, EventStream, InvocationContext, ToolContext,
    TransferPolicy, agent_callback, validate_agent_name, validate_agent_tree, with_agent_callbacks,
};
use crate::model::{GenerateConfig, LlmRequest, LlmResponse, Model};
use crate::tool::{Tool, Toolset};
use crate::types::{Content, JsonObject};
use crate::{Error, Result};

/// What a before-model callback decided.
#[derive(Debug)]
#[non_exhaustive]
// One value per model call; boxing the request would only complicate
// callbacks. (The size grows when serde_json's `preserve_order` is on.)
#[allow(clippy::large_enum_variant)]
pub enum BeforeModel {
    /// Call the model with this (possibly modified) request.
    Continue(LlmRequest),
    /// Skip the model and use this response instead.
    Respond(LlmResponse),
}

/// What a before-tool callback decided.
#[derive(Debug)]
#[non_exhaustive]
pub enum BeforeTool {
    /// Run the tool with this (possibly modified) call.
    Continue(ToolCall),
    /// Skip the tool and use this result instead.
    Respond(Value),
}

/// A function call about to be executed, as seen by tool callbacks.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ToolCall {
    /// Tool name.
    pub name: String,
    /// Function call id.
    pub id: Option<String>,
    /// Arguments from the model.
    pub args: JsonObject,
}

type ConfirmToolsFn = dyn Fn(&ToolCall) -> bool + Send + Sync;
type InstructionFn = dyn Fn(InvocationContext) -> BoxFuture<'static, Result<String>> + Send + Sync;
type BeforeModelFn =
    dyn Fn(CallbackContext, LlmRequest) -> BoxFuture<'static, Result<BeforeModel>> + Send + Sync;
type AfterModelFn =
    dyn Fn(CallbackContext, LlmResponse) -> BoxFuture<'static, Result<LlmResponse>> + Send + Sync;
type BeforeToolFn =
    dyn Fn(ToolContext, ToolCall) -> BoxFuture<'static, Result<BeforeTool>> + Send + Sync;
type AfterToolFn =
    dyn Fn(ToolContext, ToolCall, Value) -> BoxFuture<'static, Result<Value>> + Send + Sync;

#[derive(Clone)]
enum Instruction {
    Template(String),
    Provider(Arc<InstructionFn>),
}

struct LlmInner {
    name: String,
    description: String,
    model: Arc<dyn Model>,
    instruction: Option<Instruction>,
    tools: Vec<Arc<dyn Tool>>,
    toolsets: Vec<Arc<dyn Toolset>>,
    sub_agents: Vec<Arc<dyn Agent>>,
    transfer_policy: TransferPolicy,
    config: GenerateConfig,
    include_contents: IncludeContents,
    output_key: Option<String>,
    confirm_tools: Option<Arc<ConfirmToolsFn>>,
    before_agent: Vec<AgentCallback>,
    after_agent: Vec<AgentCallback>,
    before_model: Vec<Arc<BeforeModelFn>>,
    after_model: Vec<Arc<AfterModelFn>>,
    before_tool: Vec<Arc<BeforeToolFn>>,
    after_tool: Vec<Arc<AfterToolFn>>,
}

/// An agent that answers with a language model and can call tools.
///
/// Each model call is one *step*: the agent builds a request from its
/// instruction, the session history and its tools; calls the model; and, if
/// the model asked for function calls, runs the tools concurrently and
/// records their results. It repeats until the model gives a final answer.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # fn main() {
/// use adkit::agent::LlmAgent;
/// use adkit::testing::MockModel;
///
/// let agent = LlmAgent::builder("assistant")
///     .model(MockModel::new("mock"))
///     .instruction("You are a helpful assistant. The user's name is {user:name?}.")
///     .build()
///     .unwrap();
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
///
/// Instruction templates replace `{key}` with session state values (see
/// [`LlmAgentBuilder::instruction`]). Cloning is cheap.
#[derive(Clone)]
pub struct LlmAgent {
    inner: Arc<LlmInner>,
}

impl fmt::Debug for LlmAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LlmAgent")
            .field("name", &self.inner.name)
            .field("model", &self.inner.model.name())
            .field(
                "tools",
                &self
                    .inner
                    .tools
                    .iter()
                    .map(|t| t.name())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl LlmAgent {
    /// A builder for an agent named `name`.
    pub fn builder(name: impl Into<String>) -> LlmAgentBuilder {
        LlmAgentBuilder {
            name: name.into(),
            description: String::new(),
            model: None,
            instruction: None,
            tools: Vec::new(),
            toolsets: Vec::new(),
            sub_agents: Vec::new(),
            transfer_policy: TransferPolicy::default(),
            config: GenerateConfig::default(),
            include_contents: IncludeContents::Default,
            output_key: None,
            confirm_tools: None,
            before_agent: Vec::new(),
            after_agent: Vec::new(),
            before_model: Vec::new(),
            after_model: Vec::new(),
            before_tool: Vec::new(),
            after_tool: Vec::new(),
        }
    }
}

impl Agent for LlmAgent {
    fn name(&self) -> &str {
        &self.inner.name
    }

    fn description(&self) -> &str {
        &self.inner.description
    }

    fn sub_agents(&self) -> &[Arc<dyn Agent>] {
        &self.inner.sub_agents
    }

    fn transfer_policy(&self) -> Option<TransferPolicy> {
        Some(self.inner.transfer_policy)
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let inner = self.inner.clone();
        with_agent_callbacks(
            ctx,
            inner.before_agent.clone(),
            inner.after_agent.clone(),
            move |ctx| flow::run(inner, ctx),
        )
    }
}

/// Builds an [`LlmAgent`].
#[must_use]
pub struct LlmAgentBuilder {
    name: String,
    description: String,
    model: Option<Arc<dyn Model>>,
    instruction: Option<Instruction>,
    tools: Vec<Arc<dyn Tool>>,
    toolsets: Vec<Arc<dyn Toolset>>,
    sub_agents: Vec<Arc<dyn Agent>>,
    transfer_policy: TransferPolicy,
    config: GenerateConfig,
    include_contents: IncludeContents,
    output_key: Option<String>,
    confirm_tools: Option<Arc<ConfirmToolsFn>>,
    before_agent: Vec<AgentCallback>,
    after_agent: Vec<AgentCallback>,
    before_model: Vec<Arc<BeforeModelFn>>,
    after_model: Vec<Arc<AfterModelFn>>,
    before_tool: Vec<Arc<BeforeToolFn>>,
    after_tool: Vec<Arc<AfterToolFn>>,
}

impl fmt::Debug for LlmAgentBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LlmAgentBuilder")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl LlmAgentBuilder {
    /// Describes the agent (used when other agents delegate to it).
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// The model the agent uses. Required.
    pub fn model(self, model: impl Model) -> Self {
        self.shared_model(Arc::new(model))
    }

    /// The model the agent uses, shared with other agents.
    pub fn shared_model(mut self, model: Arc<dyn Model>) -> Self {
        self.model = Some(model);
        self
    }

    /// The system instruction. `{key}` is replaced with the session state
    /// value of `key` (`{user:key}`, `{app:key}`, `{temp:key}` for other
    /// scopes); `{key?}` becomes empty when the key is missing, while a
    /// missing `{key}` fails the run. Text in braces that is not a valid key
    /// name is left as is.
    pub fn instruction(mut self, template: impl Into<String>) -> Self {
        self.instruction = Some(Instruction::Template(template.into()));
        self
    }

    /// Computes the system instruction for each model call. The returned text
    /// is used as is, without `{key}` substitution.
    pub fn instruction_fn<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(InvocationContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<String>> + Send + 'static,
    {
        self.instruction = Some(Instruction::Provider(Arc::new(move |ctx| Box::pin(f(ctx)))));
        self
    }

    /// Adds a tool.
    pub fn tool(self, tool: impl Tool) -> Self {
        self.shared_tool(Arc::new(tool))
    }

    /// Adds a tool shared with other agents.
    pub fn shared_tool(mut self, tool: Arc<dyn Tool>) -> Self {
        self.tools.push(tool);
        self
    }

    /// Adds a toolset: a group of tools resolved before each model call,
    /// such as the tools of an MCP server.
    pub fn toolset(self, toolset: impl Toolset) -> Self {
        self.shared_toolset(Arc::new(toolset))
    }

    /// Adds a toolset shared with other agents.
    pub fn shared_toolset(mut self, toolset: Arc<dyn Toolset>) -> Self {
        self.toolsets.push(toolset);
        self
    }

    /// Adds a sub-agent the model can transfer control to.
    ///
    /// An agent with transfer targets (its sub-agents, and its parent and
    /// peers when the parent is an LLM agent) gets a `transfer_to_agent`
    /// tool and instructions listing the targets' names and descriptions.
    /// When the model calls it, the target agent takes over the rest of the
    /// turn, and later turns go to it while it can still transfer back.
    pub fn sub_agent(self, agent: impl Agent) -> Self {
        self.shared_sub_agent(Arc::new(agent))
    }

    /// Adds a sub-agent that is already shared.
    pub fn shared_sub_agent(mut self, agent: Arc<dyn Agent>) -> Self {
        self.sub_agents.push(agent);
        self
    }

    /// Prevents transferring control back to the parent agent. Such an agent
    /// keeps control only for the turn it was transferred to; the next turn
    /// starts again from an ancestor.
    pub fn disallow_transfer_to_parent(mut self, disallow: bool) -> Self {
        self.transfer_policy.allow_transfer_to_parent = !disallow;
        self
    }

    /// Prevents transferring control to the parent's other sub-agents.
    pub fn disallow_transfer_to_peers(mut self, disallow: bool) -> Self {
        self.transfer_policy.allow_transfer_to_peers = !disallow;
        self
    }

    /// Sampling and output settings for every model call.
    pub fn generate_config(mut self, config: GenerateConfig) -> Self {
        self.config = config;
        self
    }

    /// Which history to send to the model (default: all of it).
    pub fn include_contents(mut self, include: IncludeContents) -> Self {
        self.include_contents = include;
        self
    }

    /// Stores the text of the agent's final response in session state under
    /// `key`, so later agents and instructions can use it.
    pub fn output_key(mut self, key: impl Into<String>) -> Self {
        self.output_key = Some(key.into());
        self
    }

    /// Asks the user before the tool calls for which `f` returns `true`,
    /// whichever tool they are for: function tools, MCP tools, agents. This
    /// is in addition to what the tools ask for themselves; see
    /// [asking first](crate::tool#asking-first).
    pub fn confirm_tools(mut self, f: impl Fn(&ToolCall) -> bool + Send + Sync + 'static) -> Self {
        self.confirm_tools = Some(Arc::new(f));
        self
    }

    /// Runs before the agent. Returning content skips the agent, uses the
    /// content as its reply and ends the invocation.
    pub fn before_agent<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
    {
        self.before_agent.push(agent_callback(f));
        self
    }

    /// Runs after the agent finishes. Returned content is emitted as an
    /// additional reply.
    pub fn after_agent<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(CallbackContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<Content>>> + Send + 'static,
    {
        self.after_agent.push(agent_callback(f));
        self
    }

    /// Runs before each model call; may modify the request or answer in the
    /// model's place. Callbacks run in the order added.
    pub fn before_model<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(CallbackContext, LlmRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<BeforeModel>> + Send + 'static,
    {
        self.before_model
            .push(Arc::new(move |c, r| Box::pin(f(c, r))));
        self
    }

    /// Runs on each complete (non-partial) model response and returns the
    /// response to use.
    pub fn after_model<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(CallbackContext, LlmResponse) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<LlmResponse>> + Send + 'static,
    {
        self.after_model
            .push(Arc::new(move |c, r| Box::pin(f(c, r))));
        self
    }

    /// Runs before each tool call; may change the arguments or answer in the
    /// tool's place.
    pub fn before_tool<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(ToolContext, ToolCall) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<BeforeTool>> + Send + 'static,
    {
        self.before_tool
            .push(Arc::new(move |c, t| Box::pin(f(c, t))));
        self
    }

    /// Runs after each tool call (including failed calls, whose result is
    /// `{"error": ...}`) and returns the result to send to the model.
    pub fn after_tool<F, Fut>(mut self, f: F) -> Self
    where
        F: Fn(ToolContext, ToolCall, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value>> + Send + 'static,
    {
        self.after_tool
            .push(Arc::new(move |c, t, v| Box::pin(f(c, t, v))));
        self
    }

    /// Builds the agent. Fails if the name is invalid, no model was set, two
    /// tools share a name, or two agents in the tree share a name.
    pub fn build(self) -> Result<LlmAgent> {
        validate_agent_name(&self.name)?;
        let model = self
            .model
            .ok_or_else(|| Error::Configuration(format!("agent '{}' has no model", self.name)))?;
        let mut names = std::collections::HashSet::new();
        for tool in &self.tools {
            if !names.insert(tool.name().to_owned()) {
                return Err(Error::InvalidArgument(format!(
                    "agent '{}' has two tools named {:?}",
                    self.name,
                    tool.name()
                )));
            }
        }
        let agent = LlmAgent {
            inner: Arc::new(LlmInner {
                name: self.name,
                description: self.description,
                model,
                instruction: self.instruction,
                tools: self.tools,
                toolsets: self.toolsets,
                sub_agents: self.sub_agents,
                transfer_policy: self.transfer_policy,
                config: self.config,
                include_contents: self.include_contents,
                output_key: self.output_key,
                confirm_tools: self.confirm_tools,
                before_agent: self.before_agent,
                after_agent: self.after_agent,
                before_model: self.before_model,
                after_model: self.after_model,
                before_tool: self.before_tool,
                after_tool: self.after_tool,
            }),
        };
        validate_agent_tree(&agent)?;
        Ok(agent)
    }
}
