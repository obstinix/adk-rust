//! The LLM agent's step loop.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;
use futures::future::{join_all, try_join_all};
use futures::stream;
use serde_json::{Value, json};
use tracing::Instrument;

use super::confirm::{self, Answered};
use super::contents::{GENERATED_CALL_ID_PREFIX, build_contents};
use super::transfer::{self, TRANSFER_TOOL, TransferToAgentTool};
use super::{BeforeModel, BeforeTool, Instruction, LlmInner, ToolCall, instructions};
use crate::agent::tree::{find_parent, transfer_targets};
use crate::agent::{CallbackContext, EventStream, InvocationContext, StreamingMode};
use crate::model::{LlmRequest, LlmResponse, LlmResponseStream};
use crate::session::{Event, EventActions};
use crate::tool::{Tool, ToolConfirmation};
use crate::types::{Content, FunctionCall, FunctionResponse, JsonObject, Part, PartData, Role};
use crate::{Error, Result};

/// Runs steps until the model gives a final response, the agent waits for
/// the user, the invocation is ended, or a step produces nothing.
pub(super) fn run(agent: Arc<LlmInner>, ctx: InvocationContext) -> EventStream {
    Box::pin(try_stream! {
        let mut answered = match confirm::answered_calls(&ctx, &agent.name)? {
            Answered::Nothing => None,
            Answered::Calls(calls) => Some(calls),
            Answered::AlreadyHandled => return,
        };
        loop {
            if ctx.is_ended() {
                break;
            }
            let cb_ctx = CallbackContext::new(ctx.clone(), None);
            let step = resolve_tools(&agent, &ctx, &cb_ctx).await?;
            let mut last: Option<Event> = None;
            let calls = match answered.take() {
                Some(calls) => calls,
                None => {
                    let limit = ctx.run_config().max_llm_calls;
                    if ctx.count_llm_call() > limit {
                        Err(Error::LimitExceeded(format!(
                            "agent '{}' exceeded {limit} model calls in one invocation",
                            agent.name
                        )))?;
                    }
                    let request = build_request(&agent, &ctx, &cb_ctx, &step).await?;
                    let model_span = crate::telemetry::model_span(request.model.as_deref().unwrap_or(agent.model.name()));
                    let mut responses: LlmResponseStream = match before_model(&agent, &cb_ctx, request).await? {
                        BeforeModel::Continue(request) => {
                            crate::telemetry::instrument(agent.model.generate(request), model_span.clone())
                        }
                        BeforeModel::Respond(response) => Box::pin(stream::once(async move { Ok(response) })),
                    };

                    let mut calls: Vec<Call> = Vec::new();
                    while let Some(response) = responses.next().await {
                        let mut response = match response {
                            Ok(r) => r,
                            Err(e) => match ctx.plugins().on_model_error(&cb_ctx, &e).await? {
                                Some(r) => r,
                                None => Err(e)?,
                            },
                        };
                        if !response.partial {
                            if let Some(usage) = &response.usage_metadata {
                                if let Some(n) = usage.prompt_token_count {
                                    model_span.record("gen_ai.usage.input_tokens", n);
                                }
                                if let Some(n) = usage.candidates_token_count {
                                    model_span.record("gen_ai.usage.output_tokens", n);
                                }
                            }
                            response = after_model(&agent, &cb_ctx, response).await?;
                        }
                        if response.content.is_none() && response.error_code.is_none() {
                            continue;
                        }
                        let mut event = ctx.new_event().with_llm_response(response);
                        if event.partial {
                            yield event;
                            continue;
                        }
                        event.actions = cb_ctx.take_actions();
                        assign_function_call_ids(&mut event, &ctx);
                        event.long_running_tool_ids = long_running_ids(&event, &step.tools);
                        save_output_key(&agent, &mut event);
                        calls.extend(event.function_calls().cloned().map(Call::new));
                        last = Some(event.clone());
                        yield event;
                    }
                    calls
                }
            };

            if !calls.is_empty() {
                // The model's response is complete, so its connection is
                // closed before the tools run.
                let ran = execute_tools(&agent, &step.tools, &ctx, calls).await?;
                if !ran.asks.is_empty() {
                    // Finished results first, so they are stored whatever the
                    // reader does with the question. A response that only
                    // stands in for the answer goes last, as in ADK.
                    let mut responses = ran.responses;
                    responses.actions.skip_summarization = !ran.settled;
                    let question = confirm::question(&ctx, &ran.asks);
                    if ran.settled {
                        yield responses;
                        yield question;
                    } else {
                        yield question;
                        yield responses;
                    }
                    return;
                }
                let Some(responses) = ran.responses_event() else {
                    // Only long-running calls, none with a first status.
                    return;
                };
                let transfer = responses.actions.transfer_to_agent.clone();
                last = Some(responses.clone());
                yield responses;

                if let Some(target_name) = transfer {
                    let target = ctx.find_agent(&target_name).ok_or_else(|| {
                        Error::InvalidArgument(format!("transfer target {target_name:?} is not in the agent tree"))
                    })?;
                    let mut events = crate::agent::run_traced(&target, ctx.with_agent(target.clone()));
                    while let Some(event) = events.next().await {
                        yield event?;
                    }
                    return;
                }
            }

            match last {
                Some(event) if !event.is_final_response() => {}
                _ => break,
            }
        }
    })
}

