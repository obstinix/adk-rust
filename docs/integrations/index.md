# Integrations

| Integration | Feature | What it connects | Page |
|---|---|---|---|
| Gemini API, Vertex AI | `gemini`, `vertex` | Google's models | [Gemini](../models/gemini.md) |
| OpenAI-compatible APIs | `openai` | OpenAI, Ollama, vLLM, OpenRouter and others | [OpenAI-compatible](../models/openai.md) |
| Claude API | `anthropic` | Anthropic's models | [Claude](../models/claude.md) |
| Model Context Protocol | `mcp` | tools from MCP servers | [MCP tools](../tools/mcp.md) |
| Agent2Agent (A2A) | `a2a` | agents in other processes and languages | [A2A](a2a.md) |
| SQLite, PostgreSQL | `sqlite`, `postgres` | session storage | [Persistent sessions](../sessions/persistence.md) |
| File system | `file-artifacts` | artifact storage | [Artifacts](../sessions/artifacts.md) |
| OpenTelemetry | `otel` | trace export | [Observability](../runtime/observability.md) |
| ADK eval sets | `eval` | evaluation files from ADK Python | [Evaluation](../testing/evaluation.md) |

## Using several

Integrations are independent features. A service that calls Gemini, uses MCP
tools, keeps sessions in PostgreSQL and exports traces:

```toml
[dependencies]
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["mcp", "postgres", "otel"] }
```

`gemini` is on by default. The highest [minimum Rust
version](../reference/cargo-features.md) among the features applies.

| To connect | Where it goes |
|---|---|
| a model | `LlmAgent::builder(...).model(client)` |
| an MCP server | `LlmAgent::builder(...).toolset(toolset)` |
| a remote agent | anywhere an agent goes: `.sub_agent(remote)`, `Runner::builder(app, remote)` |
| a database | `Runner::builder(...).session_service(service)` |
| artifact files | `Runner::builder(...).artifact_service(service)` |
| OpenTelemetry | a layer of your `tracing` subscriber |

## Underneath

Each integration uses the official SDK where one exists: `rmcp` for MCP,
`a2a-rs` for A2A, Anthropic's Rust SDK for Claude, `sqlx` for SQL and the
OpenTelemetry crates for export. The Gemini and OpenAI-compatible clients are
written for adkit over their REST APIs.

For a system that is not listed, implement the matching trait:
[`Model`](../models/custom.md), [`Tool` or
`Toolset`](../tools/index.md#writing-a-tool-by-hand),
[`MemoryService`](../sessions/memory.md#your-own-service). The
[architecture](../get-started/architecture.md#where-your-code-plugs-in) lists
all of them.
