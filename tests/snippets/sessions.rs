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

pub mod state {
    use adkit::prelude::*;
    use serde_json::json;

    // --8<-- [start:state]
    fn shop(model: impl Model) -> adkit::Result<LlmAgent> {
        let add = FunctionTool::new(
            "add_to_cart",
            "Adds a product to the cart.",
            |args: serde_json::Value, ctx: ToolContext| async move {
                // Read, change, record. The change is stored with the tool's result.
                let mut cart = ctx.state("cart").unwrap_or_else(|| json!([]));
                if let Some(items) = cart.as_array_mut() {
                    items.push(args["product"].clone());
                }
                ctx.set_state("cart", cart.clone());
                Ok(json!({ "cart": cart }))
            },
        )?;
        LlmAgent::builder("shop")
            .model(model)
            // The model sees the current cart on every call.
            .instruction("Help the customer. Language: {user:language?}. Cart: {cart?}")
            .tool(add)
            .build()
    }
    // --8<-- [end:state]

    #[tokio::test]
    async fn the_next_call_sees_the_change() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call(
                "add_to_cart",
                json!({"product": "tea"}).as_object().unwrap().clone(),
            )
            .reply_text("Added.");
        let runner = Runner::builder("app", shop(model.clone())?).build()?;
        runner.ask("ada", "s1", "Tea, please").await?;
        let seen = |i: usize| {
            model.requests()[i]
                .system_instruction
                .as_ref()
                .unwrap()
                .text()
        };
        assert_eq!(seen(0), "Help the customer. Language: . Cart: ");
        assert_eq!(seen(1), "Help the customer. Language: . Cart: [\"tea\"]");
        Ok(())
    }
}

pub mod artifact_service {
    #[tokio::test]
    async fn versions() -> adkit::Result<()> {
        // --8<-- [start:artifact-service]
        use adkit::artifact::{ArtifactKey, ArtifactService, InMemoryArtifactService};
        use adkit::types::Part;

        let artifacts = InMemoryArtifactService::new();
        let key = ArtifactKey::new("app", "ada", "s1", "report.txt");
        assert_eq!(
            artifacts
                .save_artifact(key.clone(), Part::text("Draft"))
                .await?,
            0
        );
        assert_eq!(
            artifacts
                .save_artifact(key.clone(), Part::text("Final"))
                .await?,
            1
        );

        let latest = artifacts.load_artifact(key.clone(), None).await?;
        assert_eq!(latest.unwrap().as_text(), Some("Final"));
        let first = artifacts.load_artifact(key.clone(), Some(0)).await?;
        assert_eq!(first.unwrap().as_text(), Some("Draft"));
        assert_eq!(artifacts.list_versions(key).await?, [0, 1]);
        // --8<-- [end:artifact-service]
        Ok(())
    }
}

pub mod own_memory {
    // --8<-- [start:memory-service]
    use adkit::memory::{MemoryEntry, MemoryService};
    use adkit::prelude::*;
    use futures::future::BoxFuture;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// Remembers only what users said, and returns the newest first. A real
    /// one would embed the text and ask a vector store.
    #[derive(Default)]
    struct Notes {
        by_user: Mutex<BTreeMap<(String, String), Vec<MemoryEntry>>>,
    }

    impl MemoryService for Notes {
        fn add_session_to_memory(&self, session: Session) -> BoxFuture<'_, adkit::Result<()>> {
            Box::pin(async move {
                let mut by_user = self.by_user.lock().unwrap();
                let notes = by_user
                    .entry((session.app_name, session.user_id))
                    .or_default();
                for event in session.events.into_iter().filter(|e| e.author == "user") {
                    // The same session may be added again: keep one entry per event.
                    if notes.iter().any(|n| n.id.as_ref() == Some(&event.id)) {
                        continue;
                    }
                    if let Some(content) = event.content {
                        let mut note = MemoryEntry::new(content);
                        note.author = Some(event.author);
                        note.timestamp = Some(event.timestamp);
                        note.id = Some(event.id);
                        notes.push(note);
                    }
                }
                Ok(())
            })
        }

        fn search_memory(
            &self,
            app_name: String,
            user_id: String,
            query: String,
        ) -> BoxFuture<'_, adkit::Result<Vec<MemoryEntry>>> {
            Box::pin(async move {
                let by_user = self.by_user.lock().unwrap();
                let notes = by_user.get(&(app_name, user_id));
                let hits = notes.into_iter().flatten().rev();
                Ok(hits
                    .filter(|n| n.content.text().contains(&query))
                    .take(5)
                    .cloned()
                    .collect())
            })
        }
    }
    // --8<-- [end:memory-service]

    #[tokio::test]
    async fn finds_what_the_user_said() -> adkit::Result<()> {
        let notes = Notes::default();
        let sessions = InMemorySessionService::new();
        let mut session = sessions
            .create_session(CreateSessionRequest::new("app", "ada"))
            .await?;
        for (author, text) in [("user", "I like teal"), ("bot", "teal, noted")] {
            let event =
                Event::new(&Platform::system(), "e-1", author).with_content(Content::user(text));
            sessions.append_event(&mut session, event).await?;
        }
        notes.add_session_to_memory(session.clone()).await?;
        notes.add_session_to_memory(session).await?;
        let found = notes
            .search_memory("app".into(), "ada".into(), "teal".into())
            .await?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].content.text(), "I like teal");
        assert!(
            notes
                .search_memory("app".into(), "bob".into(), "teal".into())
                .await?
                .is_empty()
        );
        Ok(())
    }
}

pub mod own_summarizer {
    // --8<-- [start:summarizer]
    use adkit::compaction::{CompactionConfig, EventsSummarizer, Summary};
    use adkit::prelude::*;
    use futures::future::BoxFuture;

    /// Keeps the user's own words and drops everything else. Needs no model.
    struct UserWords;

    impl EventsSummarizer for UserWords {
        fn summarize<'a>(
            &'a self,
            events: &'a [Event],
        ) -> BoxFuture<'a, adkit::Result<Option<Summary>>> {
            Box::pin(async move {
                let said: Vec<_> = events
                    .iter()
                    .filter(|e| e.author == "user")
                    .map(|e| e.text())
                    .collect();
                let text = format!("Earlier the user said: {}", said.join(" / "));
                Ok(Some(Summary::new(Content::model(text))))
            })
        }
    }

    fn runner(agent: LlmAgent) -> adkit::Result<Runner> {
        Runner::builder("app", agent)
            .compaction(CompactionConfig::new(2, 0, UserWords)?)
            .build()
    }
    // --8<-- [end:summarizer]

    #[tokio::test]
    async fn the_third_turn_sees_the_summary() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("1")
            .reply_text("2")
            .reply_text("3");
        let agent = LlmAgent::builder("a").model(model.clone()).build()?;
        let runner = runner(agent)?;
        for text in ["one", "two", "three"] {
            runner.ask("u", "s", text).await?;
        }
        let sent: Vec<_> = model.requests()[2]
            .contents
            .iter()
            .map(|c| c.text())
            .collect();
        assert_eq!(sent, ["Earlier the user said: one / two", "three"]);
        Ok(())
    }
}
