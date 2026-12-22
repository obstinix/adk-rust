pub mod gemini {
    use adkit::prelude::*;

    #[cfg(feature = "gemini")]
    fn gemini() -> adkit::Result<()> {
        // --8<-- [start:gemini]
        // Reads GOOGLE_API_KEY, or GEMINI_API_KEY if that is unset.
        let quick = Gemini::from_env("gemini-3.8-flash")?;

        // Or configure it explicitly.
        let configured = Gemini::builder("gemini-3.5-flash-lite")
            .api_key(std::env::var("MY_GEMINI_KEY").unwrap_or_default())
            .timeout(std::time::Duration::from_secs(120))
            .build()?;
        // --8<-- [end:gemini]
        let _ = (quick, configured);
        Ok(())
    }

    #[cfg(feature = "vertex")]
    fn vertex() -> adkit::Result<()> {
        // --8<-- [start:vertex]
        // Signs in with Application Default Credentials
        // (gcloud auth application-default login, or a service account).
        let model = Gemini::vertex_from_env("gemini-3.8-flash", "my-project", "global")?;
        // --8<-- [end:vertex]
        let _ = model;
        Ok(())
    }
}

#[cfg(feature = "openai")]
pub mod openai {
    use adkit::model::openai::OpenAi;

    fn openai() -> adkit::Result<()> {
        // --8<-- [start:openai]
        // OpenAI itself: reads OPENAI_API_KEY.
        let gpt = OpenAi::from_env("gpt-6-luna")?;

        // Any OpenAI-compatible server: Ollama, vLLM, OpenRouter, ...
        let local = OpenAi::builder("llama3.2")
            .base_url("http://localhost:11434/v1")
            .build()?;
        let routed = OpenAi::builder("meta-llama/llama-3.3-70b-instruct")
            .base_url("https://openrouter.ai/api/v1")
            .api_key(std::env::var("OPENROUTER_API_KEY").unwrap_or_default())
            .build()?;
        // --8<-- [end:openai]
        let _ = (gpt, local, routed);
        Ok(())
    }
}

#[cfg(all(feature = "openai", feature = "testing"))]
pub mod openai_tools {
    use adkit::prelude::*;
    use serde_json::json;

    // --8<-- [start:openai-tools]
    /// An agent whose tools work on OpenAI's reasoning models.
    fn with_tools(model: impl Model, tool: FunctionTool) -> adkit::Result<LlmAgent> {
        LlmAgent::builder("assistant")
            .model(model)
            .tool(tool)
            .before_model(|_ctx, mut request| async move {
                request
                    .extra_body
                    .insert("reasoning_effort".into(), json!("none"));
                Ok(BeforeModel::Continue(request))
            })
            .build()
    }
    // --8<-- [end:openai-tools]

    #[tokio::test]
    async fn the_field_reaches_the_request() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m").reply_text("ok");
        let tool = FunctionTool::new("t", "A tool.", |_: serde_json::Value, _ctx| async move {
            Ok("done")
        })?;
        let runner = Runner::builder("app", with_tools(model.clone(), tool)?).build()?;
        runner.ask("u", "s", "hi").await?;
        assert_eq!(model.requests()[0].extra_body["reasoning_effort"], "none");
        Ok(())
    }
}

#[cfg(feature = "anthropic")]
pub mod claude {
    use adkit::model::anthropic::Claude;

    fn claude() -> adkit::Result<()> {
        // --8<-- [start:claude]
        // Reads ANTHROPIC_API_KEY (or other credentials Anthropic's SDK supports).
        let model = Claude::from_env("claude-opus-5-5")?;
        // --8<-- [end:claude]
        let _ = model;
        Ok(())
    }
}

pub mod custom {
    // --8<-- [start:custom-model]
    use adkit::model::{LlmRequest, LlmResponse, LlmResponseStream, Model};
    use futures::stream;

    /// A model that answers every request with the last user message,
    /// reversed. A real implementation would call an API here.
    struct Reverser;

    impl Model for Reverser {
        fn name(&self) -> &str {
            "reverser"
        }

