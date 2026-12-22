# Cargo features

| Feature | Adds | Main dependencies | Minimum Rust |
|---|---|---|---|
| `gemini` (default) | `model::Gemini` | `reqwest` | 1.85 |
| `vertex` | `Gemini::vertex_from_env`, Application Default Credentials | `google-cloud-auth` | 1.93 |
| `openai` | `model::openai::{OpenAiResponses, OpenAi}` | `reqwest` | 1.85 |
| `anthropic` | `model::anthropic::Claude` | Anthropic's `anthropic` SDK | 1.94.1 |
| `mcp` | `mcp::McpToolset` (stdio and streamable HTTP) | `rmcp`, `tokio` | 1.88 |
| `sqlite` | `session::SqlSessionService` for SQLite | `sqlx`, `tokio` | 1.94 |
| `postgres` | `session::SqlSessionService` for PostgreSQL | `sqlx`, `tokio`, `rustls` | 1.94 |
| `file-artifacts` | `artifact::FileArtifactService` | `tokio` (fs) | 1.85 |
| `a2a` | `a2a::{A2aServer, A2aExecutor, RemoteA2aAgent}` | `a2a-rs`, `axum`, `tokio` | 1.85 |
| `otel` | `telemetry::otel` (OTLP/HTTP export) | `opentelemetry`, `tracing-opentelemetry` | 1.85 |
| `eval` | `evaluation` (eval sets, metrics, ROUGE-1) | `unicode-normalization` | 1.85 |
| `testing` | `testing::MockModel` | none | 1.85 |

CI checks each group of features on its minimum Rust version, and builds the
library with no default features and with each feature on its own.

## The core

Without any feature (`default-features = false`) the crate contains agents,
graph workflows, the runner, sessions, artifacts, memory, compaction,
plugins and tracing spans, with no HTTP client, no async runtime and no SQL
driver. It needs Rust 1.85.

## Choosing

- Start with the default, `gemini`, or swap it for `openai` or `anthropic`.
- Add `sqlite` or `postgres` once conversations must survive a restart.
- Add `testing` under `[dev-dependencies]`.
