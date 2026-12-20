//! The LLM agent's step loop.

use std::sync::Arc;

use async_stream::try_stream;
use futures::StreamExt;
use futures::future::join_all;
use futures::stream;
use serde_json::{Value, json};
use tracing::Instrument;

use super::contents::{GENERATED_CALL_ID_PREFIX, build_contents};
use super::transfer::{self, TRANSFER_TOOL, TransferToAgentTool};
use super::{BeforeModel, BeforeTool, Instruction, LlmInner, ToolCall, instructions};
use crate::agent::tree::{find_parent, transfer_targets};
use crate::agent::{CallbackContext, EventStream, InvocationContext, StreamingMode};
use crate::model::{LlmRequest, LlmResponse, LlmResponseStream};
use crate::session::{Event, EventActions};
use crate::tool::Tool;
use crate::types::{Content, FunctionCall, FunctionResponse, JsonObject, Part, PartData, Role};
use crate::{Error, Result};

/// Runs steps until the model gives a final response, the invocation is
/// ended, or a step produces nothing.
pub(super) fn run(agent: Arc<LlmInner>, ctx: InvocationContext) -> EventStream {
    Box::pin(try_stream! {
        loop {
            if ctx.is_ended() {
                break;
            }
            let limit = ctx.run_config().max_llm_calls;
            if ctx.count_llm_call() > limit {
                Err(Error::LimitExceeded(format!(
                    "agent '{}' exceeded {limit} model calls in one invocation",
                    agent.name
                )))?;
            }

            let cb_ctx = CallbackContext::new(ctx.clone(), None);
            let (request, tools) = build_request(&agent, &ctx, &cb_ctx).await?;
            let model_span = crate::telemetry::model_span(request.model.as_deref().unwrap_or(agent.model.name()));
            let mut responses: LlmResponseStream = match before_model(&agent, &cb_ctx, request).await? {
                BeforeModel::Continue(request) => {
                    crate::telemetry::instrument(agent.model.generate(request), model_span.clone())
                }
                BeforeModel::Respond(response) => Box::pin(stream::once(async move { Ok(response) })),
            };

            let mut last: Option<Event> = None;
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
                save_output_key(&agent, &mut event);
                let calls: Vec<FunctionCall> = event.function_calls().cloned().collect();
                yield event.clone();

                if calls.is_empty() {
                    last = Some(event);
                    continue;
                }
                let response_event = execute_tools(&agent, &tools, &ctx, calls).await?;
                let transfer = response_event.actions.transfer_to_agent.clone();
                yield response_event.clone();
                last = Some(response_event);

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

/// The request for the next model call, and the tools available in this step
/// (the agent's tools plus `transfer_to_agent` when there are transfer
/// targets).
async fn build_request(
    agent: &LlmInner,
    ctx: &InvocationContext,
    cb_ctx: &CallbackContext,
) -> Result<(LlmRequest, Vec<Arc<dyn Tool>>)> {
    let instruction = match &agent.instruction {
        None => None,
        Some(Instruction::Template(t)) => {
            Some(ctx.with_session(|s| instructions::render(t, &s.state, &agent.name))?)
        }
        Some(Instruction::Provider(f)) => Some(f(ctx.clone()).await?),
    };
    let contents = ctx.with_session(|s| {
        build_contents(
            &s.events,
            &agent.name,
            ctx.branch(),
            agent.include_contents,
            ctx.node_turn(),
        )
    });
    let mut instruction = instruction.unwrap_or_default();
    let mut tools = agent.tools.clone();
    for toolset in &agent.toolsets {
        for tool in toolset.tools(cb_ctx).await? {
            if tools.iter().any(|t| t.name() == tool.name()) {
                return Err(crate::Error::Configuration(format!(
                    "agent '{}' has two tools named {:?}",
                    agent.name,
                    tool.name()
                )));
            }
            tools.push(tool);
        }
    }

    let targets = transfer_targets(ctx.root_agent(), ctx.agent());
    if !targets.is_empty() && !tools.iter().any(|t| t.name() == TRANSFER_TOOL) {
        let parent = find_parent(ctx.root_agent(), &agent.name)
            .filter(|p| targets.iter().any(|t| t.name() == p.name()))
            .map(|p| p.name().to_owned());
        if !instruction.is_empty() {
            instruction.push_str("\n\n");
        }
        instruction.push_str(&transfer::instructions(&targets, parent.as_deref()));
        tools.push(Arc::new(TransferToAgentTool::new(&targets)));
    }

    let mut request = LlmRequest::new(contents);
    if !instruction.is_empty() {
        request = request.with_system_instruction(instruction);
    }
    request.tools = tools
        .iter()
        .filter(|t| t.is_declared())
        .map(|t| t.declaration())
        .collect();
    request.config = agent.config.clone();
    request.stream = ctx.run_config().streaming_mode == StreamingMode::Sse;
    for tool in &tools {
        tool.process_request(cb_ctx.clone(), &mut request).await?;
    }
    Ok((request, tools))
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

fn save_output_key(agent: &LlmInner, event: &mut Event) {
    let Some(key) = &agent.output_key else {
        return;
    };
    if !event.is_final_response() {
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

/// Runs all calls concurrently and merges the results into one event, with
/// responses in call order and the tools' actions merged.
async fn execute_tools(
    agent: &LlmInner,
    tools: &[Arc<dyn Tool>],
    ctx: &InvocationContext,
    calls: Vec<FunctionCall>,
) -> Result<Event> {
    let results = join_all(
        calls
            .into_iter()
            .map(|call| execute_tool(agent, tools, ctx, call)),
    )
    .await;
    let mut parts = Vec::with_capacity(results.len());
    let mut actions = EventActions::default();
    for result in results {
        let (response, tool_actions) = result?;
        parts.push(Part::function_response(response));
        merge_actions(&mut actions, tool_actions);
    }
    let mut event = ctx
        .new_event()
        .with_content(Content::new(Role::User, parts));
    event.actions = actions;
    Ok(event)
}

async fn execute_tool(
    agent: &LlmInner,
    tools: &[Arc<dyn Tool>],
    ctx: &InvocationContext,
    call: FunctionCall,
) -> Result<(FunctionResponse, EventActions)> {
    let tool_ctx = CallbackContext::new(ctx.clone(), call.id.clone());
    let mut info = ToolCall {
        name: call.name,
        id: call.id,
        args: call.args,
    };
    let respond = |info: &ToolCall, value: Value, tool_ctx: &CallbackContext| {
        let response = FunctionResponse {
            id: info.id.clone(),
            name: info.name.clone(),
            response: into_object(value),
        };
        (response, tool_ctx.take_actions())
    };

    let Some(tool) = tools.iter().find(|t| t.name() == info.name) else {
        let available: Vec<&str> = tools.iter().map(|t| t.name()).collect();
        let message = format!(
            "Invoking `{}()` failed as no tool with that name is available. The tools you can call are: {}. You could retry, but it is IMPORTANT that you only call a tool from that list.",
            info.name,
            available.join(", ")
        );
        return Ok(respond(&info, json!({ "error": message }), &tool_ctx));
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
    Ok(respond(&info, result, &tool_ctx))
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
