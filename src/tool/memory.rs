//! [`LoadMemoryTool`] and [`PreloadMemoryTool`].

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::{Tool, ToolContext};
use crate::Result;
use crate::memory::MemoryEntry;
use crate::model::{FunctionDeclaration, LlmRequest};
use crate::types::{Content, JsonObject, Role};

/// A tool named `load_memory` that searches the user's memory with a query
/// the model chooses, as ADK's `load_memory` does.
///
/// Also tells the model, in its instruction, that it has memory. Requires a
/// memory service on the runner.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoadMemoryTool;

impl LoadMemoryTool {
    /// The tool.
    pub fn new() -> Self {
        LoadMemoryTool
    }
}

const MEMORY_INSTRUCTION: &str = "You have memory. You can use it to answer questions. If any questions need\nyou to look up the memory, you should call load_memory function with a query.";

impl Tool for LoadMemoryTool {
    fn name(&self) -> &str {
        "load_memory"
    }

    fn declaration(&self) -> FunctionDeclaration {
        FunctionDeclaration::new(
            "load_memory",
            "Loads the memory for the current user.\n\nArgs:\n  query: The query to load the memory for.\n\nReturns:\n  A list of memory results.",
        )
        .with_parameters(json!({
            "type": "object",
            "properties": { "query": { "type": "string" } },
            "required": ["query"]
        }))
    }

    fn run(&self, ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        Box::pin(async move {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let memories = ctx.search_memory(query).await?;
            Ok(json!({ "memories": memories }))
        })
    }

    fn process_request<'a>(
        &'a self,
        _ctx: ToolContext,
        request: &'a mut LlmRequest,
    ) -> BoxFuture<'a, Result<()>> {
        append_instruction(request, MEMORY_INSTRUCTION);
        Box::pin(async { Ok(()) })
    }
}

/// Searches memory with the user's message before every model call and adds
/// the results to the request as context, as ADK's `preload_memory` does.
///
/// The model never calls this tool; it is not declared. Memories go into a
/// user-role message placed just before the user's message, inside
/// `<PAST_CONVERSATIONS>` tags. Requires a memory service on the runner; a
/// failing search is skipped rather than failing the turn.
#[derive(Clone, Copy, Debug, Default)]
pub struct PreloadMemoryTool;

impl PreloadMemoryTool {
    /// The tool.
    pub fn new() -> Self {
        PreloadMemoryTool
    }
}

fn memory_lines(memories: &[MemoryEntry]) -> Vec<String> {
    let mut lines = Vec::new();
    for memory in memories {
        let text = memory.content.text();
        if text.is_empty() {
            continue;
        }
        if let Some(ts) = memory.timestamp {
            lines.push(format!("Time: {}", ts.as_secs_f64()));
        }
        match &memory.author {
            Some(author) => lines.push(format!("{author}: {text}")),
            None => lines.push(text),
        }
    }
    lines
}

impl Tool for PreloadMemoryTool {
    fn name(&self) -> &str {
        "preload_memory"
    }

    fn declaration(&self) -> FunctionDeclaration {
        FunctionDeclaration::new("preload_memory", "preload_memory")
    }

    fn is_declared(&self) -> bool {
        false
    }

    fn run(&self, _ctx: ToolContext, _args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        Box::pin(async {
            Err(crate::Error::InvalidArgument(
                "preload_memory is not callable; it only adds context to requests".into(),
            ))
        })
    }

    fn process_request<'a>(
        &'a self,
        ctx: ToolContext,
        request: &'a mut LlmRequest,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let Some(user_content) = ctx.invocation().user_content().cloned() else {
                return Ok(());
            };
            let query = user_content.text();
            if query.trim().is_empty() || ctx.invocation().memory_service().is_none() {
                return Ok(());
            }
            let Ok(memories) = ctx.search_memory(query).await else {
                return Ok(());
            };
            let lines = memory_lines(&memories);
            if lines.is_empty() {
                return Ok(());
            }
            let text = format!(
                "The following content is from your previous conversations with the user.\nThey may be useful for answering the user's current query.\n<PAST_CONVERSATIONS>\n{}\n</PAST_CONVERSATIONS>\n",
                lines.join("\n")
            );
            let position = request
                .contents
                .iter()
                .rposition(|c| *c == user_content)
                .unwrap_or(request.contents.len());
            request.contents.insert(
                position,
                Content::new(Role::User, [crate::types::Part::text(text)]),
            );
            Ok(())
        })
    }
}

/// Appends `text` to the request's system instruction, separated by a blank
/// line.
pub(crate) fn append_instruction(request: &mut LlmRequest, text: &str) {
    match request.system_instruction.as_mut() {
        Some(si) if !si.text().is_empty() => {
            let combined = format!("{}\n\n{text}", si.text());
            *si = Content::user(combined);
            si.role = None;
        }
        _ => {
            let mut si = Content::user(text);
            si.role = None;
            request.system_instruction = Some(si);
        }
    }
}
