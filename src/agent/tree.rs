//! Navigating the agent tree and deciding where control may be transferred.

use std::sync::Arc;

use super::Agent;
use crate::session::Event;
use crate::types::Content;

/// The agent named `name` in the tree rooted at `root`.
pub(crate) fn find_agent(root: &Arc<dyn Agent>, name: &str) -> Option<Arc<dyn Agent>> {
    if root.name() == name {
        return Some(root.clone());
    }
    root.sub_agents()
        .iter()
        .find_map(|child| find_agent(child, name))
}

/// The parent of the agent named `name`, if it is not the root.
pub(crate) fn find_parent(root: &Arc<dyn Agent>, name: &str) -> Option<Arc<dyn Agent>> {
    for child in root.sub_agents() {
        if child.name() == name {
            return Some(root.clone());
        }
        if let Some(parent) = find_parent(child, name) {
            return Some(parent);
        }
    }
    None
}

/// The agents `agent` may transfer control to, following ADK:
///
/// - Only agents with a [`TransferPolicy`](super::TransferPolicy) (LLM agents)
///   can transfer.
/// - Its sub-agents are always targets.
/// - If its parent can transfer too: the parent, unless transfers to the
///   parent are disallowed; and the parent's other sub-agents (peers), unless
///   transfers to peers are disallowed.
pub(crate) fn transfer_targets(
    root: &Arc<dyn Agent>,
    agent: &Arc<dyn Agent>,
) -> Vec<Arc<dyn Agent>> {
    let Some(policy) = agent.transfer_policy() else {
        return Vec::new();
    };
    let mut targets: Vec<Arc<dyn Agent>> = agent.sub_agents().to_vec();
    let Some(parent) = find_parent(root, agent.name()) else {
        return targets;
    };
    if parent.transfer_policy().is_none() {
        return targets;
    }
    if policy.allow_transfer_to_parent {
        targets.push(parent.clone());
    }
    if policy.allow_transfer_to_peers {
        targets.extend(
            parent
                .sub_agents()
                .iter()
                .filter(|p| p.name() != agent.name())
                .cloned(),
        );
    }
    targets
}

/// Whether `agent` and all its ancestors can transfer upwards, so the
/// conversation can stay with it on the next turn and still reach any other
/// agent.
pub(crate) fn is_transferable_across_tree(root: &Arc<dyn Agent>, agent: &Arc<dyn Agent>) -> bool {
    let mut current = Some(agent.clone());
    while let Some(a) = current {
        match a.transfer_policy() {
            Some(p) if p.allow_transfer_to_parent => {}
            _ => return false,
        }
        current = find_parent(root, a.name());
    }
    true
}

/// The agent that should answer the next user message, following ADK's
/// runner: walking back through agent events, the target of a valid transfer
/// or the most recent agent that is transferable across the tree; otherwise
/// the root.
pub(crate) fn agent_to_run(root: &Arc<dyn Agent>, events: &[Event]) -> Arc<dyn Agent> {
    let relevant = events.iter().rev().filter(|e| {
        e.author != "user"
            && !(e.error_code.is_some() && e.content.as_ref().is_none_or(|c| c.parts.is_empty()))
    });
    for event in relevant {
        if let (Some(target_name), Some(source)) = (
            &event.actions.transfer_to_agent,
            find_agent(root, &event.author),
        ) {
            let target = transfer_targets(root, &source)
                .into_iter()
                .find(|t| t.name() == target_name);
            if let Some(target) = target {
                if is_transferable_across_tree(root, &target) {
                    return target;
                }
            }
        }
        if event.author == root.name() {
            return root.clone();
        }
        let Some(agent) = find_agent(root, &event.author) else {
            continue;
        };
        if is_transferable_across_tree(root, &agent) {
            return agent;
        }
    }
    root.clone()
}

/// Who continues when `message` answers function calls from earlier turns:
/// the agent to run, and the names of the agents that made the calls.
///
/// The agent is the one that made the call or, when it is part of a
/// workflow that can continue from it, that workflow.
pub(crate) fn agent_to_resume(
    root: &Arc<dyn Agent>,
    events: &[Event],
    message: &Content,
) -> Option<(Arc<dyn Agent>, Vec<String>)> {
    let mut callers: Vec<Arc<dyn Agent>> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for id in message.function_responses().filter_map(|r| r.id.as_ref()) {
        let Some(event) = events
            .iter()
            .rev()
            .find(|e| e.function_calls().any(|c| c.id.as_ref() == Some(id)))
        else {
            continue;
        };
        // An agent inside a graph node is not in the tree; its workflow is.
        let workflow = || event.node_info.as_ref()?.path.split('/').next();
        let caller = find_agent(root, &event.author).or_else(|| find_agent(root, workflow()?));
        if let Some(caller) = caller {
            // Inside a node, a workflow agent looks for the author itself.
            names.push(event.author.clone());
            names.push(caller.name().to_owned());
            if callers.iter().all(|c| c.name() != caller.name()) {
                callers.push(caller);
            }
        }
    }
    let mut agent = callers.first()?.clone();
    while let Some(parent) = find_parent(root, agent.name()) {
        if !parent.resumes_sub_agents() {
            break;
        }
        agent = parent;
    }
    Some((agent, names))
}
