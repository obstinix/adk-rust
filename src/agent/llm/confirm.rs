//! Asking the user about tool calls, and acting on the answers.

use std::collections::BTreeMap;

use super::flow::Call;
use crate::agent::InvocationContext;
use crate::session::Event;
use crate::tool::{ConfirmationRequest, REQUEST_CONFIRMATION_FUNCTION, ToolConfirmation};
use crate::types::{Content, FunctionCall, Role};
use crate::{Error, Result};

/// ADK's question for tools that do not word their own.
pub(super) fn default_request(tool: &str) -> ToolConfirmation {
    ToolConfirmation::request(format!(
        "Please approve or reject the tool call {tool}() by responding with a FunctionResponse with an expected ToolConfirmation payload."
    ))
}

/// The event that asks the user about `asks`. Its calls are long-running:
/// the answer comes in a later turn.
pub(super) fn question(
    ctx: &InvocationContext,
    asks: &[(FunctionCall, ToolConfirmation)],
) -> Event {
    let mut event = ctx.new_event();
    let mut parts = Vec::with_capacity(asks.len());
    for (call, ask) in asks {
        let request = ConfirmationRequest {
            id: format!(
                "{}{}",
                super::contents::GENERATED_CALL_ID_PREFIX,
                ctx.platform().new_id()
            ),
            call: call.clone(),
            hint: ask.hint.clone(),
            payload: ask.payload.clone(),
        };
        parts.push(request.to_part());
        event.long_running_tool_ids.insert(request.id);
    }
    event.content = Some(Content::new(Role::Model, parts));
    event
}

/// What the user's latest message says about calls the agent asked about.
pub(super) enum Answered {
    /// Nothing: carry on with the model.
    Nothing,
    /// Run or reject these calls first.
    Calls(Vec<Call>),
    /// Only answers that an earlier turn already acted on, for example a
    /// form that was sent twice.
    AlreadyHandled,
}

/// Matches the answers in the latest user message with the requests of agent
/// `agent`.
///
/// The call that runs is the one stored when the model made it. Nothing in
/// the user's message can change its name or arguments.
pub(super) fn answered_calls(ctx: &InvocationContext, agent: &str) -> Result<Answered> {
    ctx.with_session(|s| match ctx.node_turn() {
        Some(t) => find_answered(
            &s.events[t.history_start.min(s.events.len())..],
            agent,
            true,
        ),
        None => find_answered(&s.events, agent, false),
    })
}

/// `gathered`: a graph node runs again only when all its requests are
/// answered, which may have taken several messages.
fn find_answered(events: &[Event], agent: &str, gathered: bool) -> Result<Answered> {
    let Some(latest) = events.iter().rposition(|e| e.author == "user") else {
        return Ok(Answered::Nothing);
    };
    let mut answers = BTreeMap::new();
    let messages = if gathered { 0 } else { latest };
    let responses = events[messages..=latest]
        .iter()
        .filter(|e| e.author == "user")
        .flat_map(Event::function_responses);
    for response in responses {
        if response.name != REQUEST_CONFIRMATION_FUNCTION {
            continue;
        }
        let Some(id) = &response.id else { continue };
        let answer = ToolConfirmation::from_response(&response.response).ok_or_else(|| {
            Error::InvalidArgument(format!(
                "the answer to confirmation request {id:?} must look like {{\"confirmed\": true}}"
            ))
        })?;
        answers.insert(id.clone(), answer);
    }
    if answers.is_empty() {
        return Ok(Answered::Nothing);
    }

    let mut calls = Vec::new();
    let mut repeated = false;
    let own = || events[..latest].iter().filter(|e| e.author == agent);
    for request in own().flat_map(Event::confirmation_requests) {
        let Some(answer) = answers.remove(&request.id) else {
            continue;
        };
        let Some(call) = own()
            .flat_map(Event::function_calls)
            .find(|c| c.id.is_some() && c.id == request.call.id)
        else {
            continue;
        };
        let first_answer = events
            .iter()
            .position(|e| {
                e.author == "user"
                    && e.function_responses()
                        .any(|r| r.id.as_ref() == Some(&request.id))
            })
            .unwrap_or(latest);
        let acted_on = events[first_answer..]
            .iter()
            .position(|e| e.author != "user" && e.function_responses().any(|r| r.id == call.id))
            .map(|i| first_answer + i);
        match acted_on {
            None => calls.push(Call::answered(call.clone(), answer)),
            // Acted on in this very turn: a later step of a loop.
            Some(i) if i > latest => return Ok(Answered::Nothing),
            // The turn that ran the call may have failed before the model
            // could reply; then this one finishes it.
            Some(i) => {
                repeated |= events[i + 1..latest]
                    .iter()
                    .any(|e| e.author == agent && !e.text().is_empty());
            }
        }
    }
    let says_more = events[latest].content.as_ref().is_some_and(|c| {
        c.parts
            .iter()
            .any(|p| !crate::tool::is_confirmation_part(p))
    });
    Ok(if !calls.is_empty() {
        Answered::Calls(calls)
    } else if repeated && !says_more {
        Answered::AlreadyHandled
    } else {
        Answered::Nothing
    })
}
