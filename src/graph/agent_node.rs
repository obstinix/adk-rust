//! [`AgentNode`]: an agent as a workflow step.

use std::fmt;
use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;
use serde_json::Value;

use super::{Node, NodeContext};
use crate::agent::{Agent, EventStream, NodeTurn, OpenCalls};
use crate::types::Content;

/// A node that runs an agent, such as an [`LlmAgent`](crate::agent::LlmAgent).
///
/// The node is named after the agent. As in ADK, the agent runs in a
/// *single turn*: an LLM agent's request holds the node's input as the
/// user's message, then only what the agent did in this activation, not the
/// whole session history. The input is not stored in the session. A string
/// input is sent as is; any other input, such as a join's object, as JSON.
///
/// The agent's events are passed on unchanged. When it finishes, the node's
/// output is the text of the agent's final responses (see
/// [`Event::is_final_response`](crate::session::Event::is_final_response)),
/// reported on one extra event with no content.
///
/// An agent node is always [rerun on resume](super::WorkflowBuilder::rerun_on_resume):
/// when one of the agent's long-running tools pauses the workflow and the user
/// answers, the agent runs again and sees its earlier calls and the answer.
///
/// ```
/// # #[cfg(feature = "testing")]
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::agent::LlmAgent;
/// use adkit::graph::{START, Workflow};
/// # use adkit::testing::MockModel;
///
/// # let model = MockModel::new("mock");
/// let drafter = LlmAgent::builder("drafter").model(model.clone()).build()?;
/// let editor = LlmAgent::builder("editor").model(model).build()?;
/// let writing = Workflow::builder("writing")
///     .agent(drafter) // short for .node(AgentNode::new(drafter))
///     .agent(editor)
///     .chain([START, "drafter", "editor"])
///     .build()?;
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "testing"))]
/// # fn main() {}
/// ```
pub struct AgentNode {
    agent: Arc<dyn Agent>,
}

impl fmt::Debug for AgentNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AgentNode")
            .field("agent", &self.agent.name())
            .finish()
    }
}

impl AgentNode {
    /// A node running `agent`.
    pub fn new(agent: impl Agent) -> Self {
        AgentNode::shared(Arc::new(agent))
    }

    /// A node running an agent that is already shared.
    pub fn shared(agent: Arc<dyn Agent>) -> Self {
        AgentNode { agent }
    }
}

impl Node for AgentNode {
    fn name(&self) -> &str {
        self.agent.name()
    }

    fn rerun_on_resume(&self) -> bool {
        true
    }

    fn run(&self, ctx: NodeContext, input: Value) -> EventStream {
        let agent = self.agent.clone();
        Box::pin(try_stream! {
            let text = match &input {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                other => Some(other.to_string()),
            };
            let turn = NodeTurn {
                input: text.map(Content::user),
                history_start: ctx.history_start(),
            };
            let invocation = ctx.invocation().with_agent(agent.clone()).with_node_turn(turn);
            let mut events = crate::agent::run_traced(&agent, invocation);
            let mut reply: Option<String> = None;
            let mut open = OpenCalls::default();
            while let Some(event) = events.next().await {
                let event = event?;
                open.observe(&event);
                if event.author == agent.name()
                    && !event.partial
                    && event.long_running_tool_ids.is_empty()
                    && event.is_final_response()
                {
                    reply.get_or_insert_with(String::new).push_str(&event.text());
                }
                yield event;
            }
            if let Some(reply) = reply.filter(|_| open.is_empty()) {
                yield ctx.new_event().with_output(reply);
            }
        })
    }
}
