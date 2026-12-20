pub mod servers {
    use adkit::mcp::{HttpServer, McpToolset, StdioServer};
    use adkit::prelude::*;

    fn agents(model: impl Model + Clone) -> adkit::Result<(LlmAgent, LlmAgent)> {
        // --8<-- [start:stdio]
        // Starts the server as a child process; it inherits only PATH and a
        // few basic variables, plus those you set.
        let files = McpToolset::stdio(StdioServer::new("npx").args([
            "-y",
            "@modelcontextprotocol/server-filesystem",
            "/srv/reports",
        ]))
        .tool_filter(["read_text_file", "list_directory"]) // offer only these
        .tool_name_prefix("fs_"); // the model sees fs_read_text_file, ...

        let agent = LlmAgent::builder("analyst")
            .model(model.clone())
            .instruction("Answer from the reports in /srv/reports.")
            .toolset(files)
            .build()?;
        // --8<-- [end:stdio]

        // --8<-- [start:http]
        let tickets = McpToolset::http(
            HttpServer::new("https://mcp.example.com/mcp")
                .bearer_token(std::env::var("TICKETS_TOKEN").unwrap_or_default()),
        );
        let triager = LlmAgent::builder("triager")
            .model(model)
            .toolset(tickets)
            .build()?;
        // --8<-- [end:http]
        Ok((agent, triager))
    }
}
