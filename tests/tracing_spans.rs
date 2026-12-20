//! Tracing spans. Kept in their own test binary, in one test, because
//! `tracing` caches per-callsite interest globally and parallel tests
//! without a subscriber make span collection flaky.
#![cfg(feature = "testing")]

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use adkit::model::{LlmResponse, UsageMetadata};
use adkit::prelude::*;
use adkit::testing::MockModel;
use adkit::types::JsonObject;
use futures::stream;
use serde_json::json;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;

#[derive(Clone, Debug, Default)]
struct SpanRec {
    name: String,
    parent: Option<String>,
    fields: BTreeMap<String, String>,
}

#[derive(Clone, Default)]
struct Collector(Arc<Mutex<BTreeMap<u64, SpanRec>>>);

struct FieldVisitor<'a>(&'a mut BTreeMap<String, String>);

impl Visit for FieldVisitor<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.insert(
            field.name().to_owned(),
            format!("{value:?}").trim_matches('"').to_owned(),
        );
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().to_owned(), value.to_string());
    }
}

impl<S> Layer<S> for Collector
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut rec = SpanRec::default();
        attrs.record(&mut FieldVisitor(&mut rec.fields));
        rec.name = rec
            .fields
            .get("otel.name")
            .cloned()
            .unwrap_or_else(|| attrs.metadata().name().to_owned());
        let mut spans = self.0.lock().unwrap();
        rec.parent = ctx
            .span(id)
            .and_then(|s| s.parent())
            .and_then(|p| spans.get(&p.id().into_u64()).map(|r| r.name.clone()));
        spans.insert(id.into_u64(), rec);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, _ctx: Context<'_, S>) {
        if let Some(rec) = self.0.lock().unwrap().get_mut(&id.into_u64()) {
            values.record(&mut FieldVisitor(&mut rec.fields));
        }
    }
}

impl Collector {
    fn spans(&self) -> Vec<SpanRec> {
        self.0.lock().unwrap().values().cloned().collect()
    }

    fn find(&self, name: &str) -> SpanRec {
        self.spans()
            .into_iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no span {name:?} in {:#?}", self.spans()))
    }
}

/// Runs `f` on a current-thread runtime with `collector` as the subscriber.
fn traced<F: std::future::Future>(collector: &Collector, f: F) -> F::Output {
    let subscriber = tracing_subscriber::registry().with(collector.clone());
    tracing::subscriber::with_default(subscriber, || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    })
}

fn weather() -> FunctionTool {
    FunctionTool::new("get_weather", "Weather", |_: JsonObject, _| async {
        Ok(json!({"temp": 20}))
    })
    .unwrap()
}

fn spans_form_an_invocation_tree() {
    let collector = Collector::default();
    let mut answer = LlmResponse::text("It is 20 degrees.");
    answer.usage_metadata = Some({
        let mut u = UsageMetadata::default();
        u.prompt_token_count = Some(12);
        u.candidates_token_count = Some(5);
        u
    });
    let model = MockModel::new("mock-model")
        .reply_function_call("get_weather", JsonObject::new())
        .reply(answer);
    let agent = LlmAgent::builder("assistant")
        .model(model)
        .tool(weather())
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    traced(&collector, async {
        runner.ask("u1", "s1", "secret question").await.unwrap();
    });

    let inv = collector.find("invocation");
    assert_eq!(inv.parent, None);
    assert_eq!(inv.fields["app_name"], "app");
    assert_eq!(inv.fields["user_id"], "u1");
    assert_eq!(inv.fields["session_id"], "s1");
    assert!(inv.fields["invocation_id"].starts_with("e-"));

    let agent = collector.find("invoke_agent assistant");
    assert_eq!(agent.parent.as_deref(), Some("invocation"));
    assert_eq!(agent.fields["gen_ai.agent.name"], "assistant");

    let chats: Vec<_> = collector
        .spans()
        .into_iter()
        .filter(|s| s.name == "chat mock-model")
        .collect();
    assert_eq!(chats.len(), 2, "one span per model call");
    assert!(
        chats
            .iter()
            .all(|c| c.parent.as_deref() == Some("invoke_agent assistant"))
    );
    assert!(chats.iter().any(|c| {
        c.fields
            .get("gen_ai.usage.input_tokens")
            .map(String::as_str)
            == Some("12")
    }));
    assert!(chats.iter().any(|c| {
        c.fields
            .get("gen_ai.usage.output_tokens")
            .map(String::as_str)
            == Some("5")
    }));

    let tool = collector.find("execute_tool get_weather");
    assert_eq!(tool.parent.as_deref(), Some("invoke_agent assistant"));
    assert!(tool.fields["gen_ai.tool.call.id"].starts_with("adk-"));

    let all = format!("{:?}", collector.spans());
    assert!(
        !all.contains("secret question"),
        "prompts are never recorded"
    );
}

fn workflow_agents_nest_spans() {
    let collector = Collector::default();
    let step = |name: &str| {
        FnAgent::new(name, |ctx: InvocationContext| {
            let e = ctx.new_event().with_content(Content::model("ok"));
            Box::pin(stream::once(async move { Ok(e) }))
        })
        .unwrap()
    };
    let pipeline = SequentialAgent::builder("pipeline")
        .sub_agent(step("first"))
        .sub_agent(
            ParallelAgent::builder("fan")
                .sub_agent(step("left"))
                .build()
                .unwrap(),
        )
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    traced(&collector, async {
        runner.ask("u", "s", "x").await.unwrap();
    });
    assert_eq!(
        collector.find("invoke_agent pipeline").parent.as_deref(),
        Some("invocation")
    );
    assert_eq!(
        collector.find("invoke_agent first").parent.as_deref(),
        Some("invoke_agent pipeline")
    );
    assert_eq!(
        collector.find("invoke_agent fan").parent.as_deref(),
        Some("invoke_agent pipeline")
    );
    assert_eq!(
        collector.find("invoke_agent left").parent.as_deref(),
        Some("invoke_agent fan")
    );
}

#[test]
fn tracing_spans() {
    spans_form_an_invocation_tree();
    workflow_agents_nest_spans();
}
