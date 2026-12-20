//! A2A: adkit agents served over HTTP with the official a2a-rs server, and
//! called with RemoteA2aAgent and with the a2a-rs client directly.
#![cfg(all(feature = "a2a", feature = "testing"))]

use adkit::a2a::types::event::StreamResponse;
use adkit::a2a::types::{
    Message, Part as A2aPart, PartContent, Role as A2aRole, SendMessageRequest,
    SendMessageResponse, TaskState,
};
use adkit::a2a::{A2aServer, RemoteA2aAgent};
use adkit::graph::{FnNode, NodeOutput, RequestInput, START, Workflow};
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use futures::{StreamExt, TryStreamExt};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// Serves `runner` on a free local port and returns its base URL.
async fn serve(server: impl FnOnce(&str) -> A2aServer) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let app = server(&url).router();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

#[derive(Deserialize, JsonSchema)]
struct City {
    city: String,
}

fn weather_agent(model: MockModel) -> LlmAgent {
    let tool =
        FunctionTool::new(
            "get_weather",
            "Weather for a city.",
            |args: City, _ctx: ToolContext| async move {
                Ok(json!({"city": args.city, "sky": "clear"}))
            },
        )
        .unwrap();
    LlmAgent::builder("weather")
        .description("Knows the weather.")
        .model(model)
        .tool(tool)
        .build()
        .unwrap()
}

fn remote(url: &str) -> Runner {
    let agent = RemoteA2aAgent::builder("forecaster")
        .agent_card_url(url)
        .build()
        .unwrap();
    Runner::builder("client_app", agent).build().unwrap()
}

async fn session(runner: &Runner, app: &str, user: &str, id: &str) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new(app, user, id)))
        .await
        .unwrap()
        .unwrap()
}

