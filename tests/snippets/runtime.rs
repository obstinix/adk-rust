pub mod streaming {
    use adkit::prelude::*;
    use futures::StreamExt;
    use std::io::Write;

    // --8<-- [start:streaming]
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
    use futures::StreamExt;
    use std::time::Duration;

    // --8<-- [start:cancel]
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
