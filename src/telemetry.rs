//! Tracing spans.
//!
//! `adkit` emits [`tracing`] spans; it does not install a subscriber. Spans
//! follow the OpenTelemetry GenAI semantic conventions so that, with
//! `tracing-opentelemetry`, they export as standard GenAI spans:
//!
//! | Span | `otel.name` | Fields |
//! |---|---|---|
//! | `invocation` | `invocation` | `app_name`, `user_id`, `session_id`, `invocation_id` |
//! | `invoke_agent` | `invoke_agent {agent}` | `gen_ai.operation.name`, `gen_ai.agent.name` |
//! | `chat` | `chat {model}` | `gen_ai.operation.name`, `gen_ai.request.model`, `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens` |
//! | `execute_tool` | `execute_tool {tool}` | `gen_ai.operation.name`, `gen_ai.tool.name`, `gen_ai.tool.call.id` |
//!
//! Spans nest: an invocation contains agent spans, which contain model and
//! tool spans. Prompts, responses and tool arguments are never recorded.

use std::pin::Pin;
use std::task::{Context, Poll};

use futures::Stream;
use futures::stream::BoxStream;
use tracing::Span;

/// A stream whose polls run inside `span`.
pub(crate) struct Instrumented<T> {
    inner: BoxStream<'static, T>,
    span: Span,
}

impl<T> Stream for Instrumented<T> {
    type Item = T;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let this = &mut *self;
        let _entered = this.span.enter();
        this.inner.as_mut().poll_next(cx)
    }
}

/// Runs every poll of `stream` inside `span`.
pub(crate) fn instrument<T: 'static>(
    stream: BoxStream<'static, T>,
    span: Span,
) -> BoxStream<'static, T> {
    Box::pin(Instrumented {
        inner: stream,
        span,
    })
}

pub(crate) fn invocation_span(app: &str, user: &str, session: &str, invocation_id: &str) -> Span {
    tracing::info_span!(
        "invocation",
        otel.name = "invocation",
        app_name = app,
        user_id = user,
        session_id = session,
        invocation_id = invocation_id,
    )
}

pub(crate) fn agent_span(agent: &str) -> Span {
    tracing::info_span!(
        "invoke_agent",
        otel.name = %format!("invoke_agent {agent}"),
        gen_ai.operation.name = "invoke_agent",
        gen_ai.agent.name = agent,
    )
}

pub(crate) fn model_span(model: &str) -> Span {
    tracing::info_span!(
        "chat",
        otel.name = %format!("chat {model}"),
        gen_ai.operation.name = "chat",
        gen_ai.request.model = model,
        gen_ai.usage.input_tokens = tracing::field::Empty,
        gen_ai.usage.output_tokens = tracing::field::Empty,
    )
}

pub(crate) fn tool_span(tool: &str, call_id: Option<&str>) -> Span {
    tracing::info_span!(
        "execute_tool",
        otel.name = %format!("execute_tool {tool}"),
        gen_ai.operation.name = "execute_tool",
        gen_ai.tool.name = tool,
        gen_ai.tool.call.id = call_id.unwrap_or_default(),
    )
}
