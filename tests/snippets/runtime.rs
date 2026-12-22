pub mod streaming {
    use adkit::prelude::*;

    // --8<-- [start:streaming]
    use futures::StreamExt;
    use std::io::Write;

    async fn stream_reply(runner: &Runner) -> adkit::Result<()> {
        let config = RunConfig::default().streaming(StreamingMode::Sse);
        let mut events = runner.run_with_config(
            "user-1",
            "session-1",
            Content::user("Tell me a story"),
            config,
        );
        while let Some(event) = events.next().await {
            let event = event?;
            if event.partial {
                // A fragment: shown as it arrives, never stored.
                print!("{}", event.text());
                std::io::stdout().flush().ok();
            } else if event.is_final_response() {
                // The complete response, stored in the session.
                println!();
            }
        }
        Ok(())
    }
    // --8<-- [end:streaming]

    #[tokio::test]
    async fn fragments_then_the_whole() {
        let model =
            adkit::testing::MockModel::new("m").reply_streamed_text(["Once ", "upon ", "a time."]);
        let agent = LlmAgent::builder("teller").model(model).build().unwrap();
        let runner = Runner::builder("app", agent).build().unwrap();
        stream_reply(&runner).await.unwrap();
    }
}

pub mod cancellation {
    use adkit::prelude::*;

    // --8<-- [start:cancel]
    use futures::StreamExt;
    use std::time::Duration;

    /// Gives a turn at most `limit`. Dropping the stream cancels the turn:
    /// running tools, model calls and graph nodes stop with it.
    async fn ask_with_deadline(runner: &Runner, text: &str, limit: Duration) -> Option<String> {
        let mut events = runner.run("user-1", "session-1", Content::user(text));
        let mut reply = None;
        let finished = tokio::time::timeout(limit, async {
            while let Some(Ok(event)) = events.next().await {
                if event.is_final_response() && event.author != "user" {
                    reply = Some(event.text());
                }
            }
        })
        .await;
        drop(events); // on timeout this cancels whatever is still running
        finished.ok().and(reply)
    }
    // --8<-- [end:cancel]

    #[tokio::test]
    async fn returns_the_reply_in_time() {
        let model = adkit::testing::MockModel::new("m").reply_text("Hi.");
        let agent = LlmAgent::builder("a").model(model).build().unwrap();
        let runner = Runner::builder("app", agent).build().unwrap();
        assert_eq!(
            ask_with_deadline(&runner, "hi", Duration::from_secs(5))
                .await
                .as_deref(),
            Some("Hi.")
        );
    }
}

pub mod plugins {
    // --8<-- [start:plugin]
    use adkit::plugin::Plugin;
    use adkit::prelude::*;
    use futures::future::BoxFuture;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Counts tool calls across every agent the runner runs.
    #[derive(Default)]
    struct ToolCounter {
        calls: Arc<AtomicUsize>,
    }

    impl Plugin for ToolCounter {
        fn name(&self) -> &str {
            "tool_counter"
        }

        fn before_tool(
            &self,
            _ctx: ToolContext,
            call: ToolCall,
        ) -> BoxFuture<'_, adkit::Result<BeforeTool>> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Box::pin(async move { Ok(BeforeTool::Continue(call)) })
        }
    }

    fn runner_with_plugin(agent: LlmAgent, counter: ToolCounter) -> adkit::Result<Runner> {
        Runner::builder("app", agent).plugin(counter).build()
    }
    // --8<-- [end:plugin]

    #[tokio::test]
    async fn counts_calls() {
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call("ping", Default::default())
            .reply_text("pong");
        let ping = FunctionTool::new(
            "ping",
            "Ping.",
            |_: serde_json::Value, _ctx: ToolContext| async move { Ok(serde_json::json!("pong")) },
        )
        .unwrap();
        let agent = LlmAgent::builder("a")
            .model(model)
            .tool(ping)
            .build()
            .unwrap();
        let counter = ToolCounter::default();
        let calls = counter.calls.clone();
        let runner = runner_with_plugin(agent, counter).unwrap();
        runner.ask("u", "s", "ping").await.unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

pub mod runner {
    use adkit::prelude::*;

    // --8<-- [start:runner]
    use adkit::artifact::InMemoryArtifactService;
    use adkit::memory::InMemoryMemoryService;
    use adkit::runner::BusySession;

    fn support_runner(agent: LlmAgent) -> adkit::Result<Runner> {
        Runner::builder("support_app", agent)
            .session_service(InMemorySessionService::new()) // the default
            .artifact_service(InMemoryArtifactService::new()) // files agents save
            .memory_service(InMemoryMemoryService::new()) // past sessions
            .busy_session(BusySession::Wait) // queue turns of one session
            .build()
    }
    // --8<-- [end:runner]

    // --8<-- [start:run-config]
    async fn bounded(runner: &Runner, text: &str) -> adkit::Result<Vec<Event>> {
        use futures::TryStreamExt;
        let config = RunConfig::default().max_llm_calls(8);
        let turn = runner.run_with_config("ada", "s1", Content::user(text), config);
        turn.try_collect().await // Err(Error::LimitExceeded) at the ninth call
    }
    // --8<-- [end:run-config]

    #[tokio::test]
    async fn the_ninth_call_fails() -> adkit::Result<()> {
        let mut model = adkit::testing::MockModel::new("m");
        for _ in 0..9 {
            model = model.reply_function_call("again", Default::default());
        }
        let again = FunctionTool::new(
            "again",
            "Again.",
            |_: serde_json::Value, _: ToolContext| async { Ok("more") },
        )?;
        let agent = LlmAgent::builder("a")
            .model(model.clone())
            .tool(again)
            .build()?;
        let runner = support_runner(agent)?;
        let error = bounded(&runner, "go").await.unwrap_err();
        assert!(matches!(error, adkit::Error::LimitExceeded(_)), "{error}");
        assert_eq!(model.requests().len(), 8);
        Ok(())
    }
}

pub mod disconnects {
    use adkit::prelude::*;

    // --8<-- [start:done]
    /// A tool that hands work to a task of its own, which stops with the turn.
    fn indexer() -> adkit::Result<FunctionTool> {
        FunctionTool::new(
            "index_folder",
            "Indexes a folder.",
            |_: serde_json::Value, ctx: ToolContext| async move {
                let stopped = ctx.invocation().done();
                tokio::spawn(async move {
                    tokio::select! {
                        () = stopped => {} // the turn ended or was cancelled
                        () = index_everything() => {}
                    }
                });
                Ok("indexing")
            },
        )
    }
    // --8<-- [end:done]

    async fn index_everything() {
        std::future::pending::<()>().await;
    }

    #[test]
    fn builds() {
        indexer().unwrap();
    }
}
