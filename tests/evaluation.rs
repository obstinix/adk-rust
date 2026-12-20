//! Agent evaluation: eval sets in ADK's format replayed against an LLM agent
//! with tools, driven by MockModel.
#![cfg(all(feature = "eval", feature = "testing"))]

use adkit::evaluation::{
    AgentEvaluator, EvalConfig, EvalSet, EvalStatus, MatchType, RESPONSE_MATCH_SCORE,
    TOOL_TRAJECTORY_AVG_SCORE,
};
use adkit::prelude::*;
use adkit::testing::MockModel;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize, JsonSchema)]
struct SetDevice {
    device_id: String,
    status: String,
}

#[derive(Deserialize, JsonSchema)]
struct Room {
    room: String,
}

fn agent(model: MockModel) -> LlmAgent {
    let set_device = FunctionTool::new(
        "set_device",
        "Turns a device on or off.",
        |args: SetDevice, _ctx: ToolContext| async move {
            Ok(json!({"device_id": args.device_id, "status": args.status}))
        },
    )
    .unwrap();
    let temperature = FunctionTool::new(
        "get_temperature",
        "Returns a room's temperature in Celsius.",
        |args: Room, _ctx: ToolContext| async move { Ok(json!({"room": args.room, "celsius": 22})) },
    )
    .unwrap();
    LlmAgent::builder("home_agent")
        .model(model)
        .instruction("You control the home of {user_name?}.")
        .tool(set_device)
        .tool(temperature)
        .build()
        .unwrap()
}

fn args(v: Value) -> adkit::types::JsonObject {
    v.as_object().unwrap().clone()
}

fn fixtures() -> (EvalSet, EvalConfig) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/eval");
    (
        EvalSet::load(format!("{dir}/home.evalset.json")).unwrap(),
        EvalConfig::load(format!("{dir}/eval_config.json")).unwrap(),
    )
}

fn metric(case: &adkit::evaluation::EvalCaseResult, name: &str) -> (Option<f64>, EvalStatus) {
    let m = case.metrics.iter().find(|m| m.metric == name).unwrap();
    (m.score, m.status)
}

#[tokio::test]
async fn a_well_behaved_agent_passes() {
    let (set, config) = fixtures();
    let model = MockModel::new("m")
        // Case 1.
        .reply_function_call(
            "set_device",
            args(json!({"device_id": "device_2", "status": "OFF"})),
        )
        .reply_text("device_2 is now turned off.")
        // Case 2, turn 1 and 2.
        .reply_function_call("get_temperature", args(json!({"room": "living room"})))
        .reply_text("It is 22 degrees Celsius in the living room.")
        .reply_text("You're welcome, Ada!");
    let result = AgentEvaluator::new(agent(model.clone()))
        .config(config)
        .evaluate(&set)
        .await
        .unwrap();
    assert!(result.passed(), "{}", result.summary());
    assert_eq!(result.eval_set_id, "home");

    let first = &result.cases[0];
    assert_eq!(
        metric(first, TOOL_TRAJECTORY_AVG_SCORE),
        (Some(1.0), EvalStatus::Passed)
    );
    assert_eq!(
        metric(first, RESPONSE_MATCH_SCORE),
        (Some(1.0), EvalStatus::Passed)
    );
    let actual = &first.actual[0];
    assert_eq!(actual.final_text(), "device_2 is now turned off.");
    assert_eq!(
        actual
            .intermediate_data
            .as_ref()
            .unwrap()
            .tool_responses
            .len(),
        1
    );

    // Two turns in one session: the second turn sees the session state
    // from the case's session_input.
    let second = &result.cases[1];
    assert_eq!(second.actual.len(), 2);
    let (score, _) = metric(second, RESPONSE_MATCH_SCORE);
    let score = score.unwrap();
    assert!(score > 0.6 && score < 1.0, "{score}");
    let requests = model.requests();
    let last = requests.last().unwrap();
    assert_eq!(
        last.system_instruction.as_ref().unwrap().text(),
        "You control the home of Ada."
    );
    // The second turn's history includes the first turn.
    assert!(last.contents.len() > 3);
}

