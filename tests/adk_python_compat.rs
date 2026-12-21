//! Writes sessions and an eval set exactly as adkit stores them, so that
//! `tests/interop/check_adkit_json.py` can load them with ADK Python's own
//! models. Together with `event_json.rs` (ADK Python's JSON read by adkit)
//! this checks the formats in both directions. Run by the `adk-python` CI
//! job; see `tests/interop/README.md`.
#![cfg(all(feature = "eval", feature = "testing"))]

use std::path::{Path, PathBuf};

use adkit::evaluation::{AgentEvaluator, EvalConfig, EvalSet};
use adkit::graph::{FnNode, NodeOutput, START, Workflow};
use adkit::prelude::*;
use adkit::testing::MockModel;
use futures::StreamExt;
use serde_json::{Value, json};

async fn session(runner: &Runner) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "s")))
        .await
        .unwrap()
        .unwrap()
}

fn weather_agent(model: MockModel) -> LlmAgent {
    let tool = FunctionTool::new(
        "get_weather",
        "Weather for a city.",
        |_: Value, _ctx: ToolContext| async move { Ok(json!({ "temp_c": 21 })) },
    )
    .unwrap();
    LlmAgent::builder("assistant")
        .model(model)
        .tool(tool)
        .output_key("last_reply")
        .build()
        .unwrap()
}

#[tokio::test]
#[ignore = "writes files for tests/interop/check_adkit_json.py"]
async fn write_json_for_adk_python() {
    let dir = PathBuf::from(std::env::var("ADKIT_COMPAT_DIR").expect("set ADKIT_COMPAT_DIR"));
    std::fs::create_dir_all(&dir).unwrap();

    // An LLM agent turn: a tool call, its result, the reply, a state change.
    let model = MockModel::new("m")
        .reply_function_call(
            "get_weather",
            json!({ "city": "Paris" }).as_object().unwrap().clone(),
        )
        .reply_text("It is 21 °C in Paris.");
    let runner = Runner::builder("app", weather_agent(model))
        .build()
        .unwrap();
    runner.ask("u", "s", "Weather in Paris?").await.unwrap();
    write(&dir, "llm_session.json", &session(&runner).await);

    // A tool call that waits for approval, and the turn that approves it.
    let pay = FunctionTool::new(
        "pay",
        "Pays an invoice.",
        |_: Value, _ctx: ToolContext| async move { Ok(json!({ "paid": true })) },
    )
    .unwrap()
    .require_confirmation();
    let model = MockModel::new("m")
        .reply_function_call("pay", json!({ "eur": 250 }).as_object().unwrap().clone())
        .reply_text("Paid.");
    let payer = LlmAgent::builder("payer")
        .model(model)
        .tool(pay)
        .build()
        .unwrap();
    let runner = Runner::builder("app", payer).build().unwrap();
    let asked = runner.ask("u", "s", "Pay it.").await;
    assert!(matches!(asked, Err(adkit::Error::InputRequired { .. })));
    let request = session(&runner).await.confirmation_requests().remove(0);
    let answer = Content::new(Role::User, [request.approve()]);
    let events: Vec<_> = runner.run("u", "s", answer).collect().await;
    assert!(events.iter().all(Result::is_ok));
    write(&dir, "confirmation_session.json", &session(&runner).await);

    // A graph workflow turn: a node output and a route choice.
    let check = FnNode::new("check", |_, _| async {
        Ok(NodeOutput::value(json!({ "amount": 250 })).route("large"))
    });
    let review = FnNode::new("review", |_, input| async move {
        Ok(NodeOutput::value(input).message(Content::model("Needs approval.")))
    });
    let wf = Workflow::builder("expenses")
        .node(check)
        .node(review)
        .edge(START, "check")
        .route("check", "large", "review")
        .build()
        .unwrap();
    let runner = Runner::builder("app", wf).build().unwrap();
    runner.ask("u", "s", "$250").await.unwrap();
    write(&dir, "graph_session.json", &session(&runner).await);

    // An eval set whose conversation is what the agent actually did.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/eval/home.evalset.json"
    );
    let mut set = EvalSet::load(path).unwrap();
    set.eval_cases.truncate(1);
    let model = MockModel::new("m")
        .reply_function_call(
            "get_weather",
            json!({ "city": "Paris" }).as_object().unwrap().clone(),
        )
        .reply_text("It is 21 °C in Paris.");
    let result = AgentEvaluator::new(weather_agent(model))
        .config(EvalConfig::new())
        .evaluate(&set)
        .await
        .unwrap();
    set.eval_cases[0].conversation = Some(result.cases[0].actual.clone());
    write(&dir, "evalset.json", &set);
}

fn write(dir: &Path, name: &str, value: &impl serde::Serialize) {
    std::fs::write(dir.join(name), serde_json::to_string_pretty(value).unwrap()).unwrap();
}