fn meta(event: &Event, key: &str) -> Option<String> {
    event
        .custom_metadata
        .as_ref()?
        .get(key)?
        .as_str()
        .map(str::to_owned)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_remote_agent_converses_over_a2a() {
    let model = MockModel::new("m")
        .reply_function_call(
            "get_weather",
            json!({"city": "Paris"}).as_object().unwrap().clone(),
        )
        .reply_text("It is clear in Paris.")
        .reply_text("You are welcome.");
    let server_runner = Runner::builder("server_app", weather_agent(model.clone()))
        .build()
        .unwrap();
    let served = server_runner.clone();
    let url = serve(move |url| A2aServer::new(served, url)).await;
    let client = remote(&url);

    let reply = client.ask("u", "s", "Weather in Paris?").await.unwrap();
    assert_eq!(reply, "It is clear in Paris.");

    // The client session holds the remote agent's tool call, result and reply.
    let s = session(&client, "client_app", "u", "s").await;
    let remote_events: Vec<&Event> = s
        .events
        .iter()
        .filter(|e| e.author == "forecaster")
        .collect();
    assert_eq!(remote_events.len(), 3, "{remote_events:#?}");
    assert_eq!(
        remote_events[0].function_calls().next().unwrap().name,
        "get_weather"
    );
    assert_eq!(
        remote_events[1]
            .function_responses()
            .next()
            .unwrap()
            .response["sky"],
        "clear"
    );
    let context_id = meta(remote_events[2], "a2a:context_id").unwrap();
    assert!(
        remote_events
            .iter()
            .all(|e| meta(e, "a2a:context_id").as_deref() == Some(&context_id))
    );

    // A second turn continues the same remote conversation.
    let reply = client.ask("u", "s", "Thanks!").await.unwrap();
    assert_eq!(reply, "You are welcome.");
    let server_session = session(
        &server_runner,
        "server_app",
        &format!("A2A_USER_{context_id}"),
        &context_id,
    )
    .await;
    let user_texts: Vec<String> = server_session
        .events
        .iter()
        .filter(|e| e.author == "user")
        .map(Event::text)
        .collect();
    assert_eq!(user_texts, ["Weather in Paris?", "Thanks!"]);
    // The remote model saw the whole conversation on the second turn.
    assert_eq!(model.requests().last().unwrap().contents.len(), 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn responses_stream_as_partial_events() {
    let model = MockModel::new("m").reply_streamed_text(["It is ", "clear ", "today."]);
    let url = serve(move |url| {
        let runner = Runner::builder("server_app", weather_agent(model))
            .build()
            .unwrap();
        A2aServer::new(runner, url).streaming(StreamingMode::Sse)
    })
    .await;
    let client = remote(&url);
    let config = RunConfig::default().streaming(StreamingMode::Sse);
    let events: Vec<Event> = client
        .run_with_config("u", "s", Content::user("Weather?"), config)
        .try_collect()
        .await
        .unwrap();
    let partial: Vec<String> = events
        .iter()
        .filter(|e| e.partial)
        .map(Event::text)
        .collect();
    assert_eq!(partial, ["It is ", "clear ", "today."]);
    let complete: Vec<String> = events
        .iter()
        .filter(|e| !e.partial)
        .map(Event::text)
        .collect();
    assert_eq!(complete, ["It is clear today."]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a2a_clients_see_adk_parts_and_metadata() {
    let model = MockModel::new("m")
        .reply_function_call(
            "get_weather",
            json!({"city": "Oslo"}).as_object().unwrap().clone(),
        )
        .reply_text("Clear in Oslo.")
        .reply_text("Still clear.");
    let url = serve(move |url| {
        A2aServer::new(
            Runner::builder("server_app", weather_agent(model))
                .build()
                .unwrap(),
            url,
        )
    })
    .await;

    // The card is served at the well-known path.
    let card = a2a_client::agent_card::AgentCardResolver::new(None)
        .resolve(&url)
        .await
        .unwrap();
    assert_eq!(card.name, "weather");
    assert_eq!(card.description, "Knows the weather.");
    assert_eq!(card.supported_interfaces.len(), 2);

    let client = a2a_client::A2AClientFactory::builder()
        .build()
        .create_from_card(&card)
        .await
        .unwrap();
    let request = SendMessageRequest {
        message: Message::new(A2aRole::User, vec![A2aPart::text("Weather in Oslo?")]),
        configuration: None,
        metadata: None,
        tenant: None,
    };
    let SendMessageResponse::Task(task) = client.send_message(&request).await.unwrap() else {
        panic!("expected a task");
    };
    assert_eq!(task.status.state, TaskState::Completed);
    let artifacts = task.artifacts.unwrap();
    assert_eq!(artifacts.len(), 3);
    let call = &artifacts[0].parts[0];
    let PartContent::Data(data) = &call.content else {
        panic!("{call:?}")
    };
    assert_eq!(data["name"], "get_weather");
    let part_meta = call.metadata.as_ref().unwrap();
    assert_eq!(part_meta["adk_type"], "function_call");
    assert_eq!(part_meta["adk_is_long_running"], false);
    assert_eq!(
        artifacts[1].parts[0].metadata.as_ref().unwrap()["adk_type"],
        "function_response"
    );
    assert_eq!(artifacts[2].parts[0].as_text(), Some("Clear in Oslo."));
    let artifact_meta = artifacts[2].metadata.as_ref().unwrap();
    assert_eq!(artifact_meta["adk_author"], "weather");
    assert_eq!(artifact_meta["adk_app_name"], "server_app");
    assert_eq!(
        artifact_meta["adk_session_id"],
        Value::String(task.context_id.clone())
    );

    // Streaming: working, three artifacts, completed.
    let states: Vec<String> = client
        .send_streaming_message(&request)
        .await
        .unwrap()
        .map(|r| match r.unwrap() {
            StreamResponse::StatusUpdate(u) => format!("{:?}", u.status.state),
            StreamResponse::ArtifactUpdate(_) => "artifact".into(),
            StreamResponse::Task(_) => "task".into(),
            StreamResponse::Message(_) => "message".into(),
        })
        .collect()
        .await;
    assert!(states.ends_with(&["Completed".to_owned()]), "{states:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_remote_request_for_input_pauses_and_resumes() {
    let approval = FnNode::new("approve", |_, input| async move {
        Ok(NodeOutput::request_input(
            RequestInput::new(format!("Ship {input}?")).id("ship-ok"),
        ))
    });
    let ship = FnNode::new("ship", |_, answer: Value| async move {
        let text = format!("Answer was {answer}; shipping.");
        Ok(NodeOutput::new().message(Content::model(text)))
    });
    let workflow = Workflow::builder("release")
        .node(approval)
        .node(ship)
        .edge(START, "approve")
        .edge("approve", "ship")
        .build()
        .unwrap();
    let url = serve(move |url| {
        A2aServer::new(
            Runner::builder("server_app", workflow).build().unwrap(),
            url,
        )
    })
    .await;

    for streaming in [StreamingMode::None, StreamingMode::Sse] {
        let client = remote(&url);
        let config = RunConfig::default().streaming(streaming);
        let events: Vec<Event> = client
            .run_with_config("u", "s", Content::user("v2"), config.clone())
            .try_collect()
            .await
            .unwrap();
        let calls: Vec<_> = events
            .iter()
            .flat_map(|e| e.function_calls().cloned())
            .collect();
        assert_eq!(calls.len(), 1, "{streaming:?}: {events:#?}");
        assert_eq!(calls[0].args["message"], "Ship \"v2\"?");
        let paused = events
            .iter()
            .find(|e| !e.long_running_tool_ids.is_empty())
            .unwrap();
        assert!(paused.long_running_tool_ids.contains("ship-ok"));
        assert_eq!(
            meta(events.last().unwrap(), "a2a:task_state").as_deref(),
            Some("input_required")
        );

        // The user's answer continues the same remote task.
        let events: Vec<Event> = client
            .run_with_config("u", "s", Content::user("yes"), config)
            .try_collect()
            .await
            .unwrap();
        let text: Vec<String> = events
            .iter()
            .map(Event::text)
            .filter(|t| !t.is_empty())
            .collect();
        assert_eq!(text, ["Answer was \"yes\"; shipping."], "{streaming:?}");
        let task_ids: std::collections::BTreeSet<_> = session(&client, "client_app", "u", "s")
            .await
            .events
            .iter()
            .filter_map(|e| meta(e, "a2a:task_id"))
            .collect();
        assert_eq!(task_ids.len(), 1, "{streaming:?}: {task_ids:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_failures_become_error_events() {
    let model = MockModel::new("m").reply_error(Error::InvalidResponse("secret detail".into()));
    let url = serve(move |url| {
        A2aServer::new(
            Runner::builder("server_app", weather_agent(model))
                .build()
                .unwrap(),
            url,
        )
    })
    .await;
    let client = remote(&url);
    let events: Vec<Event> = client
        .run("u", "s", Content::user("Weather?"))
        .try_collect()
        .await
        .unwrap();
    let failed = events.iter().find(|e| e.error_code.is_some()).unwrap();
    assert_eq!(failed.error_code.as_deref(), Some("A2A_TASK_FAILED"));
    // Internal error details stay on the server.
    assert_eq!(failed.error_message.as_deref(), Some("agent run failed"));
    let err = client.ask("u", "s2", "Weather?").await.unwrap_err();
    assert!(matches!(err, Error::ModelError { .. }), "{err:?}");

    // An unreachable server is an error, not a silent empty reply.
    let gone = RemoteA2aAgent::builder("gone")
        .agent_card_url("http://127.0.0.1:9")
        .build()
        .unwrap();
    let runner = Runner::builder("app", gone).build().unwrap();
    assert!(runner.ask("u", "s", "hi").await.is_err());
    assert!(RemoteA2aAgent::builder("no_card").build().is_err());
}