/// What the model can use in one step: the agent's own tools, its toolsets'
/// tools and, when there are transfer targets, `transfer_to_agent`.
struct Step {
    tools: Vec<Arc<dyn Tool>>,
    transfer_note: Option<String>,
}

async fn resolve_tools(
    agent: &LlmInner,
    ctx: &InvocationContext,
    cb_ctx: &CallbackContext,
) -> Result<Step> {
    let mut tools = agent.tools.clone();
    let listed = try_join_all(agent.toolsets.iter().map(|t| t.tools(cb_ctx))).await?;
    for tool in listed.into_iter().flatten() {
        if tools.iter().any(|t| t.name() == tool.name()) {
            return Err(Error::Configuration(format!(
                "agent '{}' has two tools named {:?}",
                agent.name,
                tool.name()
            )));
        }
        tools.push(tool);
    }

    let targets = transfer_targets(ctx.root_agent(), ctx.agent());
    let mut transfer_note = None;
    if !targets.is_empty() && !tools.iter().any(|t| t.name() == TRANSFER_TOOL) {
        let parent = find_parent(ctx.root_agent(), &agent.name)
            .filter(|p| targets.iter().any(|t| t.name() == p.name()))
            .map(|p| p.name().to_owned());
        transfer_note = Some(transfer::instructions(&targets, parent.as_deref()));
        tools.push(Arc::new(TransferToAgentTool::new(&targets)));
    }
    Ok(Step {
        tools,
        transfer_note,
    })
}

/// The request for the next model call.
async fn build_request(
    agent: &LlmInner,
    ctx: &InvocationContext,
    cb_ctx: &CallbackContext,
    step: &Step,
) -> Result<LlmRequest> {
    let mut instruction = match &agent.instruction {
        None => String::new(),
        Some(Instruction::Template(t)) => {
            ctx.with_session(|s| instructions::render(t, &s.state, &agent.name))?
        }
        Some(Instruction::Provider(f)) => f(ctx.clone()).await?,
    };
    if let Some(note) = &step.transfer_note {
        if !instruction.is_empty() {
            instruction.push_str("\n\n");
        }
        instruction.push_str(note);
    }
    let contents = ctx.with_session(|s| {
        build_contents(
            &s.events,
            &agent.name,
            ctx.branch(),
            agent.include_contents,
            ctx.node_turn(),
        )
    });

    let mut request = LlmRequest::new(contents);
    if !instruction.is_empty() {
        request = request.with_system_instruction(instruction);
    }
    request.tools = step
        .tools
        .iter()
        .filter(|t| t.is_declared())
        .map(|t| t.declaration())
        .collect();
    request.config = agent.config.clone();
    request.stream = ctx.run_config().streaming_mode == StreamingMode::Sse;
    for tool in &step.tools {
        tool.process_request(cb_ctx.clone(), &mut request).await?;
    }
    Ok(request)
}

async fn before_model(
    agent: &LlmInner,
    cb_ctx: &CallbackContext,
    request: LlmRequest,
) -> Result<BeforeModel> {
    let mut request = match cb_ctx
        .invocation()
        .plugins()
        .before_model(cb_ctx, request)
        .await?
    {
        Ok(request) => request,
        Err(response) => return Ok(BeforeModel::Respond(response)),
    };
    for cb in &agent.before_model {
        match cb(cb_ctx.clone(), request).await? {
            BeforeModel::Continue(r) => request = r,
            respond @ BeforeModel::Respond(_) => return Ok(respond),
        }
    }
    Ok(BeforeModel::Continue(request))
}

async fn after_model(
    agent: &LlmInner,
    cb_ctx: &CallbackContext,
    mut response: LlmResponse,
) -> Result<LlmResponse> {
    if let Some(replaced) = cb_ctx
        .invocation()
        .plugins()
        .after_model(cb_ctx, &response)
        .await?
    {
        return Ok(replaced);
    }
    for cb in &agent.after_model {
        response = cb(cb_ctx.clone(), response).await?;
    }
    Ok(response)
}

