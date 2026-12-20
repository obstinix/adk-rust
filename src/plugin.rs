//! Plugins: runner-wide hooks into every agent, model call and tool call.
//!
//! A [`Plugin`] is registered on the [`Runner`](crate::runner::Runner) and
//! applies to every agent it runs. Plugins use the same hook points as agent
//! callbacks and run **before** them. For each hook, plugins run in the order
//! they were added; the first plugin that returns a value (or `Respond`)
//! decides the outcome, and the remaining plugins and the agent's own
//! callbacks for that hook are skipped, as in ADK.
//!
//! Every method has a default that does nothing, so a plugin implements only
//! the hooks it needs. A plugin error fails the run.
//!
//! ```
//! use adkit::plugin::Plugin;
//! use adkit::prelude::*;
//! use futures::future::BoxFuture;
//! use std::sync::atomic::{AtomicUsize, Ordering};
//!
//! /// Counts model calls across all agents.
//! #[derive(Default)]
//! struct CallCounter(AtomicUsize);
//!
//! impl Plugin for CallCounter {
//!     fn name(&self) -> &str {
//!         "call_counter"
//!     }
//!
//!     fn before_model(
//!         &self,
//!         _ctx: CallbackContext,
//!         request: adkit::model::LlmRequest,
//!     ) -> BoxFuture<'_, Result<BeforeModel>> {
//!         self.0.fetch_add(1, Ordering::SeqCst);
//!         Box::pin(async move { Ok(BeforeModel::Continue(request)) })
//!     }
//! }
//! ```

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::Value;

use crate::Result;
use crate::agent::{
    BeforeModel, BeforeTool, CallbackContext, InvocationContext, ToolCall, ToolContext,
};
use crate::model::{LlmRequest, LlmResponse};
use crate::session::Event;
use crate::types::Content;

/// Runner-wide hooks. See the [module documentation](self).
pub trait Plugin: Send + Sync + 'static {
    /// A unique name for the plugin.
    fn name(&self) -> &str;

    /// Called with the user's message before it is stored. Returning content
    /// replaces the message.
    fn on_user_message(
        &self,
        ctx: InvocationContext,
        message: Content,
    ) -> BoxFuture<'_, Result<Option<Content>>> {
        let _ = (ctx, message);
        Box::pin(async { Ok(None) })
    }

    /// Called before any agent runs. Returning content skips the agents: the
    /// content is stored as an event authored by `"model"` and the turn ends.
    fn before_run(&self, ctx: InvocationContext) -> BoxFuture<'_, Result<Option<Content>>> {
        let _ = ctx;
        Box::pin(async { Ok(None) })
    }

    /// Called for every event an agent produces, before it is stored and
    /// yielded (partial events included). Returning an event replaces it.
    fn on_event(
        &self,
        ctx: InvocationContext,
        event: Event,
    ) -> BoxFuture<'_, Result<Option<Event>>> {
        let _ = (ctx, event);
        Box::pin(async { Ok(None) })
    }

    /// Called after the agents finish, when the turn completes without an
    /// error. Not called when the event stream is dropped early.
    fn after_run(&self, ctx: InvocationContext) -> BoxFuture<'_, Result<()>> {
        let _ = ctx;
        Box::pin(async { Ok(()) })
    }

    /// Called before each agent; same meaning as
    /// [`LlmAgentBuilder::before_agent`](crate::agent::LlmAgentBuilder::before_agent).
    fn before_agent(&self, ctx: CallbackContext) -> BoxFuture<'_, Result<Option<Content>>> {
        let _ = ctx;
        Box::pin(async { Ok(None) })
    }

    /// Called after each agent; same meaning as
    /// [`LlmAgentBuilder::after_agent`](crate::agent::LlmAgentBuilder::after_agent).
    fn after_agent(&self, ctx: CallbackContext) -> BoxFuture<'_, Result<Option<Content>>> {
        let _ = ctx;
        Box::pin(async { Ok(None) })
    }

    /// Called before each model call; may modify the request or answer in the
    /// model's place.
    fn before_model(
        &self,
        ctx: CallbackContext,
        request: LlmRequest,
    ) -> BoxFuture<'_, Result<BeforeModel>> {
        let _ = ctx;
        Box::pin(async move { Ok(BeforeModel::Continue(request)) })
    }

    /// Called on each complete model response. Returning a response replaces
    /// it and skips the agent's after-model callbacks.
    fn after_model(
        &self,
        ctx: CallbackContext,
        response: LlmResponse,
    ) -> BoxFuture<'_, Result<Option<LlmResponse>>> {
        let _ = (ctx, response);
        Box::pin(async { Ok(None) })
    }

    /// Called when a model call fails (transport or protocol error).
    /// Returning a response uses it instead of failing the run.
    fn on_model_error<'a>(
        &'a self,
        ctx: CallbackContext,
        error: &'a crate::Error,
    ) -> BoxFuture<'a, Result<Option<LlmResponse>>> {
        let _ = (ctx, error);
        Box::pin(async { Ok(None) })
    }

    /// Called before each tool call; may change the arguments or answer in the
    /// tool's place.
    fn before_tool(&self, ctx: ToolContext, call: ToolCall) -> BoxFuture<'_, Result<BeforeTool>> {
        let _ = ctx;
        Box::pin(async move { Ok(BeforeTool::Continue(call)) })
    }

    /// Called after each tool call with its result (for a failed call, the
    /// `{"error": ...}` value). Returning a value replaces the result and
    /// skips the agent's after-tool callbacks.
    fn after_tool(
        &self,
        ctx: ToolContext,
        call: ToolCall,
        result: Value,
    ) -> BoxFuture<'_, Result<Option<Value>>> {
        let _ = (ctx, call, result);
        Box::pin(async { Ok(None) })
    }

    /// Called when a tool returns an error. Returning a value uses it as the
    /// result; otherwise the model receives `{"error": "..."}`.
    fn on_tool_error<'a>(
        &'a self,
        ctx: ToolContext,
        call: ToolCall,
        error: &'a crate::Error,
    ) -> BoxFuture<'a, Result<Option<Value>>> {
        let _ = (ctx, call, error);
        Box::pin(async { Ok(None) })
    }
}

