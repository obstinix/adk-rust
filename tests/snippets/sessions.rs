pub mod service {
    use adkit::prelude::*;

    #[tokio::test]
    async fn sessions_and_state() -> adkit::Result<()> {
        // --8<-- [start:session-service]
        let sessions = InMemorySessionService::new();
        let mut session = sessions
            .create_session(
                CreateSessionRequest::new("my_app", "user-1").with_state("user:language", "en"),
            )
            .await?;

        // State changes travel inside events; appending applies them.
        let event = Event::new(&Platform::system(), "inv-1", "user")
            .with_content(Content::user("Hello!"))
            .with_state("app:greetings", 1) // shared by every user of the app
            .with_state("draft", "hello") // this session only
            .with_state("temp:scratch", true); // this turn only; never stored
        sessions.append_event(&mut session, event).await?;

        let stored = sessions
            .get_session(GetSessionRequest::new(session.key()))
            .await?
            .expect("the session exists");
        assert_eq!(stored.state["user:language"], "en");
        assert_eq!(stored.state["app:greetings"], 1);
        assert_eq!(stored.state["draft"], "hello");
        assert!(!stored.state.contains_key("temp:scratch"));
        // --8<-- [end:session-service]
        Ok(())
    }
}

pub mod artifacts {
    use adkit::artifact::InMemoryArtifactService;
    use adkit::prelude::*;
    use adkit::tool::LoadArtifactsTool;
    use serde_json::json;

    // --8<-- [start:artifacts]
    fn report_agent(model: impl Model) -> adkit::Result<LlmAgent> {
        let save = FunctionTool::new(
            "save_report",
            "Saves the report as report.txt.",
            |args: serde_json::Value, ctx: ToolContext| async move {
                let text = args["text"].as_str().unwrap_or_default().to_owned();
                let version = ctx.save_artifact("report.txt", Part::text(text)).await?;
                Ok(json!({ "saved": "report.txt", "version": version }))
            },
        )?;
        LlmAgent::builder("reporter")
            .model(model)
            .tool(save)
            .tool(LoadArtifactsTool::new()) // lets the model open saved artifacts
            .build()
    }

    fn runner(agent: LlmAgent) -> adkit::Result<Runner> {
        Runner::builder("app", agent)
            .artifact_service(InMemoryArtifactService::new())
            .build()
    }
    // --8<-- [end:artifacts]

    #[tokio::test]
    async fn versions_start_at_zero() {
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call(
                "save_report",
                json!({"text": "Q3 is up."}).as_object().unwrap().clone(),
            )
            .reply_text("Saved.");
        let runner = runner(report_agent(model.clone()).unwrap()).unwrap();
        runner.ask("u", "s", "Save it").await.unwrap();
        let result = model.requests()[1]
            .contents
            .last()
            .unwrap()
            .function_responses()
            .next()
            .unwrap()
            .clone();
        assert_eq!(result.response["version"], 0);
    }
}

pub mod memory {
    use adkit::memory::{InMemoryMemoryService, MemoryService};
    use adkit::prelude::*;
    use adkit::tool::LoadMemoryTool;

    // --8<-- [start:memory]
    async fn remember_and_recall(model: impl Model + Clone) -> adkit::Result<()> {
        let agent = LlmAgent::builder("assistant")
            .model(model)
            .tool(LoadMemoryTool::new()) // the model can search past sessions
            .build()?;
        let runner = Runner::builder("app", agent)
            .memory_service(InMemoryMemoryService::new())
            .build()?;

        runner
            .ask("user-1", "monday", "My favourite colour is teal.")
            .await?;

        // Turn a finished session into searchable memory.
        let monday = runner
            .session_service()
            .get_session(GetSessionRequest::new(SessionKey::new(
                "app", "user-1", "monday",
            )))
            .await?
            .expect("the session exists");
        runner
            .memory_service()
            .expect("configured above")
            .add_session_to_memory(monday)
            .await?;

        // In a later session, the model can call load_memory to find it.
        runner
            .ask("user-1", "friday", "What's my favourite colour?")
            .await?;
        Ok(())
    }
    // --8<-- [end:memory]

    #[tokio::test]
    async fn recalls_across_sessions() {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("Noted.")
            .reply_function_call(
                "load_memory",
                serde_json::json!({"query": "favourite colour"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .reply_text("Teal.");
        remember_and_recall(model.clone()).await.unwrap();
        let found = model.requests()[2]
            .contents
            .last()
            .unwrap()
            .function_responses()
            .next()
            .unwrap()
            .clone();
        let text = serde_json::Value::Object(found.response.clone()).to_string();
        assert!(text.contains("teal"), "{text}");
    }
}

pub mod compaction {
    // --8<-- [start:compaction]
    use adkit::compaction::{CompactionConfig, LlmEventSummarizer};
    use adkit::prelude::*;

    fn compacting_runner(agent: LlmAgent, summarizer_model: impl Model) -> adkit::Result<Runner> {
        // Every 3 turns, summarize them (keeping 1 turn of overlap with the
        // previous summary). Stored events are kept; the model sees the summary.
        let compaction = CompactionConfig::new(3, 1, LlmEventSummarizer::new(summarizer_model))?;
        Runner::builder("app", agent).compaction(compaction).build()
    }
    // --8<-- [end:compaction]
}
