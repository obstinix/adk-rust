//! One conformance suite for the non-Gemini providers: each provider runs
//! the same agent loop (a tool call, then an answer) against a mock HTTP
//! server, with and without streaming, and maps API errors the same way.
#![cfg(any(feature = "openai", feature = "anthropic"))]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use adkit::agent::{RunConfig, StreamingMode};
use adkit::prelude::*;
use adkit::tool::ToolContext;
use futures::StreamExt;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Deserialize, JsonSchema)]
struct City {
    city: String,
}

/// Runs the shared scenario: the model calls `get_weather` once, sees the
/// result, and answers. Returns the final answer and every event's text.
async fn run_weather_agent(model: Arc<dyn Model>, streaming: bool) -> (String, Vec<Event>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let tool = FunctionTool::new(
        "get_weather",
        "Current weather in a city",
        move |args: City, _ctx: ToolContext| {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok(json!({"city": args.city, "temp_c": 3}))
            }
        },
    )
    .unwrap();
    let agent = LlmAgent::builder("weather")
        .shared_model(model)
        .instruction("Answer briefly.")
        .tool(tool)
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .auto_create_session(true)
        .build()
        .unwrap();
    let mut config = RunConfig::default();
    if streaming {
        config.streaming_mode = StreamingMode::Sse;
    }
    let mut stream = runner.run_with_config("u", "s", Content::user("Weather in Oslo?"), config);
    let mut events = Vec::new();
    while let Some(event) = stream.next().await {
        events.push(event.expect("run succeeds"));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1, "the tool ran once");
    let answer = events
        .iter()
        .rev()
        .find(|e| e.is_final_response())
        .map(|e| e.content.as_ref().map(Content::text).unwrap_or_default())
        .unwrap_or_default();
    (answer, events)
}

fn sse(events: &[(&str, Value)]) -> ResponseTemplate {
    let mut body = String::new();
    for (name, data) in events {
        if !name.is_empty() {
            body.push_str(&format!("event: {name}\n"));
        }
        body.push_str(&format!("data: {data}\n\n"));
    }
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

fn assert_partials_then_final(events: &[Event], expected: &str) {
    let partial_text: String = events
        .iter()
        .filter(|e| e.partial)
        .filter_map(|e| e.content.as_ref().map(Content::text))
        .collect();
    assert_eq!(
        partial_text, expected,
        "streamed fragments add up to the answer"
    );
}

#[cfg(feature = "openai")]
mod openai {
    use super::*;
    use adkit::model::openai::OpenAi;

    async fn model(server: &MockServer) -> Arc<dyn Model> {
        Arc::new(
            OpenAi::builder("gpt-test")
                .api_key("sk-test")
                .base_url(format!("{}/v1", server.uri()))
                .build()
                .unwrap(),
        )
    }

    fn completion(message: Value, finish: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({
            "id": "c", "object": "chat.completion", "model": "gpt-test-1",
            "choices": [{"index": 0, "message": message, "finish_reason": finish}],
            "usage": {"prompt_tokens": 9, "completion_tokens": 3, "total_tokens": 12}
        }))
    }

    #[tokio::test]
    async fn agent_loop() {
        let server = MockServer::start().await;
        // The second call carries the tool result.
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains("\"role\":\"tool\""))
            .respond_with(completion(
                json!({"role": "assistant", "content": "3°C in Oslo."}),
                "stop",
            ))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(completion(
                json!({"role": "assistant", "content": null, "tool_calls": [{
                    "id": "call_1", "type": "function",
                    "function": {"name": "get_weather", "arguments": "{\"city\":\"Oslo\"}"}
                }]}),
                "tool_calls",
            ))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        let (answer, _) = run_weather_agent(model(&server).await, false).await;
        assert_eq!(answer, "3°C in Oslo.");

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0].headers.get("authorization").unwrap(),
            "Bearer sk-test"
        );
        let second: Value = serde_json::from_slice(&requests[1].body).unwrap();
        let tool_msg = second["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["role"] == "tool")
            .unwrap();
        assert_eq!(tool_msg["tool_call_id"], "call_1");
        assert_eq!(
            serde_json::from_str::<Value>(tool_msg["content"].as_str().unwrap()).unwrap(),
            json!({"city": "Oslo", "temp_c": 3})
        );
    }

    #[tokio::test]
    async fn agent_loop_streaming() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains("\"role\":\"tool\""))
            .respond_with(sse(&[
                ("", json!({"choices": [{"delta": {"content": "3°C "}}]})),
                ("", json!({"choices": [{"delta": {"content": "in Oslo."}, "finish_reason": "stop"}]})),
                ("", json!({"choices": [], "usage": {"prompt_tokens": 9, "completion_tokens": 3, "total_tokens": 12}})),
            ]))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(sse(&[
                ("", json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "call_1", "function": {"name": "get_weather", "arguments": "{\"ci"}}]}}]})),
                ("", json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "ty\":\"Oslo\"}"}}]}, "finish_reason": "tool_calls"}]})),
            ]))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        let (answer, events) = run_weather_agent(model(&server).await, true).await;
        assert_eq!(answer, "3°C in Oslo.");
        assert_partials_then_final(&events, "3°C in Oslo.");
        let body: Value =
            serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
        assert_eq!(body["stream"], true);
        assert_eq!(body["stream_options"]["include_usage"], true);
    }

    #[tokio::test]
    async fn api_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(429).set_body_json(json!({
                "error": {"message": "slow down", "type": "rate_limit_error", "code": "rate_limit_exceeded"}
            })))
            .mount(&server)
            .await;
        let mut stream = model(&server)
            .await
            .generate(LlmRequest::new([Content::user("hi")]));
        match stream.next().await.unwrap() {
            Err(Error::Api {
                provider,
                status,
                code,
                message,
            }) => {
                assert_eq!((provider, status), ("openai", 429));
                assert_eq!(code.as_deref(), Some("rate_limit_exceeded"));
                assert_eq!(message, "slow down");
            }
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(feature = "openai")]
mod responses {
    use super::*;
    use adkit::model::RetryPolicy;
    use adkit::model::openai::OpenAi;