/// The plugins of one runner, applied in order with early exit.
#[derive(Clone, Default)]
pub(crate) struct Plugins(Arc<[Arc<dyn Plugin>]>);

impl Plugins {
    pub(crate) fn new(plugins: Vec<Arc<dyn Plugin>>) -> Self {
        Plugins(plugins.into())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn to_vec(&self) -> Vec<Arc<dyn Plugin>> {
        self.0.to_vec()
    }

    pub(crate) async fn on_user_message(
        &self,
        ctx: &InvocationContext,
        message: Content,
    ) -> Result<Content> {
        for p in self.0.iter() {
            if let Some(replaced) = p.on_user_message(ctx.clone(), message.clone()).await? {
                return Ok(replaced);
            }
        }
        Ok(message)
    }

    pub(crate) async fn before_run(&self, ctx: &InvocationContext) -> Result<Option<Content>> {
        for p in self.0.iter() {
            if let Some(content) = p.before_run(ctx.clone()).await? {
                return Ok(Some(content));
            }
        }
        Ok(None)
    }

    pub(crate) async fn on_event(&self, ctx: &InvocationContext, event: Event) -> Result<Event> {
        for p in self.0.iter() {
            if let Some(replaced) = p.on_event(ctx.clone(), event.clone()).await? {
                return Ok(replaced);
            }
        }
        Ok(event)
    }

    pub(crate) async fn after_run(&self, ctx: &InvocationContext) -> Result<()> {
        for p in self.0.iter() {
            p.after_run(ctx.clone()).await?;
        }
        Ok(())
    }

    pub(crate) async fn before_agent(&self, ctx: &CallbackContext) -> Result<Option<Content>> {
        for p in self.0.iter() {
            if let Some(content) = p.before_agent(ctx.clone()).await? {
                return Ok(Some(content));
            }
        }
        Ok(None)
    }

    pub(crate) async fn after_agent(&self, ctx: &CallbackContext) -> Result<Option<Content>> {
        for p in self.0.iter() {
            if let Some(content) = p.after_agent(ctx.clone()).await? {
                return Ok(Some(content));
            }
        }
        Ok(None)
    }

    /// `Ok(Ok(request))` to continue with agent callbacks, `Ok(Err(response))`
    /// when a plugin answered.
    pub(crate) async fn before_model(
        &self,
        ctx: &CallbackContext,
        mut request: LlmRequest,
    ) -> Result<std::result::Result<LlmRequest, LlmResponse>> {
        for p in self.0.iter() {
            match p.before_model(ctx.clone(), request).await? {
                BeforeModel::Continue(r) => request = r,
                BeforeModel::Respond(response) => return Ok(Err(response)),
            }
        }
        Ok(Ok(request))
    }

    pub(crate) async fn after_model(
        &self,
        ctx: &CallbackContext,
        response: &LlmResponse,
    ) -> Result<Option<LlmResponse>> {
        for p in self.0.iter() {
            if let Some(replaced) = p.after_model(ctx.clone(), response.clone()).await? {
                return Ok(Some(replaced));
            }
        }
        Ok(None)
    }

    pub(crate) async fn on_model_error(
        &self,
        ctx: &CallbackContext,
        error: &crate::Error,
    ) -> Result<Option<LlmResponse>> {
        for p in self.0.iter() {
            if let Some(response) = p.on_model_error(ctx.clone(), error).await? {
                return Ok(Some(response));
            }
        }
        Ok(None)
    }

    pub(crate) async fn before_tool(
        &self,
        ctx: &ToolContext,
        mut call: ToolCall,
    ) -> Result<std::result::Result<ToolCall, Value>> {
        for p in self.0.iter() {
            match p.before_tool(ctx.clone(), call).await? {
                BeforeTool::Continue(c) => call = c,
                BeforeTool::Respond(v) => return Ok(Err(v)),
            }
        }
        Ok(Ok(call))
    }

    pub(crate) async fn after_tool(
        &self,
        ctx: &ToolContext,
        call: &ToolCall,
        result: &Value,
    ) -> Result<Option<Value>> {
        for p in self.0.iter() {
            if let Some(replaced) = p
                .after_tool(ctx.clone(), call.clone(), result.clone())
                .await?
            {
                return Ok(Some(replaced));
            }
        }
        Ok(None)
    }

    pub(crate) async fn on_tool_error(
        &self,
        ctx: &ToolContext,
        call: &ToolCall,
        error: &crate::Error,
    ) -> Result<Option<Value>> {
        for p in self.0.iter() {
            if let Some(v) = p.on_tool_error(ctx.clone(), call.clone(), error).await? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }
}
