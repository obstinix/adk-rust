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
//! `chat` spans are of kind CLIENT (`otel.kind`), as the conventions specify
//! for calls to a model service; the others are INTERNAL.
//!
//! With the `otel` feature, the `otel` module exports these spans over OTLP.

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
        otel.kind = "client",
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

/// OpenTelemetry export of `adkit`'s spans (feature `otel`).
///
/// [`otlp_tracer_provider`](otel::otlp_tracer_provider) builds a tracer
/// provider that sends spans over OTLP (HTTP with protobuf) to the given
/// endpoint or, without one, where the standard `OTEL_EXPORTER_OTLP_*`
/// environment variables say (by default `http://localhost:4318/v1/traces`). [`layer`](otel::layer) turns a
/// provider into a `tracing` layer:
///
/// ```no_run
/// use tracing_subscriber::layer::SubscriberExt;
///
/// # fn main() -> adkit::Result<()> {
/// let provider = adkit::telemetry::otel::otlp_tracer_provider("my-agent", None)?;
/// let subscriber = tracing_subscriber::registry().with(adkit::telemetry::otel::layer(&provider));
/// tracing::subscriber::set_global_default(subscriber).expect("no other subscriber");
/// // ... run agents ...
/// provider.shutdown().ok(); // flushes the remaining spans
/// # Ok(())
/// # }
/// ```
///
/// The exporter sends from a background thread with a blocking HTTP client,
/// so it works with any async runtime. Any other OpenTelemetry exporter can
/// be used with [`layer`](otel::layer) too.
#[cfg(feature = "otel")]
pub mod otel {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_otlp::WithExportConfig as _;
    use opentelemetry_sdk::Resource;
    use opentelemetry_sdk::trace::{SdkTracerProvider, Tracer};
    use tracing_opentelemetry::OpenTelemetryLayer;
    use tracing_subscriber::registry::LookupSpan;

    pub use opentelemetry_sdk::trace::SdkTracerProvider as TracerProvider;

    use crate::{Error, Result};

    /// A tracer provider exporting spans over OTLP/HTTP in batches, with
    /// `service.name` set to `service_name`.
    ///
    /// `endpoint` is the full traces URL, such as
    /// `http://collector:4318/v1/traces`; `None` reads
    /// `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` or `OTEL_EXPORTER_OTLP_ENDPOINT`.
    pub fn otlp_tracer_provider(
        service_name: &str,
        endpoint: Option<&str>,
    ) -> Result<SdkTracerProvider> {
        let mut builder = opentelemetry_otlp::SpanExporter::builder().with_http();
        if let Some(endpoint) = endpoint {
            builder = builder.with_endpoint(endpoint);
        }
        let exporter = builder
            .build()
            .map_err(|e| Error::Configuration(format!("cannot build the OTLP exporter: {e}")))?;
        Ok(SdkTracerProvider::builder()
            .with_batch_exporter(exporter)
            .with_resource(
                Resource::builder()
                    .with_service_name(service_name.to_owned())
                    .build(),
            )
            .build())
    }

    /// A `tracing` layer that records spans through `provider`, under the
    /// instrumentation scope `adkit`.
    pub fn layer<S>(provider: &SdkTracerProvider) -> OpenTelemetryLayer<S, Tracer>
    where
        S: tracing::Subscriber + for<'span> LookupSpan<'span>,
    {
        tracing_opentelemetry::layer().with_tracer(provider.tracer("adkit"))
    }
}
