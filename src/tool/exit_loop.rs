//! [`ExitLoopTool`]: lets a model end the enclosing loop.

use futures::future::BoxFuture;
use serde_json::Value;

use super::{Tool, ToolContext};
use crate::Result;
use crate::model::FunctionDeclaration;
use crate::types::JsonObject;

/// A tool named `exit_loop` that ends the enclosing
/// [`LoopAgent`](crate::agent::LoopAgent).
///
/// Calling it sets `escalate` (stop the loop) and `skip_summarization` (do
/// not call the model again for this result) on the function response, as
/// ADK's `exit_loop` does. Tell the model in its instruction when to call it.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExitLoopTool;

impl ExitLoopTool {
    /// The tool.
    pub fn new() -> Self {
        ExitLoopTool
    }
}

impl Tool for ExitLoopTool {
    fn name(&self) -> &str {
        "exit_loop"
    }

    fn declaration(&self) -> FunctionDeclaration {
        FunctionDeclaration::new(
            "exit_loop",
            "Exits the loop.\n\nCall this function only when you are instructed to do so.",
        )
    }

    fn run(&self, ctx: ToolContext, _args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        ctx.actions(|a| {
            a.escalate = true;
            a.skip_summarization = true;
        });
        Box::pin(async { Ok(Value::Null) })
    }
}
