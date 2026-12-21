//! Gemini client against a local mock HTTP server.
#![cfg(feature = "gemini")]

use std::time::Duration;

use adkit::model::{FunctionDeclaration, Gemini, GenerateConfig, LlmRequest, LlmResponse, Model};
use adkit::types::{Content, PartData};
use adkit::{Error, Result};
use futures::StreamExt;
use serde_json::{Value, json};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "test-key-abc";

fn client(server: &MockServer) -> Gemini {
    Gemini::builder("gemini-2.5-flash")
        .api_key(KEY)
        .base_url(server.uri())
        .build()
        .unwrap()
}

async fn collect(model: &Gemini, req: LlmRequest) -> Vec<Result<LlmResponse>> {
    model.generate(req).collect().await
}

fn sse(events: &[Value]) -> ResponseTemplate {
    let mut body = String::new();
    for e in events {
        body.push_str(&format!("data: {e}\r\n\r\n"));
    }
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

#[tokio::test]
async fn non_streaming_request_shape_and_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:generateContent"))
        .and(header("x-goog-api-key", KEY))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({
            "contents": [{"role": "user", "parts": [{"text": "What's the weather?"}]}],
            "systemInstruction": {"parts": [{"text": "Be brief."}]},
            "tools": [{"functionDeclarations": [{
                "name": "get_weather",
                "description": "Current weather for a city",
                "parametersJsonSchema": {"type": "object", "properties": {"city": {"type": "string"}}}
            }]}],
            "generationConfig": {"temperature": 0.1}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{
                "content": {"role": "model", "parts": [
                    {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}, "thoughtSignature": "AQI="}
                ]},
                "finishReason": "STOP"
            }],
            "usageMetadata": {"promptTokenCount": 20, "candidatesTokenCount": 5, "totalTokenCount": 25},
            "modelVersion": "gemini-2.5-flash-001",
            "responseId": "ignored-field"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let req = LlmRequest::new([Content::user("What's the weather?")])
        .with_system_instruction("Be brief.")
        .with_tool(
            FunctionDeclaration::new("get_weather", "Current weather for a city").with_parameters(
                json!({
                    "type": "object", "properties": {"city": {"type": "string"}}
                }),
            ),
        )
        .with_config(GenerateConfig::default().temperature(0.1));
    let out = collect(&client(&server), req).await;
    assert_eq!(out.len(), 1);
    let r = out.into_iter().next().unwrap().unwrap();
    assert!(!r.partial);
    assert!(r.turn_complete);
    assert!(r.finish_reason.as_ref().unwrap().is_stop());
    let content = r.content.unwrap();
    let call = content.function_calls().next().unwrap();
    assert_eq!(call.name, "get_weather");
    assert_eq!(call.args["city"], "Paris");
    assert_eq!(content.parts[0].thought_signature, Some(vec![1, 2]));
    let usage = r.usage_metadata.unwrap();
    assert_eq!(
        (usage.prompt_token_count, usage.total_token_count),
        (Some(20), Some(25))
    );
    assert_eq!(r.model_version.as_deref(), Some("gemini-2.5-flash-001"));
}

#[tokio::test]
async fn streaming_yields_partials_then_aggregate() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:streamGenerateContent"))
        .and(query_param("alt", "sse"))
        .and(header("x-goog-api-key", KEY))
        .respond_with(sse(&[
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "thinking", "thought": true}]}}]}),
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Hello, "}]}}]}),
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "world"}]}, "finishReason": "STOP"}],
                   "usageMetadata": {"totalTokenCount": 9}, "modelVersion": "v"}),
        ]))
        .expect(1)
        .mount(&server)
        .await;

    let req = LlmRequest::new([Content::user("hi")]).with_stream(true);
    let out: Vec<LlmResponse> = collect(&client(&server), req)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(out.len(), 4, "3 partials + 1 final");
    assert!(out[..3].iter().all(|r| r.partial));
    assert_eq!(out[1].text_content(), "Hello, ");
    assert!(!out[1].turn_complete);
    assert!(
        out[2].turn_complete,
        "fragment with finishReason completes the turn"
    );

    let last = &out[3];
    assert!(!last.partial && last.turn_complete);
    let parts = &last.content.as_ref().unwrap().parts;
    assert_eq!(parts.len(), 2);
    assert!(parts[0].thought);
    assert_eq!(parts[1].data, PartData::Text("Hello, world".into()));
    assert_eq!(last.text_content(), "Hello, world");
    assert_eq!(
        last.usage_metadata.as_ref().unwrap().total_token_count,
        Some(9)
    );
    assert_eq!(last.model_version.as_deref(), Some("v"));
}

