//! The `transfer_to_agent` tool and instructions an LLM agent gets when it
//! has transfer targets.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Value, json};

use crate::agent::{Agent, ToolContext};
use crate::model::FunctionDeclaration;
use crate::tool::Tool;
use crate::types::JsonObject;
use crate::{Error, Result};

pub(super) const TRANSFER_TOOL: &str = "transfer_to_agent";

/// Sets `transfer_to_agent` on the function response when called with one of
/// the allowed agent names.
pub(super) struct TransferToAgentTool {
    targets: Vec<String>,
}

impl TransferToAgentTool {
    pub(super) fn new(targets: &[Arc<dyn Agent>]) -> Self {
        TransferToAgentTool {
            targets: targets.iter().map(|a| a.name().to_owned()).collect(),
        }
    }
}

impl Tool for TransferToAgentTool {
    fn name(&self) -> &str {
        TRANSFER_TOOL
    }

    fn declaration(&self) -> FunctionDeclaration {
        FunctionDeclaration::new(
            TRANSFER_TOOL,
            "Transfer the query to another agent.\n\nUse this tool to hand off control to another agent that is more suitable to\nanswer the user's query according to the agent's description.",
        )
        .with_parameters(json!({
            "type": "object",
            "properties": {
                "agent_name": {
                    "type": "string",
                    "description": "the agent name to transfer to.",
                    "enum": self.targets,
                }
            },
            "required": ["agent_name"]
        }))
    }

    fn run(&self, ctx: ToolContext, args: JsonObject) -> BoxFuture<'_, Result<Value>> {
        let name = args
            .get("agent_name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let result = if self.targets.contains(&name) {
            ctx.actions(|a| a.transfer_to_agent = Some(name));
            Ok(Value::Null)
        } else {
            Err(Error::InvalidArgument(format!(
                "cannot transfer to {name:?}; available agents: {}",
                self.targets.join(", ")
            )))
        };
        Box::pin(async move { result })
    }
}

/// The instruction text appended to the system instruction, following ADK.
pub(super) fn instructions(targets: &[Arc<dyn Agent>], parent: Option<&str>) -> String {
    let infos: Vec<String> = targets
        .iter()
        .map(|t| {
            format!(
                "\nAgent name: {}\nAgent description: {}\n",
                t.name(),
                t.description()
            )
        })
        .collect();
    let mut names: Vec<&str> = targets.iter().map(|t| t.name()).collect();
    names.sort_unstable();
    let names = names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = format!(
        "\nYou have a list of other agents to transfer to:\n{}\n\
If you are the best to answer the question according to your description,\n\
you can answer it.\n\n\
If another agent is better for answering the question according to its\n\
description, call `{TRANSFER_TOOL}` function to transfer the question to that\n\
agent. When transferring, do not generate any text other than the function\n\
call.\n\n\
**NOTE**: the only available agents for `{TRANSFER_TOOL}` function are\n\
{names}.\n",
        infos.join("\n")
    );
    if let Some(parent) = parent {
        text.push_str(&format!(
            "\nIf neither you nor the other agents are best for the question, transfer to your parent agent {parent}.\n"
        ));
    }
    text
}
