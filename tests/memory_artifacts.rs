//! Artifacts and memory through agents, tools and callbacks.
#![cfg(feature = "testing")]

use std::sync::Arc;

use adkit::artifact::{ArtifactKey, ArtifactService, InMemoryArtifactService};
use adkit::memory::{InMemoryMemoryService, MemoryService};
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use adkit::tool::{LoadArtifactsTool, LoadMemoryTool, PreloadMemoryTool};
use adkit::types::JsonObject;
use serde_json::{Value, json};

fn obj(v: Value) -> JsonObject {
    v.as_object().cloned().unwrap()
}

async fn stored(runner: &Runner, session: &str) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", session)))
        .await
        .unwrap()
        .unwrap()
}

fn report_tool() -> FunctionTool {
    FunctionTool::new(
        "write_report",
        "Writes a report",
        |_: JsonObject, ctx: ToolContext| async move {
            let version = ctx
                .save_artifact("report.txt", Part::text("Q4 numbers"))
                .await?;
            Ok(json!({ "version": version }))
        },
    )
    .unwrap()
}

#[tokio::test]
async fn tools_save_versioned_artifacts_recorded_in_events() {
    let artifacts = Arc::new(InMemoryArtifactService::new());
    let model = MockModel::new("m")
        .reply_function_call("write_report", JsonObject::new())
        .reply_text("saved")
        .reply_function_call("write_report", JsonObject::new())
        .reply_text("saved again");
    let agent = LlmAgent::builder("a")
        .model(model)
        .tool(report_tool())
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .shared_artifact_service(artifacts.clone())
        .build()
        .unwrap();
    runner.ask("u", "s", "write it").await.unwrap();
    runner.ask("u", "s", "again").await.unwrap();

    let s = stored(&runner, "s").await;
    let deltas: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| e.actions.artifact_delta.get("report.txt").copied())
        .collect();
    assert_eq!(deltas, [0, 1]);
    let key = ArtifactKey::new("app", "u", "s", "report.txt");
    assert_eq!(
        artifacts.list_versions(key.clone()).await.unwrap(),
        vec![0, 1]
    );
    assert_eq!(
        artifacts.load_artifact(key, Some(0)).await.unwrap(),
        Some(Part::text("Q4 numbers"))
    );
}