#[tokio::test]
async fn http_error_maps_to_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {"code": 400, "message": "API key not valid.", "status": "INVALID_ARGUMENT"}
        })))
        .mount(&server)
        .await;
    for stream in [false, true] {
        let out = collect(
            &client(&server),
            LlmRequest::new([Content::user("x")]).with_stream(stream),
        )
        .await;
        assert_eq!(out.len(), 1, "stream={stream}");
        match &out[0] {
            Err(Error::Api {
                provider,
                status,
                code,
                message,
            }) => {
                assert_eq!(*provider, "gemini");
                assert_eq!(*status, 400);
                assert_eq!(code.as_deref(), Some("INVALID_ARGUMENT"));
                assert_eq!(message, "API key not valid.");
            }
            other => panic!("stream={stream}: {other:?}"),
        }
        let text = out[0].as_ref().unwrap_err().to_string();
        assert!(
            !text.contains(KEY),
            "error text must not contain the key: {text}"
        );
    }
}

#[tokio::test]
async fn error_event_mid_stream_ends_stream() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(sse(&[
            json!({"candidates": [{"content": {"parts": [{"text": "par"}]}}]}),
            json!({"error": {"code": 503, "message": "overloaded", "status": "UNAVAILABLE"}}),
            json!({"candidates": [{"content": {"parts": [{"text": "never"}]}}]}),
        ]))
        .mount(&server)
        .await;
    let out = collect(&client(&server), LlmRequest::new([]).with_stream(true)).await;
    assert_eq!(out.len(), 2);
    assert!(out[0].as_ref().unwrap().partial);
    assert!(
        matches!(&out[1], Err(Error::Api { status: 503, .. })),
        "{:?}",
        out[1]
    );
}

#[tokio::test]
async fn malformed_stream_event_is_invalid_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw("data: {not json\n\n", "text/event-stream"),
        )
        .mount(&server)
        .await;
    let out = collect(&client(&server), LlmRequest::new([]).with_stream(true)).await;
    assert_eq!(out.len(), 1);
    assert!(matches!(out[0], Err(Error::InvalidResponse(_))));
}

#[tokio::test]
async fn safety_block_is_an_error_response_not_err() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "promptFeedback": {"blockReason": "SAFETY", "blockReasonMessage": "blocked"}
        })))
        .mount(&server)
        .await;
    let out = collect(&client(&server), LlmRequest::new([Content::user("x")])).await;
    let r = out[0].as_ref().unwrap();
    assert_eq!(r.error_code.as_deref(), Some("SAFETY"));
    assert_eq!(r.error_message.as_deref(), Some("blocked"));
}

#[tokio::test]
async fn request_model_override_and_prefix() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-pro:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"parts": [{"text": "ok"}]}, "finishReason": "STOP"}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let mut req = LlmRequest::new([Content::user("x")]);
    req.model = Some("models/gemini-2.5-pro".into());
    let out = collect(&client(&server), req).await;
    assert_eq!(out[0].as_ref().unwrap().text_content(), "ok");

    let mut bad = LlmRequest::new([]);
    bad.model = Some("../admin".into());
    let out = collect(&client(&server), bad).await;
    assert!(matches!(out[0], Err(Error::InvalidArgument(_))));
}

#[tokio::test]
async fn nothing_is_sent_until_polled_and_drop_cancels() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .expect(0)
        .mount(&server)
        .await;
    let model = client(&server);
    let stream = model.generate(LlmRequest::new([]));
    drop(stream);
    // `expect(0)` is verified when the server is dropped.
}

#[tokio::test]
async fn timeout_is_a_transport_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(5)))
        .mount(&server)
        .await;
    let model = Gemini::builder("gemini-2.5-flash")
        .api_key(KEY)
        .base_url(server.uri())
        .timeout(Duration::from_millis(200))
        .build()
        .unwrap();
    let out = collect(&model, LlmRequest::new([])).await;
    assert!(matches!(out[0], Err(Error::Transport(_))), "{:?}", out[0]);
}

#[tokio::test]
async fn api_key_travels_only_in_header() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|req: &Request| {
            assert!(
                !req.url.as_str().contains(KEY),
                "key leaked into URL: {}",
                req.url
            );
            ResponseTemplate::new(200).set_body_json(json!({}))
        })
        .mount(&server)
        .await;
    for stream in [false, true] {
        let out = collect(&client(&server), LlmRequest::new([]).with_stream(stream)).await;
        assert!(out.iter().all(Result::is_ok), "{out:?}");
    }
}

#[tokio::test]
async fn streamed_final_response_matches_non_streaming() {
    let server = MockServer::start().await;
    let full = json!({
        "candidates": [{
            "content": {"role": "model", "parts": [
                {"text": "Let me check. "},
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
            ]},
            "finishReason": "STOP"
        }],
        "usageMetadata": {"promptTokenCount": 9, "candidatesTokenCount": 4, "totalTokenCount": 13},
        "modelVersion": "v1"
    });
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(full))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-2.5-flash:streamGenerateContent"))
        .respond_with(sse(&[
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Let me "}]}}]}),
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "check. "}]}}]}),
            json!({"candidates": [{"content": {"role": "model", "parts": [
                {"functionCall": {"name": "get_weather", "args": {"city": "Paris"}}}
            ]}, "finishReason": "STOP"}],
             "usageMetadata": {"promptTokenCount": 9, "candidatesTokenCount": 4, "totalTokenCount": 13},
             "modelVersion": "v1"}),
        ]))
        .mount(&server)
        .await;

    let model = client(&server);
    let req = LlmRequest::new([Content::user("weather?")]);
    let whole = collect(&model, req.clone()).await.pop().unwrap().unwrap();
    let streamed = collect(&model, req.with_stream(true))
        .await
        .pop()
        .unwrap()
        .unwrap();
    assert!(!streamed.partial);
    assert_eq!(streamed.content, whole.content);
    assert_eq!(streamed.finish_reason, whole.finish_reason);
    assert_eq!(streamed.usage_metadata, whole.usage_metadata);
    assert_eq!(streamed.model_version, whole.model_version);
    assert_eq!(streamed.turn_complete, whole.turn_complete);
}

