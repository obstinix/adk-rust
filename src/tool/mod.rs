//! Tools: functions an LLM agent lets the model call.
//!
//! Most tools are built with [`FunctionTool`] from a typed async closure.
//! [`AgentTool`] lets a model call another agent like a function, and
//! [`ExitLoopTool`] lets it end a [`LoopAgent`](crate::agent::LoopAgent).
//! [`LoadArtifactsTool`], [`LoadMemoryTool`] and [`PreloadMemoryTool`] give
//! models access to artifacts and memory.
//! Implement [`Tool`] directly for full control over the declaration.
//!
//! # Asking first
//!
//! A tool that [requires confirmation](FunctionTool::require_confirmation)
//! does not run when the model calls it. The turn ends with an event whose
//! [`confirmation_requests`](crate::session::Event::confirmation_requests)
//! say what is about to happen; the user's next message carries the answer
//! ([`ConfirmationRequest::approve`] or [`reject`](ConfirmationRequest::reject))
//! and the agent goes on from there. Because the request is stored in the
//! session, the answer may come much later, or in another process.
//! [`LlmAgentBuilder::confirm_tools`](crate::agent::LlmAgentBuilder::confirm_tools)
//! applies one rule to every tool of an agent.
//!
//! # Long-running tools
//!
//! A [long-running](FunctionTool::long_running) tool starts work that ends
//! after the turn does. It returns a first status, or nothing. When the
//! work is done, send the result as a function response with the call's id
//! in a user message, and the agent that made the call picks it up.
//!
//! # Errors
//!
//! When a tool returns `Err`, the error text is sent back to the model as the
//! function response `{"error": "..."}` so it can recover (for example, by
//! retrying with different arguments); the run continues. A result that is
//! not a JSON object is wrapped as `{"result": value}`.

mod agent_tool;
mod artifacts;
mod confirmation;
mod exit_loop;
mod function;
mod memory;

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::Value;

pub use crate::agent::{CallbackContext, ToolContext};
pub use agent_tool::AgentTool;
pub use artifacts::LoadArtifactsTool;
pub use confirmation::{ConfirmationRequest, REQUEST_CONFIRMATION_FUNCTION, ToolConfirmation};
pub(crate) use confirmation::{is_confirmation_part, pending as pending_confirmations};
pub use exit_loop::ExitLoopTool;
pub use function::FunctionTool;
pub use memory::{LoadMemoryTool, PreloadMemoryTool};

use crate::Result;
use crate::model::{FunctionDeclaration, LlmRequest};
use crate::types::JsonObject;

/// A function the model can call.
///
/// The trait is object safe; agents hold tools as `Arc<dyn Tool>`.
pub trait Tool: Send + Sync + 'static {
    /// The name the model uses to call the tool.
    fn name(&self) -> &str;

    /// The declaration sent to the model: name, description and argument
    /// schema.
    fn declaration(&self) -> FunctionDeclaration;

    /// Runs the tool with the model's arguments.
    fn run(&self, ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>>;

    /// Whether the declaration is sent to the model (default: yes). Tools
    /// that only adjust requests in [`process_request`](Self::process_request)
    /// return `false`, so the model cannot call them.
    fn is_declared(&self) -> bool {
        true
    }

    /// Whether the tool starts work that finishes after the turn (default:
    /// no). Its calls are listed in
    /// [`Event::long_running_tool_ids`](crate::session::Event::long_running_tool_ids),
    /// and a result of `null` or `{}` means "no answer yet".
    fn is_long_running(&self) -> bool {
        false
    }

    /// Whether the user must agree before the tool runs with `args`
    /// (default: no). A call the user rejects never runs.
    fn requires_confirmation<'a>(
        &'a self,
        ctx: &'a ToolContext,
        args: &'a JsonObject,
    ) -> BoxFuture<'a, Result<bool>> {
        let _ = (ctx, args);
        Box::pin(async { Ok(false) })
    }

    /// Adjusts each model request of an agent that has this tool, after the
    /// instruction, history and declarations are in place (for example, to
    /// add instructions or context). The default does nothing.
    fn process_request<'a>(
        &'a self,
        ctx: ToolContext,
        request: &'a mut LlmRequest,
    ) -> BoxFuture<'a, Result<()>> {
        let _ = (ctx, request);
        Box::pin(async { Ok(()) })
    }
}

/// A group of tools resolved before each model call.
///
/// Toolsets suit tools that are discovered at run time, such as the tools of
/// an MCP server (`McpToolset`, feature `mcp`). An agent asks each
/// of its toolsets for tools at every model call, so a toolset can connect
/// lazily, cache, or return different tools as state changes. A tool name
/// that is already taken in the agent fails the run.
pub trait Toolset: Send + Sync + 'static {
    /// The tools available for the next model call.
    fn tools<'a>(&'a self, ctx: &'a ToolContext) -> BoxFuture<'a, Result<Vec<Arc<dyn Tool>>>>;
}

/// Checks that `name` is usable as a function name: 1–64 characters from
/// `a-z A-Z 0-9 _ -`, starting with a letter or underscore.
pub(crate) fn validate_function_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let valid = name.len() <= 64
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if valid {
        Ok(())
    } else {
        Err(crate::Error::InvalidArgument(format!(
            "invalid tool name {name:?}: use 1-64 characters from a-z, A-Z, 0-9, '_' and '-', starting with a letter or '_'"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_names() {
        for ok in ["a", "get_weather", "_x", "A-1", &"a".repeat(64)] {
            assert!(validate_function_name(ok).is_ok(), "{ok}");
        }
        for bad in ["", "1a", "-a", "a b", "a.b", "é", &"a".repeat(65)] {
            assert!(validate_function_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tool_is_object_safe() {
        fn takes(_: &dyn Tool, _: &dyn Toolset) {}
        let _ = takes;
    }
}