/// Gives every function call an id (`adk-...`) so its response can be matched.
fn assign_function_call_ids(event: &mut Event, ctx: &InvocationContext) {
    let Some(content) = event.content.as_mut() else {
        return;
    };
    for part in &mut content.parts {
        if let PartData::FunctionCall(call) = &mut part.data {
            if call.id.as_deref().is_none_or(str::is_empty) {
                call.id = Some(format!(
                    "{GENERATED_CALL_ID_PREFIX}{}",
                    ctx.platform().new_id()
                ));
            }
        }
    }
}

/// The ids of `event`'s calls to long-running tools.
fn long_running_ids(event: &Event, tools: &[Arc<dyn Tool>]) -> BTreeSet<String> {
    event
        .function_calls()
        .filter(|c| {
            tools
                .iter()
                .any(|t| t.name() == c.name && t.is_long_running())
        })
        .filter_map(|c| c.id.clone())
        .collect()
}

fn save_output_key(agent: &LlmInner, event: &mut Event) {
    let Some(key) = &agent.output_key else {
        return;
    };
    if !event.is_final_response() || event.function_calls().next().is_some() {
        return;
    }
    let Some(content) = &event.content else {
        return;
    };
    let has_text = content
        .parts
        .iter()
        .any(|p| !p.thought && p.as_text().is_some());
    if has_text {
        event
            .actions
            .state_delta
            .insert(key.clone(), Value::String(content.text()));
    }
}

/// A function call to execute, with the user's answer if it was asked about.
pub(super) struct Call {
    call: FunctionCall,
    answer: Option<ToolConfirmation>,
}

impl Call {
    fn new(call: FunctionCall) -> Self {
        Call { call, answer: None }
    }

    pub(super) fn answered(call: FunctionCall, answer: ToolConfirmation) -> Self {
        Call {
            call,
            answer: Some(answer),
        }
    }
}

/// What a batch of calls led to.
struct Ran {
    /// The responses in call order, with the tools' actions merged.
    responses: Event,
    /// Whether any response is a result, not a stand-in for an answer.
    settled: bool,
    /// Calls the user must confirm, with the question.
    asks: Vec<(FunctionCall, ToolConfirmation)>,
}

impl Ran {
    /// The responses, unless there is nothing to record.
    fn responses_event(self) -> Option<Event> {
        (self.responses.content.is_some() || !self.responses.actions.is_empty())
            .then_some(self.responses)
    }
}

/// Runs all calls concurrently and merges the results into one event.
async fn execute_tools(
    agent: &LlmInner,
    tools: &[Arc<dyn Tool>],
    ctx: &InvocationContext,
    calls: Vec<Call>,
) -> Result<Ran> {
    let results = join_all(
        calls
            .into_iter()
            .map(|call| execute_tool(agent, tools, ctx, call)),
    )
    .await;
    let mut parts = Vec::with_capacity(results.len());
    let mut actions = EventActions::default();
    let mut asks = Vec::new();
    let mut settled = false;
    for result in results {
        let done = result?;
        let ask = done
            .call
            .id
            .as_ref()
            .and_then(|id| done.actions.requested_tool_confirmations.get(id))
            .cloned();
        match ask {
            Some(ask) => asks.push((done.call, ask)),
            None => settled |= done.response.is_some(),
        }
        parts.extend(done.response.map(Part::function_response));
        merge_actions(&mut actions, done.actions);
    }
    let mut responses = ctx.new_event();
    if !parts.is_empty() {
        responses.content = Some(Content::new(Role::User, parts));
    }
    responses.actions = actions;
    Ok(Ran {
        responses,
        settled,
        asks,
    })
}

struct Done {
    /// The call as it ran, after callbacks.
    call: FunctionCall,
    response: Option<FunctionResponse>,
    actions: EventActions,
}

