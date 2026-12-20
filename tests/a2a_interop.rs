//! Interoperability with ADK Python over A2A. Needs a running server, so the
//! tests are ignored by default; see `tests/interop/README.md`.
#![cfg(all(feature = "a2a", feature = "testing"))]

use adkit::a2a::{A2aServer, RemoteA2aAgent};
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use futures::TryStreamExt;

fn python_url() -> String {
    std::env::var("ADKIT_PYTHON_A2A_URL").expect("set ADKIT_PYTHON_A2A_URL")
}

/// Rust client, ADK Python server (`python_adk_server.py`).
#[tokio::test]
#[ignore = "needs ADK Python serving tests/interop/python_adk_server.py"]
async fn rust_client_calls_an_adk_python_agent() {
    for mode in [StreamingMode::None, StreamingMode::Sse] {
        let agent = RemoteA2aAgent::builder("echo")
            .agent_card_url(python_url())
            .build()
            .unwrap();
        let runner = Runner::builder("app", agent).build().unwrap();
        let config = RunConfig::default().streaming(mode);
        for (turn, text) in ["hello", "again"].into_iter().enumerate() {
            let events: Vec<Event> = runner
                .run_with_config("u", "s", Content::user(text), config.clone())
                .try_collect()
                .await
                .unwrap();
            let complete: Vec<&Event> = events.iter().filter(|e| !e.partial).collect();
            if mode == StreamingMode::Sse {
                // Streaming, ADK Python sends its intermediate steps as status
                // messages. (A non-streaming task carries only the final
                // artifact; ADK Python's own client shows only that too.)
                let call = complete
                    .iter()
                    .find_map(|e| e.function_calls().next().cloned())
                    .unwrap_or_else(|| panic!("no call in {complete:#?}"));
                assert_eq!(call.name, "lookup");
                assert_eq!(call.args["query"], text);
                let response = complete
                    .iter()
                    .find_map(|e| e.function_responses().next().cloned())
                    .unwrap();
                assert_eq!(response.response["found"], true);
            }
            let reply: Vec<String> = complete
                .iter()
                .map(|e| e.text())
                .filter(|t| !t.is_empty())
                .collect();
            // The Python agent counts the turns of its session: the context
            // id carries the conversation across turns.
            assert_eq!(reply, [format!("echo #{}: {text}", turn + 1)], "{mode:?}");
        }
    }
}

/// ADK Python client (`python_adk_client.py`), Rust server: serves an agent
/// until the client has called it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs ADK Python to run tests/interop/python_adk_client.py"]
async fn adk_python_client_calls_a_rust_agent() {
    let port: u16 = std::env::var("ADKIT_RUST_A2A_PORT")
        .map(|p| p.parse().unwrap())
        .unwrap_or(8766);
    let model = MockModel::new("m")
        .reply_function_call(
            "get_weather",
            serde_json::json!({"city": "Paris"})
                .as_object()
                .unwrap()
                .clone(),
        )
        .reply_text("It is clear in Paris.");
    let tool =
        FunctionTool::new(
            "get_weather",
            "Weather for a city.",
            |_: serde_json::Value, _ctx: ToolContext| async move {
                Ok(serde_json::json!({"sky": "clear"}))
            },
        )
        .unwrap();
    let agent = LlmAgent::builder("weather")
        .description("Knows the weather.")
        .model(model)
        .tool(tool)
        .build()
        .unwrap();
    let runner = Runner::builder("rust_app", agent).build().unwrap();
    let url = format!("http://127.0.0.1:{port}");
    let app = A2aServer::new(runner.clone(), &url).router();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    // Wait until the Python client has had its answer.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        let sessions = runner
            .session_service()
            .list_sessions(adkit::session::ListSessionsRequest::for_app("rust_app"))
            .await
            .unwrap();
        if let Some(found) = sessions.first() {
            let s = runner
                .session_service()
                .get_session(GetSessionRequest::new(SessionKey::new(
                    "rust_app",
                    found.user_id.clone(),
                    found.id.clone(),
                )))
                .await
                .unwrap()
                .unwrap();
            if s.events.iter().any(|e| e.text() == "It is clear in Paris.") {
                break;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the Python client never called"
        );
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    // Give the response time to reach the client before stopping.
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    server.abort();
}