#[tokio::test]
async fn wrong_tools_and_answers_fail() {
    let (set, config) = fixtures();
    let model = MockModel::new("m")
        .reply_function_call(
            "set_device",
            args(json!({"device_id": "device_3", "status": "OFF"})),
        )
        .reply_text("Done.")
        .reply_text("I don't know the temperature.")
        .reply_text("Bye.");
    let result = AgentEvaluator::new(agent(model))
        .config(config)
        .evaluate(&set)
        .await
        .unwrap();
    assert!(!result.passed());
    let first = &result.cases[0];
    assert_eq!(first.status, EvalStatus::Failed);
    assert_eq!(
        metric(first, TOOL_TRAJECTORY_AVG_SCORE),
        (Some(0.0), EvalStatus::Failed)
    );
    let second = &result.cases[1];
    // Turn 1 missed its tool call, turn 2 correctly made none: average 0.5.
    assert_eq!(metric(second, TOOL_TRAJECTORY_AVG_SCORE).0, Some(0.5));
    let m = second
        .metrics
        .iter()
        .find(|m| m.metric == TOOL_TRAJECTORY_AVG_SCORE)
        .unwrap();
    assert_eq!(m.per_invocation, [0.0, 1.0]);
    let summary = result.summary();
    assert!(summary.contains("turn_off_device: Failed"), "{summary}");
    assert!(
        summary.contains("tool_trajectory_avg_score: 0.000 (threshold 1)"),
        "{summary}"
    );

    // A looser match type accepts extra calls.
    let lenient = EvalConfig::new().tool_trajectory(1.0, MatchType::AnyOrder);
    let model = MockModel::new("m")
        .reply_function_call("get_temperature", args(json!({"room": "kitchen"})))
        .reply_function_call(
            "set_device",
            args(json!({"device_id": "device_2", "status": "OFF"})),
        )
        .reply_text("ok");
    let case = AgentEvaluator::new(agent(model))
        .config(lenient)
        .evaluate_case(&set.eval_cases[0])
        .await
        .unwrap();
    assert_eq!(case.status, EvalStatus::Passed, "{case:?}");
}

#[tokio::test]
async fn a_failing_run_is_reported_and_other_cases_continue() {
    let (set, config) = fixtures();
    let model = MockModel::new("m")
        .reply_error(Error::InvalidResponse("model unavailable".into()))
        .reply_function_call("get_temperature", args(json!({"room": "living room"})))
        .reply_text("The living room is 22 degrees Celsius.")
        .reply_text("You're welcome, Ada.");
    let result = AgentEvaluator::new(agent(model))
        .config(config)
        .evaluate(&set)
        .await
        .unwrap();
    let first = &result.cases[0];
    assert_eq!(first.status, EvalStatus::Failed);
    assert!(
        first
            .error
            .as_deref()
            .unwrap()
            .contains("model unavailable")
    );
    assert_eq!(
        result.cases[1].status,
        EvalStatus::Passed,
        "{}",
        result.summary()
    );
}

#[tokio::test]
async fn unsupported_cases_are_not_evaluated() {
    let set = EvalSet::from_json(
        r#"{"eval_set_id": "s", "eval_cases": [
            {"eval_id": "simulated", "conversation_scenario": {"starting_prompt": "hi"}}]}"#,
    )
    .unwrap();
    let result = AgentEvaluator::new(agent(MockModel::new("m")))
        .evaluate(&set)
        .await
        .unwrap();
    let case = &result.cases[0];
    assert_eq!(case.status, EvalStatus::Failed);
    assert!(case.error.as_deref().unwrap().contains("user simulation"));
    assert!(!result.passed());
}