async fn execute_tool(
    agent: &LlmInner,
    tools: &[Arc<dyn Tool>],
    ctx: &InvocationContext,
    call: Call,
) -> Result<Done> {
    let Call { call, answer } = call;
    let tool_ctx = CallbackContext::new(ctx.clone(), call.id.clone()).with_confirmation(answer);
    let mut info = ToolCall {
        name: call.name,
        id: call.id,
        args: call.args,
    };
    let done = |info: ToolCall, value: Option<Value>, tool_ctx: &CallbackContext| Done {
        response: value.map(|value| FunctionResponse {
            id: info.id.clone(),
            name: info.name.clone(),
            response: into_object(value),
        }),
        call: FunctionCall {
            id: info.id,
            name: info.name,
            args: info.args,
        },
        actions: tool_ctx.take_actions(),
    };

    let Some(tool) = tools.iter().find(|t| t.name() == info.name) else {
        let available: Vec<&str> = tools.iter().map(|t| t.name()).collect();
        let message = format!(
            "Invoking `{}()` failed as no tool with that name is available. The tools you can call are: {}. You could retry, but it is IMPORTANT that you only call a tool from that list.",
            info.name,
            available.join(", ")
        );
        return Ok(done(info, Some(json!({ "error": message })), &tool_ctx));
    };

    let plugins = ctx.plugins();
    let mut early = None;
    match plugins.before_tool(&tool_ctx, info.clone()).await? {
        Ok(i) => info = i,
        Err(v) => early = Some(v),
    }
    if early.is_none() {
        for cb in &agent.before_tool {
            match cb(tool_ctx.clone(), info.clone()).await? {
                BeforeTool::Continue(i) => info = i,
                BeforeTool::Respond(v) => {
                    early = Some(v);
                    break;
                }
            }
        }
    }
    let mut result = match early {
        Some(v) => v,
        None => {
            match tool_ctx.tool_confirmation() {
                Some(answer) if !answer.confirmed => {
                    let value = json!({ "error": "This tool call is rejected." });
                    return Ok(done(info, Some(value), &tool_ctx));
                }
                Some(_) => {}
                None => {
                    if agent.confirm_tools.as_ref().is_some_and(|f| f(&info))
                        || tool.requires_confirmation(&tool_ctx, &info.args).await?
                    {
                        tool_ctx.request_confirmation(confirm::default_request(&info.name))?;
                        let value = json!({
                            "error": "This tool call requires confirmation, please approve or reject."
                        });
                        return Ok(done(info, Some(value), &tool_ctx));
                    }
                }
            }
            let span = crate::telemetry::tool_span(&info.name, info.id.as_deref());
            match tool
                .run(tool_ctx.clone(), info.args.clone())
                .instrument(span)
                .await
            {
                Ok(v) => v,
                Err(e) => match plugins.on_tool_error(&tool_ctx, &info, &e).await? {
                    Some(v) => v,
                    None => json!({ "error": e.to_string() }),
                },
            }
        }
    };
    match plugins.after_tool(&tool_ctx, &info, &result).await? {
        Some(replaced) => result = replaced,
        None => {
            for cb in &agent.after_tool {
                result = cb(tool_ctx.clone(), info.clone(), result).await?;
            }
        }
    }
    let no_answer_yet = tool.is_long_running() && is_empty(&result);
    Ok(done(info, (!no_answer_yet).then_some(result), &tool_ctx))
}

/// Whether a long-running tool's result says nothing yet.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// Function responses must be objects; other values become `{"result": v}`.
fn into_object(value: Value) -> JsonObject {
    match value {
        Value::Object(map) => map,
        other => {
            let mut map = JsonObject::new();
            map.insert("result".into(), other);
            map
        }
    }
}

fn merge_actions(into: &mut EventActions, from: EventActions) {
    into.state_delta.extend(from.state_delta);
    into.artifact_delta.extend(from.artifact_delta);
    into.requested_tool_confirmations
        .extend(from.requested_tool_confirmations);
    into.skip_summarization |= from.skip_summarization;
    into.escalate |= from.escalate;
    if from.transfer_to_agent.is_some() {
        into.transfer_to_agent = from.transfer_to_agent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_objects_are_wrapped() {
        assert_eq!(Value::Object(into_object(json!(3))), json!({"result": 3}));
        assert_eq!(Value::Object(into_object(json!({"a": 1}))), json!({"a": 1}));
        assert_eq!(
            Value::Object(into_object(Value::Null)),
            json!({"result": null})
        );
    }

    #[test]
    fn actions_merge() {
        let mut a = EventActions::default();
        a.state_delta.insert("x".into(), json!(1));
        let mut b = EventActions::default();
        b.state_delta.insert("x".into(), json!(2));
        b.state_delta.insert("y".into(), json!(3));
        b.skip_summarization = true;
        b.transfer_to_agent = Some("t".into());
        merge_actions(&mut a, b);
        assert_eq!(a.state_delta["x"], json!(2));
        assert_eq!(a.state_delta["y"], json!(3));
        assert!(a.skip_summarization);
        assert_eq!(a.transfer_to_agent.as_deref(), Some("t"));
        assert!(!a.escalate);
    }
}
