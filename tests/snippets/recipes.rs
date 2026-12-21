pub mod chat {
    // --8<-- [start:chat]
    use adkit::prelude::*;
    use futures::StreamExt;
    use std::io::{BufRead, Write};

    /// Talks to the agent on the terminal until the input ends.
    async fn chat(runner: &Runner, input: impl BufRead) -> adkit::Result<()> {
        let config = RunConfig::default().streaming(StreamingMode::Sse);
        for line in input.lines() {
            let text = line.map_err(adkit::Error::other)?;
            let mut turn =
                runner.run_with_config("local", "terminal", Content::user(text), config.clone());
            let mut streamed = false;
            while let Some(event) = turn.next().await {
                let event = event?;
                for call in event.function_calls() {
                    println!("[{}]", call.name);
                }
                // Print fragments as they come, and the whole text only when
                // the model did not stream it.
                if event.partial || !streamed {
                    print!("{}", event.text());
                    std::io::stdout().flush().ok();
                }
                streamed = event.partial;
            }
            println!();
        }
        Ok(())
    }
    // --8<-- [end:chat]

    #[tokio::test]
    async fn two_turns() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m")
            .reply_streamed_text(["Hel", "lo."])
            .reply_text("Bye.");
        let agent = LlmAgent::builder("a").model(model.clone()).build()?;
        let runner = Runner::builder("app", agent).build()?;
        chat(&runner, "hi\nbye\n".as_bytes()).await?;
        assert_eq!(model.remaining(), 0);
        Ok(())
    }
}

pub mod http {
    // --8<-- [start:http]
    use adkit::Error;
    use adkit::prelude::*;
    use axum::Router;
    use axum::extract::{Path, State};
    use axum::http::StatusCode;
    use axum::routing::post;

    /// `POST /chat/{user}/{session}` with the message as the body.
    fn app(runner: Runner) -> Router {
        Router::new()
            .route("/chat/{user}/{session}", post(message))
            .with_state(runner) // cheap to clone: clones share everything
    }

    async fn message(
        State(runner): State<Runner>,
        Path((user, session)): Path<(String, String)>,
        body: String,
    ) -> Result<String, (StatusCode, String)> {
        runner.ask(user, session, body).await.map_err(|e| {
            let status = match &e {
                Error::SessionBusy { .. } | Error::InputRequired { .. } => StatusCode::CONFLICT,
                Error::ModelError { .. } => StatusCode::UNPROCESSABLE_ENTITY,
                e if e.is_transient() => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            tracing::warn!(error = %e, %status, "the turn failed");
            (status, "The assistant could not answer.".into())
        })
    }
    // --8<-- [end:http]

    #[tokio::test]
    async fn answers_a_request() -> adkit::Result<()> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let model = adkit::testing::MockModel::new("m")
            .reply_text("Hello!")
            .reply_error(Error::Timeout(std::time::Duration::from_secs(1)));
        let agent = LlmAgent::builder("a").model(model).build()?;
        let runner = Runner::builder("app", agent).build()?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app(runner)).await });
        let mut replies = Vec::new();
        for _ in 0..2 {
            let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
            socket
                .write_all(b"POST /chat/ada/s1 HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nhi")
                .await
                .unwrap();
            let mut reply = String::new();
            socket.read_to_string(&mut reply).await.unwrap();
            replies.push(reply);
        }
        server.abort();
        assert!(replies[0].starts_with("HTTP/1.1 200") && replies[0].ends_with("Hello!"));
        assert!(replies[1].starts_with("HTTP/1.1 503"), "{}", replies[1]);
        Ok(())
    }
}

pub mod usage {
    // --8<-- [start:usage]
    use adkit::plugin::Plugin;
    use adkit::prelude::*;
    use futures::future::BoxFuture;

    /// Adds up each user's tokens in `user:tokens` and stops a user who has
    /// spent the budget.
    struct Budget {
        tokens: u64,
    }

    fn spent(state: Option<serde_json::Value>) -> u64 {
        state.and_then(|v| v.as_u64()).unwrap_or(0)
    }

    impl Plugin for Budget {
        fn name(&self) -> &str {
            "budget"
        }

        fn before_model(
            &self,
            ctx: CallbackContext,
            request: LlmRequest,
        ) -> BoxFuture<'_, adkit::Result<BeforeModel>> {
            Box::pin(async move {
                if spent(ctx.state("user:tokens")) < self.tokens {
                    return Ok(BeforeModel::Continue(request));
                }
                let reply = LlmResponse::text("You have used up this month's budget.");
                Ok(BeforeModel::Respond(reply))
            })
        }

        fn after_model(
            &self,
            ctx: CallbackContext,
            response: LlmResponse,
        ) -> BoxFuture<'_, adkit::Result<Option<LlmResponse>>> {
            Box::pin(async move {
                let used = response
                    .usage_metadata
                    .as_ref()
                    .and_then(|u| u.total_token_count);
                if let Some(used) = used {
                    let total = spent(ctx.state("user:tokens")) + u64::from(used);
                    ctx.set_state("user:tokens", total); // stored with the reply
                }
                Ok(None) // keep the response as it is
            })
        }
    }
    // --8<-- [end:usage]

    #[tokio::test]
    async fn the_budget_spans_sessions() -> adkit::Result<()> {
        let reply = |tokens: u32| {
            let mut response = LlmResponse::text("Sure.");
            let mut usage = adkit::model::UsageMetadata::default();
            usage.total_token_count = Some(tokens);
            response.usage_metadata = Some(usage);
            response
        };
        let model = adkit::testing::MockModel::new("m")
            .reply(reply(60))
            .reply(reply(60));
        let agent = LlmAgent::builder("a").model(model.clone()).build()?;
        let runner = Runner::builder("app", agent)
            .plugin(Budget { tokens: 100 })
            .build()?;
        assert_eq!(runner.ask("ada", "s1", "1").await?, "Sure.");
        assert_eq!(runner.ask("ada", "s2", "2").await?, "Sure.");
        assert_eq!(
            runner.ask("ada", "s3", "3").await?,
            "You have used up this month's budget."
        );
        assert_eq!(model.requests().len(), 2);
        Ok(())
    }
}

pub mod history {
    // --8<-- [start:history]
    use adkit::prelude::*;

    /// The last `n` stored events as (author, text), for a chat window that is
    /// opened again.
    async fn history(
        runner: &Runner,
        key: SessionKey,
        n: usize,
    ) -> adkit::Result<Vec<(String, String)>> {
        let request = GetSessionRequest::new(key).num_recent_events(n);
        let session = runner.session_service().get_session(request).await?;
        Ok(session
            .into_iter()
            .flat_map(|session| session.events)
            .map(|event| (event.author.clone(), event.text()))
            .filter(|(_, text)| !text.is_empty()) // tool calls and results have none
            .collect())
    }
    // --8<-- [end:history]

    #[tokio::test]
    async fn reads_back() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m").reply_text("Hello!");
        let agent = LlmAgent::builder("a").model(model).build()?;
        let runner = Runner::builder("app", agent).build()?;
        runner.ask("ada", "s1", "Hi").await?;
        let lines = history(&runner, SessionKey::new("app", "ada", "s1"), 20).await?;
        assert_eq!(
            lines,
            [("user".into(), "Hi".into()), ("a".into(), "Hello!".into())]
        );
        Ok(())
    }
}
