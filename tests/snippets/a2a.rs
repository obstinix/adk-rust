pub mod serve {
    // --8<-- [start:serve]
    use adkit::a2a::A2aServer;
    use adkit::prelude::*;

    #[tokio::main]
    async fn main() -> adkit::Result<()> {
        let agent = LlmAgent::builder("support")
            .description("Answers questions about orders.")
            .model(Gemini::from_env("gemini-3.8-flash")?)
            .build()?;
        let runner = Runner::builder("support_app", agent).build()?;

        // JSON-RPC at /jsonrpc, HTTP+JSON at /rest, the agent card at
        // /.well-known/agent-card.json. The URL is the one clients use.
        let app = A2aServer::new(runner, "http://localhost:8080").router();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:8080")
            .await
            .map_err(|e| adkit::Error::Transport(Box::new(e)))?;
        axum::serve(listener, app)
            .await
            .map_err(|e| adkit::Error::Transport(Box::new(e)))?;
        Ok(())
    }
    // --8<-- [end:serve]
}

pub mod consume {
    // --8<-- [start:consume]
    use adkit::a2a::RemoteA2aAgent;
    use adkit::prelude::*;

    fn front_desk(model: impl Model) -> adkit::Result<LlmAgent> {
        // A remote agent behaves like a local one: here, a transfer target.
        let support = RemoteA2aAgent::builder("support")
            .description("Answers questions about orders.")
            .agent_card_url("http://localhost:8080")
            .build()?;
        LlmAgent::builder("front_desk")
            .model(model)
            .instruction("Greet the user; send order questions to support.")
            .sub_agent(support)
            .build()
    }
    // --8<-- [end:consume]
}
