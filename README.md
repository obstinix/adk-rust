# adkit

An **unofficial, community-maintained** Rust implementation of the
[Agent Development Kit (ADK)](https://adk.dev) architecture: agents, tools,
sessions, events and multi-agent workflows, designed for Rust rather than
translated from Python.

> Not affiliated with or endorsed by Google. "Gemini" and related names are
> trademarks of Google LLC.
>
> Looking for a broad, batteries-included Rust agent framework? See
> [zavora-ai/adk-rust](https://github.com/zavora-ai/adk-rust). `adkit` takes a
> different approach: a single, small crate that follows ADK's execution model
> closely and grows only when a feature is fully implemented and tested.

## Status

**0.2.0, prepared for release (milestone 12 of 12).** Not on crates.io yet.
The API may still change before 1.0; see [Versioning](#versioning).

| Milestone | Scope | State |
|---|---|---|
| M0 | Research and architecture ([report](https://github.com/obstinix/adk-rust/blob/main/docs/research/m0-research-report.md)) | done |
| M1 | Content types, events, scoped state, session service | done |
| M2 | Model trait and Gemini client | done |
| M3 | LLM agent, function tools, runner | done |
| M4 | Sequential and custom agents → v0.1.0 | done |
| M5 | Parallel and loop agents, delegation between agents | done |
| M6 | Plugins, tracing spans, cancellation signal, streaming parity | done |
| M7 | Memory and artifacts | done |
| M8 | MCP tools and more model providers | done |
| M9 | Persistent sessions, file artifacts, context compaction | done |
| M10 | ADK 2.0 graph workflows | done |
| M11 | A2A, OpenTelemetry export, evaluation | done |
| M12 | Release preparation: API and security review, packaging → 0.2.0 | **done** |

## Install

```toml
[dependencies]
adkit = "0.2"
# Optional integrations, for example:
# adkit = { version = "0.2", features = ["openai", "mcp", "sqlite"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## What works today

- **Agents:** `LlmAgent` with templated instructions (`{key}` from session
  state), tools, `output_key`, and before/after callbacks for the agent, each
  model call and each tool call. `FnAgent` and hand-written `Agent` impls
  add custom steps.
- **Workflows:** `SequentialAgent` (pipeline), `ParallelAgent` (concurrent
  branches with isolated history) and `LoopAgent` (repeat until
  `ExitLoopTool` or a limit).
- **Graph workflows (ADK 2.0):** `graph::Workflow` connects nodes (async
  functions, agents, or your own `Node` impls) with plain, routed and
  default edges, including loops. Fan-out runs nodes concurrently on
  separate branches; join nodes wait for all their inputs. Per-node retry
  with backoff, timeouts and a concurrency limit. A node can ask the user
  for input: the workflow saves its progress in session state, ends the
  turn, and resumes from the user's answer, even after a restart.
- **Multi-agent:** LLM agents with sub-agents get a `transfer_to_agent` tool
  and hand the conversation to the best-suited agent, which keeps later
  turns while it can transfer back. `AgentTool` lets a model call another
  agent like a function, in an isolated session.
- **Tools:** `FunctionTool` from a typed async closure; the argument schema
  is derived with `schemars`. Several calls in one model turn run
  concurrently. Tool errors are reported back to the model. `Toolset`s
  supply tools resolved at each model call.
- **MCP:** `McpToolset` (`mcp` feature) offers the tools of an MCP server,
  started as a child process (stdio, with an environment allowlist) or
  reached over streamable HTTP, with name filtering and prefixes.
- **Artifacts and memory:** versioned session and user artifacts saved from
  tools and callbacks (recorded in events), kept in memory or as files
  (`FileArtifactService`, `file-artifacts` feature), `LoadArtifactsTool` to show them
  to the model, and searchable memory of past sessions through
  `LoadMemoryTool` and `PreloadMemoryTool`. In-memory services included.
- **Plugins:** runner-wide hooks (user message, run, every event, agent,
  model call, tool call, errors) that run before agent callbacks, with
  ADK's first-answer-wins semantics.
- **Observability:** `tracing` spans named after the OpenTelemetry GenAI
  conventions (`invoke_agent`, `chat`, `execute_tool`) with token usage;
  prompts and arguments are never recorded. The `otel` feature exports them
  over OTLP.
- **A2A:** `A2aServer` serves any agent over the Agent2Agent protocol
  (JSON-RPC, HTTP+JSON, agent card) and `RemoteA2aAgent` calls remote agents,
  through the official `a2a-rs` SDK (`a2a` feature). Tool calls, streaming
  and requests for input cross the protocol with ADK's conventions; tested in
  both directions against ADK Python.
- **Evaluation:** `AgentEvaluator` replays ADK eval sets (`*.evalset.json`)
  against an agent and scores tool trajectories and response match (ROUGE-1,
  matching ADK Python's scores), with ADK's `eval_config.json` (`eval`
  feature).
- **Runner:** runs an agent for one user turn, stores every complete event
  before the agent continues, creates sessions on demand, and offers `ask()`
  for the common text-in, text-out case. Dropping the event stream cancels
  the turn, including running tools; `ctx.done()` lets background work
  notice.
- **Models:** the `Model` trait and three clients, all with function calling
  and streaming: Gemini (Developer API key, or Vertex AI with an access token
  source or Application Default Credentials), any OpenAI-compatible chat
  completions API (OpenAI, Ollama, vLLM, OpenRouter, ...), and Claude through
  Anthropic's official Rust SDK.
- **Sessions:** `Event`/`EventActions`, scoped state (`app:`, `user:`,
  session, `temp:`), the `SessionService` trait, an in-memory service, and
  `SqlSessionService` for SQLite and PostgreSQL (`sqlite`/`postgres`
  features). One conformance suite runs against every backend.
- **Compaction:** ADK's sliding-window compaction: after every N
  invocations an LLM summary replaces older turns in the model's history,
  without deleting the stored events.
- **Testing:** `MockModel` (`testing` feature), and an injectable clock and
  id generator for reproducible event logs.

```rust,no_run
use adkit::prelude::*;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, JsonSchema)]
struct WeatherArgs {
    /// City name.
    city: String,
}

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let weather = FunctionTool::new(
        "get_weather",
        "Returns the current weather for a city.",
        |args: WeatherArgs, _ctx: ToolContext| async move {
            Ok(json!({ "city": args.city, "temp_c": 21 }))
        },
    )?;

    let agent = LlmAgent::builder("assistant")
        .model(Gemini::from_env("gemini-2.5-flash")?)
        .instruction("You are a helpful assistant. Use tools when useful.")
        .tool(weather)
        .build()?;

    let runner = Runner::builder("my_app", agent).build()?;
    let reply = runner.ask("user-1", "session-1", "What's the weather in Paris?").await?;
    println!("{reply}");
    Ok(())
}
```

More examples: [`sequential`](https://github.com/obstinix/adk-rust/blob/main/examples/sequential.rs) (a Gemini pipeline),
and two that run offline: [`custom_agent`](https://github.com/obstinix/adk-rust/blob/main/examples/custom_agent.rs) and
[`graph_approval`](https://github.com/obstinix/adk-rust/blob/main/examples/graph_approval.rs), a graph workflow that pauses
for a person's approval:

```sh
cargo run --example graph_approval
```

Not yet: tool confirmation (human approval), MCP resources and prompts,
token-based compaction, persistent memory; in graph workflows, nested
workflows, dynamic nodes and input/output schemas; in evaluation, LLM-judged
metrics and user simulation; A2A push notifications.

## Cargo features

| Feature | Default | What it adds | Rust |
|---|---|---|---|
| `gemini` | yes | `model::Gemini` (pulls in `reqwest` with rustls) | 1.85 |
| `openai` | no | `model::openai::OpenAi`, for OpenAI-compatible APIs | 1.85 |
| `mcp` | no | `mcp::McpToolset`, through the official `rmcp` SDK | 1.88 |
| `vertex` | no | `Gemini::vertex_from_env` (Application Default Credentials) | 1.93 |
| `anthropic` | no | `model::anthropic::Claude`, through the official `anthropic` SDK (beta) | 1.94.1 |
| `sqlite` | no | `session::SqlSessionService` for SQLite, through `sqlx` | 1.94 |
| `postgres` | no | `session::SqlSessionService` for PostgreSQL, through `sqlx` | 1.94 |
| `file-artifacts` | no | `artifact::FileArtifactService` | 1.85 |
| `eval` | no | `evaluation`: eval sets, trajectory and ROUGE-1 metrics | 1.85 |
| `otel` | no | `telemetry::otel`: OTLP export of the spans | 1.85 |
| `a2a` | no | `a2a`: serve and call agents over A2A, through `a2a-rs` | 1.85 |
| `testing` | no | `testing::MockModel` | 1.85 |

The Rust column is the minimum version with that feature enabled; the
newer requirements come from those dependencies. With
`default-features = false` the crate has no HTTP stack.

```rust
use adkit::prelude::*;

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let sessions = InMemorySessionService::new();
    let mut session = sessions
        .create_session(CreateSessionRequest::new("my_app", "user-1"))
        .await?;

    let event = Event::new(&Platform::system(), "inv-1", "user")
        .with_content(Content::user("Hello!"))
        .with_state("user:language", "en");
    sessions.append_event(&mut session, event).await?;

    assert_eq!(session.state["user:language"], "en");
    Ok(())
}
```

## Versioning

`adkit` follows [Semantic Versioning](https://semver.org/). Before 1.0, a
release that breaks the public API bumps the minor version (0.2 → 0.3), and
patch releases (0.2.x) are compatible. CI compares every change with the last
published release using `cargo-semver-checks`.

- **Rust version:** the core and most features need Rust 1.85; some
  features need newer releases (see [Cargo features](#cargo-features)).
  Raising a minimum Rust version is done in a minor release.
- **Other crates' types:** parts of the API expose types of other 0.x
  crates: `a2a` (the `a2a-rs` SDK and `axum`), `otel` (OpenTelemetry) and
  `mcp` (`rmcp`). Updating those crates to an incompatible version is a
  breaking change and is done in a minor release.
- **Wire formats:** events, sessions and eval sets use ADK's JSON field
  names, so data can move between `adkit` and ADK Python.

## Security

See [SECURITY.md](https://github.com/obstinix/adk-rust/blob/main/SECURITY.md)
for how to report a vulnerability and what the crate does and does not
protect against.

## Design

The architecture, comparison with the official SDKs, dependency choices and
roadmap are in [docs/research/m0-research-report.md](https://github.com/obstinix/adk-rust/blob/main/docs/research/m0-research-report.md).

- Edition 2024, minimum Rust version 1.85 (higher for some features, see above).
- One crate; optional integrations are Cargo features.
- Traits that may be used as `dyn` objects return boxed futures and streams.

## License

Apache-2.0. See [LICENSE](https://github.com/obstinix/adk-rust/blob/main/LICENSE) and [NOTICE](https://github.com/obstinix/adk-rust/blob/main/NOTICE).