    fn model(server: &MockServer) -> Arc<dyn Model> {
        let retry = RetryPolicy::new()
            .max_attempts(3)
            .initial_delay(std::time::Duration::from_millis(1));
        Arc::new(
            OpenAi::builder("gpt-test")
                .api_key("sk-test")
                .base_url(format!("{}/v1", server.uri()))
                .retry(retry)
                .build_responses()
                .unwrap(),
        )
    }

    fn response(output: Value) -> Value {
        json!({
            "id": "resp_1", "object": "response", "status": "completed", "model": "gpt-test-1",
            "output": output,
            "usage": {"input_tokens": 9, "output_tokens": 3, "total_tokens": 12}
        })
    }

    fn call_items() -> Value {
        json!([
            {"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "gAAA"},
            {"type": "function_call", "id": "fc_1", "call_id": "call_1", "status": "completed",
             "name": "get_weather", "arguments": "{\"city\":\"Oslo\"}"}
        ])
    }

    fn answer_items() -> Value {
        json!([{"type": "message", "id": "msg_1", "status": "completed", "role": "assistant",
                "phase": "final_answer",
                "content": [{"type": "output_text", "text": "3°C in Oslo.", "annotations": []}]}])
    }

    /// Answers the first request with a call, and one with its result with
    /// the answer.
    async fn serve(call: ResponseTemplate, answer: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        let request = || Mock::given(method("POST")).and(path("/v1/responses"));
        request()
            .and(body_string_contains("function_call_output"))
            .respond_with(answer)
            .mount(&server)
            .await;
        request()
            .respond_with(call)
            .up_to_n_times(1)
            .mount(&server)
            .await;
        server
    }

    /// The second request repeats the model's items unchanged, then the
    /// tool's result.
    async fn assert_history(server: &MockServer) {
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0].headers.get("authorization").unwrap(),
            "Bearer sk-test"
        );
        let second: Value = serde_json::from_slice(&requests[1].body).unwrap();
        assert_eq!(second["store"], false);
        assert_eq!(second["instructions"], "Answer briefly.");
        let input = second["input"].as_array().unwrap();
        assert_eq!(input[1..3], *call_items().as_array().unwrap());
        assert_eq!(input[3]["type"], "function_call_output");
        assert_eq!(input[3]["call_id"], "call_1");
        assert_eq!(
            serde_json::from_str::<Value>(input[3]["output"].as_str().unwrap()).unwrap(),
            json!({"city": "Oslo", "temp_c": 3})
        );
    }

    #[tokio::test]
    async fn agent_loop() {
        let json = |items| ResponseTemplate::new(200).set_body_json(response(items));
        let server = serve(json(call_items()), json(answer_items())).await;
        let (answer, _) = run_weather_agent(model(&server), false).await;
        assert_eq!(answer, "3°C in Oslo.");
        assert_history(&server).await;
    }

    #[tokio::test]
    async fn agent_loop_streaming() {
        let event = |name: &'static str, mut body: Value| {
            body["type"] = json!(name);
            (name, body)
        };
        let completed = |items| event("response.completed", json!({"response": response(items)}));
        let delta = |text: &str| {
            event(
                "response.output_text.delta",
                json!({"output_index": 0, "content_index": 0, "delta": text}),
            )
        };
        let server = serve(
            sse(&[
                event(
                    "response.created",
                    json!({"response": {"status": "in_progress"}}),
                ),
                event(
                    "response.function_call_arguments.delta",
                    json!({"output_index": 1, "delta": "{\"city\":"}),
                ),
                completed(call_items()),
            ]),
            sse(&[delta("3°C "), delta("in Oslo."), completed(answer_items())]),
        )
        .await;
        let (answer, events) = run_weather_agent(model(&server), true).await;
        assert_eq!(answer, "3°C in Oslo.");
        assert_partials_then_final(&events, "3°C in Oslo.");
        assert_history(&server).await;
    }

    async fn first(server: &MockServer) -> adkit::Result<adkit::model::LlmResponse> {
        let request = LlmRequest::new([Content::user("hi")]);
        model(server).generate(request).next().await.unwrap()
    }

    #[tokio::test]
    async fn a_rate_limit_is_retried_but_an_empty_account_is_not() {
        for (code, requests) in [("rate_limit_exceeded", 3), ("credit_balance_exhausted", 1)] {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .respond_with(ResponseTemplate::new(429).set_body_json(json!({
                    "error": {"message": "no", "type": "x", "code": code}
                })))
                .mount(&server)
                .await;
            match first(&server).await {
                Err(Error::Api {
                    status: 429,
                    code: got,
                    ..
                }) => {
                    assert_eq!(got.as_deref(), Some(code));
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(
                server.received_requests().await.unwrap().len(),
                requests,
                "{code}"
            );
        }
    }

    #[tokio::test]
    async fn a_retry_can_succeed() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(503).set_body_json(json!({
                "error": {"message": "busy", "code": "server_is_overloaded"}
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(response(answer_items())))
            .mount(&server)
            .await;
        assert_eq!(first(&server).await.unwrap().text_content(), "3°C in Oslo.");
    }
}

#[cfg(feature = "anthropic")]
mod anthropic {
    use super::*;
    use adkit::model::anthropic::Claude;

    async fn model(server: &MockServer) -> Arc<dyn Model> {
        let client = ::anthropic::Client::builder()
            .api_key("test-key")
            .base_url(server.uri())
            .max_retries(0)
            .build()
            .unwrap();
        Arc::new(Claude::new("claude-test", client).unwrap())
    }

    fn message(content: Value, stop: &str) -> Value {
        json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-test-1",
            "content": content, "stop_reason": stop, "stop_sequence": null,
            "container": null,
            "usage": {"input_tokens": 9, "output_tokens": 3,
                      "cache_creation_input_tokens": null, "cache_read_input_tokens": 2}
        })
    }

    #[tokio::test]
    async fn agent_loop() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .and(body_string_contains("tool_result"))
            .respond_with(ResponseTemplate::new(200).set_body_json(message(
                json!([{"type": "text", "text": "3°C in Oslo."}]),
                "end_turn",
            )))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(ResponseTemplate::new(200).set_body_json(message(
                json!([
                    {"type": "thinking", "thinking": "Need the weather.", "signature": "sig-abc"},
                    {"type": "redacted_thinking", "data": "opaque"},
                    {"type": "tool_use", "id": "toolu_1", "name": "get_weather", "input": {"city": "Oslo"}}
                ]),
                "tool_use",
            )))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        let (answer, events) = run_weather_agent(model(&server).await, false).await;
        assert_eq!(answer, "3°C in Oslo.");
        let usage = events[0].usage_metadata.clone().unwrap();
        assert_eq!(usage.prompt_token_count, Some(11));
        assert_eq!(usage.cached_content_token_count, Some(2));

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 2);
        let second: Value = serde_json::from_slice(&requests[1].body).unwrap();
        assert_eq!(second["system"], "Answer briefly.");
        // The signed thinking block and the tool call go back unchanged.
        assert_eq!(
            second["messages"][1]["content"],
            json!([
                {"type": "thinking", "thinking": "Need the weather.", "signature": "sig-abc"},
                {"type": "redacted_thinking", "data": "opaque"},
                {"type": "tool_use", "id": "toolu_1", "name": "get_weather", "input": {"city": "Oslo"}}
            ])
        );
        let result = &second["messages"][2]["content"][0];
        assert_eq!(result["type"], "tool_result");
        assert_eq!(result["tool_use_id"], "toolu_1");
    }

    fn stream_start() -> (&'static str, Value) {
        (
            "message_start",
            json!({"type": "message_start", "message": {
                "id": "msg_s", "type": "message", "role": "assistant", "model": "claude-test-1",
                "content": [], "stop_reason": null, "stop_sequence": null, "container": null,
                "usage": {"input_tokens": 9, "output_tokens": 1,
                          "cache_creation_input_tokens": null, "cache_read_input_tokens": null}
            }}),
        )
    }

    fn stream_end(stop: &str) -> [(&'static str, Value); 2] {
        [
            (
                "message_delta",
                json!({"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": null},
                       "usage": {"output_tokens": 5}}),
            ),
            ("message_stop", json!({"type": "message_stop"})),
        ]
    }

    #[tokio::test]
    async fn agent_loop_streaming() {
        let server = MockServer::start().await;
        let mut answer_events = vec![
            stream_start(),
            (
                "content_block_start",
                json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
            ),
            (
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "3°C "}}),
            ),
            (
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "in Oslo."}}),
            ),
            (
                "content_block_stop",
                json!({"type": "content_block_stop", "index": 0}),
            ),
        ];
        answer_events.extend(stream_end("end_turn"));
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .and(body_string_contains("tool_result"))
            .respond_with(sse(&answer_events))
            .mount(&server)
            .await;
        let mut call_events = vec![
            stream_start(),
            (
                "content_block_start",
                json!({"type": "content_block_start", "index": 0, "content_block": {"type": "tool_use", "id": "toolu_1", "name": "get_weather", "input": {}}}),
            ),
            (
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": "{\"city\":"}}),
            ),
            (
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0, "delta": {"type": "input_json_delta", "partial_json": "\"Oslo\"}"}}),
            ),
            (
                "content_block_stop",
                json!({"type": "content_block_stop", "index": 0}),
            ),
        ];
        call_events.extend(stream_end("tool_use"));
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(sse(&call_events))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        let (answer, events) = run_weather_agent(model(&server).await, true).await;
        assert_eq!(answer, "3°C in Oslo.");
        assert_partials_then_final(&events, "3°C in Oslo.");
        let body: Value =
            serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
        assert_eq!(body["stream"], true);
        assert_eq!(body["max_tokens"], 64_000);
    }

    #[tokio::test]
    async fn api_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(429).set_body_json(json!({
                "type": "error", "error": {"type": "rate_limit_error", "message": "slow down"}
            })))
            .mount(&server)
            .await;
        let mut stream = model(&server)
            .await
            .generate(LlmRequest::new([Content::user("hi")]));
        match stream.next().await.unwrap() {
            Err(Error::Api {
                provider,
                status,
                code,
                message,
            }) => {
                assert_eq!((provider, status), ("anthropic", 429));
                assert_eq!(code.as_deref(), Some("rate_limit_error"));
                assert_eq!(message, "slow down");
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn refusal_is_an_error_response() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(message(json!([]), "refusal")))
            .mount(&server)
            .await;
        let response = model(&server)
            .await
            .generate(LlmRequest::new([Content::user("hi")]))
            .next()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(response.error_code.as_deref(), Some("SAFETY"));
        assert!(response.content.is_none());
    }
}
