//! OpenTelemetry export: adkit's spans as OpenTelemetry GenAI spans, in
//! memory and over OTLP/HTTP to a mock collector.
#![cfg(all(feature = "otel", feature = "testing"))]

use adkit::prelude::*;
use adkit::telemetry::otel;
use adkit::testing::MockModel;
use opentelemetry::trace::SpanKind;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;
use tracing_subscriber::layer::SubscriberExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Deserialize, JsonSchema)]
struct City {
    city: String,
}

fn runner() -> Runner {
    let weather =
        FunctionTool::new(
            "get_weather",
            "Weather for a city.",
            |args: City, _ctx: ToolContext| async move {
                Ok(json!({"city": args.city, "sky": "clear"}))
            },
        )
        .unwrap();
    let model = MockModel::new("mock-model")
        .reply_function_call(
            "get_weather",
            json!({"city": "Paris"}).as_object().unwrap().clone(),
        )
        .reply_text("It is clear in Paris.");
    let agent = LlmAgent::builder("forecaster")
        .model(model)
        .tool(weather)
        .build()
        .unwrap();
    Runner::builder("app", agent).build().unwrap()
}

fn attr(span: &SpanData, key: &str) -> Option<String> {
    span.attributes
        .iter()
        .find(|kv| kv.key.as_str() == key)
        .map(|kv| kv.value.to_string())
}

fn named<'a>(spans: &'a [SpanData], name: &str) -> &'a SpanData {
    spans.iter().find(|s| s.name == name).unwrap_or_else(|| {
        panic!(
            "no span {name:?} in {:?}",
            spans.iter().map(|s| &s.name).collect::<Vec<_>>()
        )
    })
}

#[tokio::test(flavor = "current_thread")]
async fn spans_export_as_genai_spans() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry().with(otel::layer(&provider));
    let guard = tracing::subscriber::set_default(subscriber);

    let reply = runner().ask("u", "s", "Weather in Paris?").await.unwrap();
    assert_eq!(reply, "It is clear in Paris.");
    drop(guard);
    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();

    let invocation = named(&spans, "invocation");
    let agent = named(&spans, "invoke_agent forecaster");
    let tool = named(&spans, "execute_tool get_weather");
    let chats: Vec<&SpanData> = spans
        .iter()
        .filter(|s| s.name == "chat mock-model")
        .collect();
    assert_eq!(chats.len(), 2);

    // Nesting: invocation > agent > (chat, tool).
    assert_eq!(agent.parent_span_id, invocation.span_context.span_id());
    for chat in &chats {
        assert_eq!(chat.parent_span_id, agent.span_context.span_id());
        assert_eq!(chat.span_kind, SpanKind::Client);
        assert_eq!(attr(chat, "gen_ai.operation.name").as_deref(), Some("chat"));
        assert_eq!(
            attr(chat, "gen_ai.request.model").as_deref(),
            Some("mock-model")
        );
    }
    assert_eq!(tool.parent_span_id, agent.span_context.span_id());
    assert_eq!(tool.span_kind, SpanKind::Internal);
    assert_eq!(
        attr(tool, "gen_ai.tool.name").as_deref(),
        Some("get_weather")
    );
    assert_eq!(
        attr(agent, "gen_ai.agent.name").as_deref(),
        Some("forecaster")
    );
    assert_eq!(attr(invocation, "session_id").as_deref(), Some("s"));
    let trace = invocation.span_context.trace_id();
    assert!(spans.iter().all(|s| s.span_context.trace_id() == trace));
    // No prompt or tool argument text is exported.
    for span in &spans {
        for kv in &span.attributes {
            let v = kv.value.to_string();
            assert!(!v.contains("Paris"), "{}={v}", kv.key);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spans_reach_an_otlp_collector() {
    let collector = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/traces"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&collector)
        .await;
    let endpoint = format!("{}/v1/traces", collector.uri());
    let provider = otel::otlp_tracer_provider("adkit-test", Some(&endpoint)).unwrap();
    let subscriber = tracing_subscriber::registry().with(otel::layer(&provider));
    {
        let _guard = tracing::subscriber::set_default(subscriber);
        runner().ask("u", "s", "Weather?").await.unwrap();
    }
    // Flushing blocks until the export finishes; keep it off the runtime's
    // threads so the mock collector can answer.
    tokio::task::spawn_blocking(move || {
        provider.force_flush().unwrap();
        provider.shutdown().unwrap();
    })
    .await
    .unwrap();

    let requests = collector.received_requests().await.unwrap();
    assert!(!requests.is_empty());
    let request = &requests[0];
    assert_eq!(
        request.headers.get("content-type").unwrap(),
        "application/x-protobuf"
    );
    // The protobuf body carries the service name and span names as strings.
    let body = String::from_utf8_lossy(&request.body);
    for expected in [
        "adkit-test",
        "invoke_agent forecaster",
        "chat mock-model",
        "execute_tool get_weather",
    ] {
        assert!(body.contains(expected), "missing {expected:?}");
    }
}
