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

Each integration uses the official SDK where one exists: `rmcp` for MCP,
`a2a-rs` for A2A, Anthropic's Rust SDK for Claude, `sqlx` for SQL and the
OpenTelemetry crates for export. The Gemini and OpenAI-compatible clients are
written for adkit over their REST APIs.
