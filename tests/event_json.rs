//! Event JSON compatibility with the ADK Python field layout.
//! See `tests/fixtures/README.md` for how the fixtures were made.

use adkit::prelude::*;
use serde_json::{Value, json};

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// Asserts every key/value of `expected` (recursively) appears in `actual`.
fn assert_subset(expected: &Value, actual: &Value, path: &str) {
    match (expected, actual) {
        (Value::Object(e), Value::Object(a)) => {
            for (k, v) in e {
                let child = format!("{path}.{k}");
                let got = a
                    .get(k)
                    .unwrap_or_else(|| panic!("missing {child} in {actual}"));
                assert_subset(v, got, &child);
            }
        }
        (Value::Array(e), Value::Array(a)) => {
            assert_eq!(e.len(), a.len(), "length of {path}");
            for (i, (ev, av)) in e.iter().zip(a).enumerate() {
                assert_subset(ev, av, &format!("{path}[{i}]"));
            }
        }
        _ => assert_eq!(expected, actual, "value at {path}"),
    }
}

#[test]
fn reads_model_function_call_event() {
    let raw = fixture("python_model_function_call.json");
    let event: Event = serde_json::from_value(raw.clone()).unwrap();

    assert_eq!(event.author, "weather_agent");
    assert_eq!(event.invocation_id, "e-8d1f0b6a");
    assert!((event.timestamp.as_secs_f64() - 1_766_230_000.123_456).abs() < 1e-6);
    let call = event.function_calls().next().expect("one function call");
    assert_eq!(call.name, "get_weather");
    assert_eq!(call.id.as_deref(), Some("adk-6f1c2a"));
    assert_eq!(call.args["city"], "Paris");
    assert_eq!(
        event.content.as_ref().unwrap().parts[0]
            .thought_signature
            .as_deref(),
        Some(&b"signature"[..])
    );
    assert!(!event.is_final_response());
    assert!(event.finish_reason.as_ref().unwrap().is_stop());
    assert_eq!(event.model_version.as_deref(), Some("gemini-2.5-flash"));
    assert_eq!(
        event.usage_metadata.as_ref().unwrap().total_token_count,
        Some(49)
    );

    // Every field we model is written back unchanged.
    let written = serde_json::to_value(&event).unwrap();
    let modeled = json!({
        "id": raw["id"],
        "invocationId": raw["invocationId"],
        "author": raw["author"],
        "timestamp": raw["timestamp"],
        "content": raw["content"],
        "finishReason": raw["finishReason"],
        "usageMetadata": raw["usageMetadata"],
        "modelVersion": raw["modelVersion"],
        "actions": {"stateDelta": {}, "artifactDelta": {}}
    });
    assert_subset(&modeled, &written, "$");
}

#[test]
fn reads_tool_response_with_actions() {
    let raw = fixture("python_tool_response_with_state.json");
    let event: Event = serde_json::from_value(raw.clone()).unwrap();

    let a = &event.actions;
    assert!(a.skip_summarization);
    assert!(!a.escalate);
    assert_eq!(a.transfer_to_agent.as_deref(), Some("summarizer"));
    assert_eq!(a.state_delta["user:units"], "metric");
    assert_eq!(a.state_delta["app:requests"], 12);
    assert_eq!(a.artifact_delta["report.txt"], 2);
    assert_eq!(event.branch.as_deref(), Some("root.weather_agent"));
    assert!(event.long_running_tool_ids.contains("adk-6f1c2a"));
    assert_eq!(
        event.function_responses().next().unwrap().response["temp_c"],
        21
    );
    assert!(
        event.is_final_response(),
        "skip_summarization makes it final"
    );

    let written = serde_json::to_value(&event).unwrap();
    let mut expected_actions = raw["actions"].clone();
    let obj = expected_actions.as_object_mut().unwrap();
    obj.remove("requestedAuthConfigs");
    obj.remove("requestedToolConfirmations");
    obj.remove("escalate"); // false is omitted when writing
    assert_subset(&expected_actions, &written["actions"], "$.actions");
    assert_subset(&raw["content"], &written["content"], "$.content");
    assert_eq!(written["longRunningToolIds"], raw["longRunningToolIds"]);
    assert_eq!(written["branch"], raw["branch"]);
}

#[test]
fn reads_graph_node_events_written_by_adk_python() {
    let raw = fixture("python_graph_node_output.json");
    let event: Event = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(event.output, Some(json!({"amount": 250})));
    assert_eq!(event.node_info.as_ref().unwrap().path, "expenses/check");
    // ADK Python records route choices in `actions.route`; ADK Go and adkit
    // in `routes`. Both are read, and Python's survives a round trip.
    assert!(event.routes.is_empty());
    assert_eq!(event.route_values(), ["large", "7", "true"]);
    let written = serde_json::to_value(&event).unwrap();
    assert_eq!(written["actions"]["route"], raw["actions"]["route"]);
    assert_eq!(written["nodeInfo"], raw["nodeInfo"]);
}

#[test]
fn round_trip_is_stable() {
    for name in [
        "python_model_function_call.json",
        "python_tool_response_with_state.json",
        "python_graph_node_output.json",
    ] {
        let event: Event = serde_json::from_value(fixture(name)).unwrap();
        let once = serde_json::to_value(&event).unwrap();
        let twice =
            serde_json::to_value(serde_json::from_value::<Event>(once.clone()).unwrap()).unwrap();
        assert_eq!(once, twice, "{name}");
    }
}