#[tokio::test]
async fn vertex_ai_path_and_bearer_token() {
    use adkit::model::StaticToken;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(
            "/v1/projects/my-proj/locations/us-central1/publishers/google/models/gemini-2.5-flash:generateContent",
        ))
        .and(header("authorization", "Bearer ya29.token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"role": "model", "parts": [{"text": "hi"}]}, "finishReason": "STOP"}]
        })))
        .mount(&server)
        .await;
    let model = Gemini::builder("gemini-2.5-flash")
        .vertex("my-proj", "us-central1")
        .access_token_source(StaticToken::new("ya29.token"))
        .base_url(server.uri())
        .build()
        .unwrap();
    let out = collect(&model, LlmRequest::new([Content::user("hi")])).await;
    assert_eq!(out[0].as_ref().unwrap().text_content(), "hi");
    let requests = server.received_requests().await.unwrap();
    assert!(requests[0].headers.get("x-goog-api-key").is_none());
}

#[test]
fn vertex_configuration_is_validated() {
    use adkit::model::StaticToken;
    let no_token = Gemini::builder("m").vertex("p", "global").build();
    assert!(matches!(no_token, Err(Error::Configuration(_))));
    let both = Gemini::builder("m")
        .api_key("k")
        .access_token_source(StaticToken::new("t"))
        .build();
    assert!(matches!(both, Err(Error::Configuration(_))));
    let bad_project = Gemini::builder("m")
        .vertex("../x", "global")
        .access_token_source(StaticToken::new("t"))
        .build();
    assert!(matches!(bad_project, Err(Error::InvalidArgument(_))));
    let dbg = format!("{:?}", StaticToken::new("ya29.secret"));
    assert!(!dbg.contains("ya29.secret"), "{dbg}");
}

// ---- retries ----------------------------------------------------------------

fn retrying(server: &MockServer) -> Gemini {
    Gemini::builder("gemini-2.5-flash")
        .api_key(KEY)
        .base_url(server.uri())
        .retry(
            adkit::model::RetryPolicy::new()
                .max_attempts(3)
                .initial_delay(Duration::from_millis(5))
                .max_delay(Duration::from_millis(500)),
        )
        .build()
        .unwrap()
}

fn failure(status: u16) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({"error": {"message": "no", "code": status}}))
}

async fn attempts(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

#[tokio::test]
async fn an_overloaded_server_is_asked_again() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(failure(503))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(sse(&[
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Hi"}]}, "finishReason": "STOP"}]}),
        ]))
        .mount(&server)
        .await;
    let mut request = LlmRequest::new([Content::user("hi")]);
    request.stream = true;
    let out = collect(&retrying(&server), request).await;
    assert_eq!(out.last().unwrap().as_ref().unwrap().text_content(), "Hi");
    assert_eq!(attempts(&server).await, 3);
}

#[tokio::test]
async fn retries_end_and_hopeless_requests_are_not_repeated() {
    for (status, expected) in [(500, 3), (400, 1), (401, 1)] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(failure(status))
            .mount(&server)
            .await;
        let out = collect(&retrying(&server), LlmRequest::new([Content::user("hi")])).await;
        assert!(
            matches!(&out[..], [Err(Error::Api { status: s, .. })] if *s == status),
            "{out:?}"
        );
        assert_eq!(attempts(&server).await, expected, "{status}");
    }
}

#[tokio::test]
async fn the_wait_the_server_asks_for_is_kept() {
    // Short enough: waits that long. Too long: gives up at once.
    let info = |delay: &str| {
        json!({"error": {"code": 429, "message": "quota", "details": [
            {"@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": delay}
        ]}})
    };
    let cases = [
        (
            ResponseTemplate::new(429)
                .insert_header("retry-after-ms", "150")
                .set_body_json(json!({})),
            3,
        ),
        (ResponseTemplate::new(429).set_body_json(info("0.15s")), 3),
        (
            ResponseTemplate::new(429)
                .insert_header("retry-after", "60")
                .set_body_json(json!({})),
            1,
        ),
        (ResponseTemplate::new(429).set_body_json(info("37s")), 1),
    ];
    for (response, expected) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(response)
            .mount(&server)
            .await;
        let start = std::time::Instant::now();
        let out = collect(&retrying(&server), LlmRequest::new([Content::user("hi")])).await;
        assert!(out[0].is_err());
        assert_eq!(attempts(&server).await, expected);
        if expected > 1 {
            assert!(start.elapsed() >= Duration::from_millis(300));
        }
    }
}
