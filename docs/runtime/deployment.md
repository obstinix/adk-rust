# Deployment

An adkit agent is part of your Rust binary: deploy it like any other Rust
service, for example as a container.

## Behind an HTTP server

A runner is cheap to clone and can be the shared state of a web server. With
`axum`:

```rust
--8<-- "tests/snippets/recipes.rs:http"
```

The session id names the conversation. Take the user id from your
authentication, not from the URL as this short example does: whoever chooses it
can read that user's sessions.

## Checklist

- **Sessions.** The default session service keeps everything in memory and
  loses it on restart. For several instances or restarts, use
  [`SqlSessionService`](../sessions/persistence.md) with PostgreSQL (or
  SQLite for a single instance).
- **Credentials.** Model clients read keys from the environment
  (`GEMINI_API_KEY` or `GOOGLE_API_KEY`, `OPENAI_API_KEY`,
  `ANTHROPIC_API_KEY`) or take them in their builders. Keys never appear in
  logs or `Debug` output. On Google Cloud, prefer Vertex AI with the
  service's own identity.
- **Serving.** `A2aServer` returns an `axum` router to mount in your own
  server. It has no authentication of its own: put it behind your
  authentication and TLS.
- **Limits.** Set `RunConfig::max_llm_calls` to bound the cost of one turn,
  and give graph nodes that call external services a `timeout`.
- **Cancellation.** Dropping a turn's stream stops its work, so an HTTP
  handler that is cancelled when the client disconnects stops the agent too.
- **Telemetry.** With the `otel` feature,
  [`otlp_tracer_provider`](observability.md#opentelemetry-export) sends spans
  to any OpenTelemetry collector. Prompts and arguments are never recorded.
- **MCP servers.** Stdio servers run as child processes with your
  privileges; run only servers you trust.

## Several processes

A runner lets a session have [one turn at a
time](index.md#one-turn-per-session-at-a-time), but it knows only its own
turns. If several processes share a database, send each session's messages to
the same process, or lock the session yourself.
