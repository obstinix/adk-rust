pub mod gemini {
    use adkit::prelude::*;

    #[cfg(feature = "gemini")]
    fn gemini() -> adkit::Result<()> {
        // --8<-- [start:gemini]
        // Reads GOOGLE_API_KEY, or GEMINI_API_KEY if that is unset.
        let quick = Gemini::from_env("gemini-2.5-flash")?;

        // Or configure it explicitly.
        let configured = Gemini::builder("gemini-2.5-pro")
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
        let model = Gemini::vertex_from_env("gemini-2.5-flash", "my-project", "us-central1")?;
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
        let gpt = OpenAi::from_env("gpt-4.1-mini")?;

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