        fn generate(&self, request: LlmRequest) -> LlmResponseStream {
            let last = request
                .contents
                .last()
                .map(|c| c.text())
                .unwrap_or_default();
            let reply = LlmResponse::text(last.chars().rev().collect::<String>());
            // Non-streaming: exactly one complete response.
            Box::pin(stream::once(async move { Ok(reply) }))
        }
    }
    // --8<-- [end:custom-model]

    #[tokio::test]
    async fn custom_model_works_in_an_agent() {
        use adkit::prelude::*;
        let agent = LlmAgent::builder("echo").model(Reverser).build().unwrap();
        let runner = Runner::builder("app", agent).build().unwrap();
        assert_eq!(runner.ask("u", "s", "abc").await.unwrap(), "cba");
    }
}

pub mod custom_streaming {
    // --8<-- [start:custom-streaming]
    use adkit::model::{LlmRequest, LlmResponse, LlmResponseStream, Model, StreamAggregator};
    use async_stream::try_stream;

    /// Answers with a fixed text, word by word.
    struct Typist(&'static str);

    impl Model for Typist {
        fn name(&self) -> &str {
            "typist"
        }

        fn generate(&self, request: LlmRequest) -> LlmResponseStream {
            let text = self.0;
            Box::pin(try_stream! {
                if !request.stream {
                    yield LlmResponse::text(text);
                    return;
                }
                let mut whole = StreamAggregator::new();
                for word in text.split_inclusive(' ') {
                    // `process` marks the fragment partial and remembers it.
                    yield whole.process(LlmResponse::text(word));
                }
                if let Some(response) = whole.finish() {
                    yield response; // the complete message
                }
            })
        }
    }
    // --8<-- [end:custom-streaming]

    #[tokio::test]
    async fn fragments_then_the_message() -> adkit::Result<()> {
        use futures::TryStreamExt;
        let mut request = LlmRequest::new([adkit::Content::user("hi")]);
        let one: Vec<_> = Typist("Hello there")
            .generate(request.clone())
            .try_collect()
            .await?;
        assert_eq!(one.len(), 1);
        request.stream = true;
        let all: Vec<_> = Typist("Hello there")
            .generate(request)
            .try_collect()
            .await?;
        let seen: Vec<_> = all.iter().map(|r| (r.partial, r.text_content())).collect();
        assert_eq!(
            seen,
            [
                (true, "Hello ".into()),
                (true, "there".into()),
                (false, "Hello there".to_string())
            ]
        );
        Ok(())
    }
}

pub mod settings {
    use adkit::prelude::*;

    // --8<-- [start:settings]
    fn extractor(model: impl Model) -> adkit::Result<LlmAgent> {
        let mut config = GenerateConfig::default().max_output_tokens(500);
        config.response_mime_type = Some("application/json".into());
        config.response_json_schema = Some(serde_json::json!({
            "type": "object",
            "properties": { "city": { "type": "string" }, "nights": { "type": "integer" } },
            "required": ["city", "nights"],
        }));
        LlmAgent::builder("extractor")
            .model(model)
            .instruction("Extract the trip from the message.")
            .generate_config(config)
            .build()
    }
    // --8<-- [end:settings]

    #[tokio::test]
    async fn settings_reach_the_model() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m").reply_text(r#"{"city":"Oslo","nights":2}"#);
        let runner = Runner::builder("app", extractor(model.clone())?).build()?;
        runner.ask("u", "s", "Two nights in Oslo").await?;
        assert_eq!(model.requests()[0].config.max_output_tokens, Some(500));
        Ok(())
    }

    #[cfg(feature = "openai")]
    #[test]
    fn retries_and_timeouts() -> adkit::Result<()> {
        // --8<-- [start:model-retry]
        use adkit::model::RetryPolicy;
        use adkit::model::openai::OpenAi;
        use std::time::Duration;

        let model = OpenAi::builder("gpt-6-luna")
            .api_key("sk-...")
            .timeout(Duration::from_secs(60)) // for each attempt
            .retry(
                RetryPolicy::new()
                    .max_attempts(4)
                    .max_delay(Duration::from_secs(10)),
            )
            .build()?;
        // --8<-- [end:model-retry]
        let _ = model;
        Ok(())
    }
}