#[tokio::test]
async fn missing_artifact_service_is_reported_to_the_model() {
    let model = MockModel::new("m")
        .reply_function_call("write_report", JsonObject::new())
        .reply_text("sorry");
    let agent = LlmAgent::builder("a")
        .model(model)
        .tool(report_tool())
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    let s = stored(&runner, "s").await;
    let error = s.events[2].function_responses().next().unwrap().response["error"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(error.contains("no artifact service"), "{error}");
}

#[tokio::test]
async fn callbacks_can_save_and_load_artifacts() {
    let agent = LlmAgent::builder("a")
        .model(MockModel::new("m").reply_text("ok"))
        .before_agent(|ctx: CallbackContext| async move {
            ctx.save_artifact(
                "user:prefs.json",
                Part::inline_data("application/json", br#"{"lang":"fr"}"#.to_vec()),
            )
            .await?;
            let loaded = ctx.load_artifact("user:prefs.json", None).await?;
            assert!(loaded.is_some());
            assert_eq!(ctx.list_artifacts().await?, ["user:prefs.json"]);
            Ok(None)
        })
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .artifact_service(InMemoryArtifactService::new())
        .build()
        .unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    let s = stored(&runner, "s").await;
    assert_eq!(s.events[1].actions.artifact_delta["user:prefs.json"], 0);

    // User-scoped artifacts are visible from the user's other sessions.
    let found = runner
        .artifact_service()
        .unwrap()
        .load_artifact(
            ArtifactKey::new("app", "u", "another", "user:prefs.json"),
            None,
        )
        .await
        .unwrap();
    assert!(found.is_some());
}

#[tokio::test]
async fn load_artifacts_tool_attaches_requested_contents() {
    let artifacts = Arc::new(InMemoryArtifactService::new());
    let key = |name: &str| ArtifactKey::new("app", "u", "s", name);
    artifacts
        .save_artifact(
            key("notes.txt"),
            Part::inline_data("text/plain", b"meeting at 3pm".to_vec()),
        )
        .await
        .unwrap();
    artifacts
        .save_artifact(
            key("user:photo.png"),
            Part::inline_data("image/png", vec![137, 80]),
        )
        .await
        .unwrap();
    artifacts
        .save_artifact(
            key("data.bin"),
            Part::inline_data("application/octet-stream", vec![0; 4]),
        )
        .await
        .unwrap();

    let model = MockModel::new("m")
        .reply_function_call(
            "load_artifacts",
            obj(json!({"artifact_names": ["notes.txt", "photo.png", "data.bin", "missing.txt"]})),
        )
        .reply_text("The meeting is at 3pm.");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .instruction("Help the user.")
        .tool(LoadArtifactsTool::new())
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .shared_artifact_service(artifacts)
        .build()
        .unwrap();
    assert_eq!(
        runner.ask("u", "s", "When is the meeting?").await.unwrap(),
        "The meeting is at 3pm."
    );

    let first = &model.requests()[0];
    let si = first.system_instruction.as_ref().unwrap().text();
    assert!(
        si.starts_with("Help the user.\n\nYou have a list of artifacts:"),
        "{si}"
    );
    assert!(
        si.contains(r#"["data.bin","notes.txt","user:photo.png"]"#),
        "{si}"
    );
    assert_eq!(first.tools[0].name, "load_artifacts");

    let second = &model.requests()[1];
    let attached: Vec<&Content> = second.contents.iter().skip(3).collect();
    assert_eq!(attached.len(), 3, "missing.txt is skipped");
    assert_eq!(
        attached[0].parts[0].as_text(),
        Some("Artifact notes.txt is:")
    );
    assert_eq!(attached[0].parts[1].as_text(), Some("meeting at 3pm"));
    assert_eq!(
        attached[1].parts[0].as_text(),
        Some("Artifact photo.png is:")
    );
    assert!(
        matches!(attached[1].parts[1].data, PartData::InlineData(_)),
        "image passed inline"
    );
    assert!(
        attached[2].parts[1]
            .as_text()
            .unwrap()
            .contains("cannot be shown to the model")
    );

    // Contents went into the request only, never into the session.
    let s = stored(&runner, "s").await;
    assert!(!format!("{:?}", s.events).contains("meeting at 3pm"));
}

#[tokio::test]
async fn load_memory_tool_searches_past_sessions() {
    let memory = Arc::new(InMemoryMemoryService::new());
    let past_runner = Runner::builder(
        "app",
        LlmAgent::builder("a")
            .model(MockModel::new("m").reply_text("Noted!"))
            .build()
            .unwrap(),
    )
    .build()
    .unwrap();
    past_runner
        .ask("u", "old", "My favorite color is teal")
        .await
        .unwrap();
    memory
        .add_session_to_memory(stored(&past_runner, "old").await)
        .await
        .unwrap();

    let model = MockModel::new("m")
        .reply_function_call("load_memory", obj(json!({"query": "favorite color"})))
        .reply_text("Teal!");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .tool(LoadMemoryTool::new())
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .shared_memory_service(memory)
        .build()
        .unwrap();
    assert_eq!(
        runner
            .ask("u", "new", "What's my favorite color?")
            .await
            .unwrap(),
        "Teal!"
    );

    let si = model.requests()[0]
        .system_instruction
        .as_ref()
        .unwrap()
        .text();
    assert!(si.contains("You have memory."), "{si}");
    let s = stored(&runner, "new").await;
    let response = s.events[2].function_responses().next().unwrap();
    let memories = response.response["memories"].as_array().unwrap();
    assert_eq!(memories.len(), 1);
    assert_eq!(
        memories[0]["content"]["parts"][0]["text"],
        "My favorite color is teal"
    );
    assert_eq!(memories[0]["author"], "user");
}

#[tokio::test]
async fn preload_memory_adds_past_conversations_before_the_user_message() {
    let memory = Arc::new(InMemoryMemoryService::new());
    let past = Runner::builder(
        "app",
        LlmAgent::builder("helper")
            .model(MockModel::new("m").reply_text("Got it, you use Rust."))
            .build()
            .unwrap(),
    )
    .build()
    .unwrap();
    past.ask("u", "old", "I mostly write Rust").await.unwrap();
    memory
        .add_session_to_memory(stored(&past, "old").await)
        .await
        .unwrap();

    let model = MockModel::new("m").reply_text("Try tokio.");
    let agent = LlmAgent::builder("helper")
        .model(model.clone())
        .tool(PreloadMemoryTool::new())
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .shared_memory_service(memory)
        .build()
        .unwrap();
    runner
        .ask("u", "new", "Which Rust async runtime should I use?")
        .await
        .unwrap();

    let req = &model.requests()[0];
    assert!(req.tools.is_empty(), "preload_memory is never declared");
    assert_eq!(req.contents.len(), 2);
    let context = req.contents[0].text();
    assert!(context.contains("<PAST_CONVERSATIONS>"), "{context}");
    assert!(context.contains("user: I mostly write Rust"), "{context}");
    assert!(
        context.contains("helper: Got it, you use Rust."),
        "{context}"
    );
    assert_eq!(
        req.contents[1],
        Content::user("Which Rust async runtime should I use?")
    );
}

#[tokio::test]
async fn memory_tools_without_a_service() {
    // Preloading without a memory service is a no-op.
    let model = MockModel::new("m").reply_text("ok");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .tool(PreloadMemoryTool::new())
        .build()
        .unwrap();
    Runner::builder("app", agent)
        .build()
        .unwrap()
        .ask("u", "s", "hello")
        .await
        .unwrap();
    assert_eq!(model.requests()[0].contents, vec![Content::user("hello")]);

    // Searching from a callback reports the missing service.
    let agent = LlmAgent::builder("a")
        .model(MockModel::new("m"))
        .before_agent(|ctx: CallbackContext| async move {
            ctx.search_memory("x").await?;
            Ok(None)
        })
        .build()
        .unwrap();
    let err = Runner::builder("app", agent)
        .build()
        .unwrap()
        .ask("u", "s", "x")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Configuration(_)), "{err}");
}
