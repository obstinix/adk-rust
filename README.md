# adkit

[![CI](https://github.com/obstinix/adk-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/obstinix/adk-rust/actions/workflows/ci.yml)
[![Docs](https://img.shields.io/badge/docs-obstinix.github.io%2Fadk--rust-blue)](https://obstinix.github.io/adk-rust/)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](https://github.com/obstinix/adk-rust/blob/main/LICENSE)
[![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange)](#cargo-features)

**Build AI agents in Rust with the architecture of Google's
[Agent Development Kit (ADK)](https://adk.dev).**

`adkit` gives Rust programs the pieces ADK is made of: LLM agents with tools,
multi-agent workflows, graph workflows that can pause for a person, sessions
and state, and the protocols agents use to talk to each other. It follows
ADK's execution model closely enough that ADK's documentation applies, and
its events, sessions and eval sets read and write the same JSON as ADK
Python.

It is one crate. Model providers, MCP, SQL storage, A2A, OpenTelemetry and
evaluation are Cargo features, so you compile only what you use.

> `adkit` is an independent, community project. It is not affiliated with or
> endorsed by Google.

<p align="center">
  <img src="https://raw.githubusercontent.com/obstinix/adk-rust/main/docs/architecture.svg" alt="Your application sends a message to the Runner, which runs the agent. The agent calls models and tools and yields events; the Runner stores each event and its state changes before the agent continues, and streams the events back." width="760">
</p>

## Features

- **LLM agents.** Instructions templated from session state, function tools
  with schemas derived from Rust types, parallel tool calls, callbacks around
  agents, model calls and tools, and structured output.
- **Multi-agent systems.** Sequential, parallel and loop workflows; LLM-driven
  transfer between agents; agents called as tools.
- **Graph workflows (ADK 2.0).** Nodes and routed edges, loops, fan-out and
  joins, retries with backoff, timeouts, and nodes that ask a person for
  input. A paused workflow resumes from the next message, even after a
  restart.
- **Models.** Gemini (API key or Vertex AI), any OpenAI-compatible API
  (OpenAI, Ollama, vLLM, OpenRouter, ...) and Claude, with streaming.
- **Tools from anywhere.** Rust functions, other agents, and MCP servers over
  stdio or HTTP.
- **State that lasts.** Sessions in memory, SQLite or PostgreSQL; versioned
  artifacts in memory or on disk; searchable memory of past sessions;
  compaction of long conversations.
- **Agent-to-agent.** Serve any agent over the A2A protocol and call remote
  agents, interoperable with ADK Python.
- **Observability.** `tracing` spans named after the OpenTelemetry GenAI
  conventions, exportable over OTLP. Prompts and arguments are never
  recorded.
- **Evaluation.** Replay ADK eval sets against an agent and score its tool
  calls and answers, with the same tool-trajectory and response-match scores
  ADK Python computes.
- **Testable.** A scripted mock model and an injectable clock make agent tests
  deterministic and offline.

## Install

```sh
cargo add adkit
cargo add tokio --features macros,rt-multi-thread
```

Optional integrations are features, for example
`cargo add adkit --features openai,mcp,sqlite`. See
[Cargo features](#cargo-features).

## Quick start

An agent with one tool, backed by Gemini. Get an API key from
[Google AI Studio](https://aistudio.google.com/apikey) and set
`GEMINI_API_KEY`.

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

`Runner::ask` returns the final reply as text. `Runner::run` streams every
event instead: model responses, tool calls and results, and, with streaming
on, text as it is generated.

## Usage

### Multi-agent workflows

Agents compose. A `SequentialAgent` runs its sub-agents in order; values
stored with `output_key` reach later agents' instructions.

```rust,no_run
use adkit::prelude::*;

fn pipeline() -> adkit::Result<SequentialAgent> {
    let researcher = LlmAgent::builder("researcher")
        .model(Gemini::from_env("gemini-2.5-flash")?)
        .instruction("Collect three facts about the user's topic.")
        .output_key("facts")
        .build()?;
    let writer = LlmAgent::builder("writer")
        .model(Gemini::from_env("gemini-2.5-flash")?)
        .instruction("Write one paragraph from these facts: {facts}")
        .build()?;
    SequentialAgent::builder("pipeline")
        .sub_agent(researcher)
        .sub_agent(writer)
        .build()
}
```

`ParallelAgent` and `LoopAgent` work the same way. An `LlmAgent` with
`sub_agent`s can also hand the conversation to whichever is best suited.

### Graph workflows with a person in the loop

A graph workflow connects nodes with edges. A node picks routes, and a node
can stop to ask the user something; the user's next message resumes it.

```rust,no_run
use adkit::graph::{FnNode, NodeContext, NodeOutput, RequestInput, START, Workflow};
use serde_json::{Value, json};

fn expenses() -> adkit::Result<Workflow> {
    // Routes on the amount in the user's message.
    let check = FnNode::new("check", |_ctx, input: Value| async move {
        let text = input.as_str().unwrap_or_default().trim_start_matches('$');
        let amount: f64 = text.parse().unwrap_or(0.0);
        Ok(NodeOutput::value(amount).route(if amount > 100.0 { "large" } else { "small" }))
    });
    // Asks a person; runs again with their answer.
    let review = FnNode::new("review", |ctx: NodeContext, amount: Value| async move {
        Ok(match ctx.resumed_input("manager") {
            None => NodeOutput::request_input(RequestInput::new("Approve?").id("manager")),
            Some(answer) if answer == "yes" => NodeOutput::value(amount).route("approved"),
            Some(_) => NodeOutput::value(amount).route("rejected"),
        })
    })
    .rerun_on_resume(true);
    let pay = FnNode::new("pay", |_ctx, amount: Value| async move {
        Ok(NodeOutput::value(json!({ "paid": amount })))
    });
    let refuse = FnNode::new("refuse", |_ctx, _amount: Value| async move {
        Ok(NodeOutput::value("rejected"))
    });

    Workflow::builder("expenses")
        .node(check)
        .node(review)
        .node(pay)
        .node(refuse)
        .edge(START, "check")
        .route("check", "small", "pay")
        .route("check", "large", "review")
        .route("review", "approved", "pay")
        .route("review", "rejected", "refuse")
        .build()
}
```

The complete version is the [`graph_approval`](https://github.com/obstinix/adk-rust/blob/main/examples/graph_approval.rs)
example, which runs without an API key:

```console
$ cargo run --example graph_approval
> $42
  Paid $42.00.
> $250
  [expenses asks] Approve an expense of $250.00? (yes/no)
> yes
  Paid $250.00.
> $900
  [expenses asks] Approve an expense of $900.00? (yes/no)
> no
  The $900.00 expense was rejected.
```

### Serving agents over A2A

With the `a2a` feature, any agent becomes an A2A service, and remote A2A
agents (written with `adkit`, ADK Python or other SDKs) become local agents.

```rust,ignore
use adkit::a2a::{A2aServer, RemoteA2aAgent};

// Serve: JSON-RPC, HTTP+JSON and the agent card, as an axum router.
let app = A2aServer::new(runner, "https://agents.example.com").router();
axum::serve(tokio::net::TcpListener::bind("0.0.0.0:8080").await?, app).await?;

// Call: a remote agent used like any other.
let support = RemoteA2aAgent::builder("support")
    .agent_card_url("https://agents.example.com")
    .build()?;
```

### More

- **Other models:** `model::openai::OpenAi` (feature `openai`) and
  `model::anthropic::Claude` (feature `anthropic`) implement the same `Model`
  trait as `Gemini`.
- **MCP tools:** `mcp::McpToolset` (feature `mcp`) offers an MCP server's
  tools to an agent.
- **Persistence:** `session::SqlSessionService` (features `sqlite`,
  `postgres`) and `artifact::FileArtifactService` (feature `file-artifacts`).
- **Testing:** `testing::MockModel` (feature `testing`) scripts model
  responses, so agent tests run offline.

The [API reference](https://obstinix.github.io/adk-rust/api/adkit/) documents
every type, with examples.

## Examples

| Example | Shows | Needs |
|---|---|---|
| [`custom_agent`](https://github.com/obstinix/adk-rust/blob/main/examples/custom_agent.rs) | Hand-written agents and state between them | nothing |
| [`graph_approval`](https://github.com/obstinix/adk-rust/blob/main/examples/graph_approval.rs) | A graph workflow that pauses for approval | nothing |
| [`weather`](https://github.com/obstinix/adk-rust/blob/main/examples/weather.rs) | An LLM agent with a function tool | `GEMINI_API_KEY` |
| [`sequential`](https://github.com/obstinix/adk-rust/blob/main/examples/sequential.rs) | A two-agent pipeline | `GEMINI_API_KEY` |

```sh
cargo run --example graph_approval
GEMINI_API_KEY=... cargo run --example weather
```

## Cargo features

| Feature | Default | Adds | Rust |
|---|---|---|---|
| `gemini` | yes | `model::Gemini` | 1.85 |
| `vertex` | no | Gemini on Vertex AI with Application Default Credentials | 1.93 |
| `openai` | no | `model::openai::OpenAi` for OpenAI-compatible APIs | 1.85 |
| `anthropic` | no | `model::anthropic::Claude`, through Anthropic's Rust SDK | 1.94.1 |
| `mcp` | no | `mcp::McpToolset`, through the official `rmcp` SDK | 1.88 |
| `sqlite` | no | `session::SqlSessionService` on SQLite | 1.94 |
| `postgres` | no | `session::SqlSessionService` on PostgreSQL | 1.94 |
| `file-artifacts` | no | `artifact::FileArtifactService` | 1.85 |
| `a2a` | no | `a2a`: serve and call agents over A2A, through `a2a-rs` | 1.85 |
| `otel` | no | `telemetry::otel`: OTLP export of the spans | 1.85 |
| `eval` | no | `evaluation`: eval sets and metrics | 1.85 |
| `testing` | no | `testing::MockModel` | 1.85 |

The Rust column is the minimum compiler with that feature; newer
requirements come from the feature's dependencies. With
`default-features = false` the crate has no HTTP stack.

## Architecture

Every change travels as an `Event`. The `Runner` stores each event, and the
state changes it carries, before the agent continues, so every step sees the
state the previous steps left. Agents are streams of events: dropping the
stream cancels the turn, tools and graph nodes included.

State keys are scoped by prefix: `app:` for every user of an application,
`user:` for every session of a user, no prefix for one session, and `temp:`
for one turn.

[docs/design.md](https://github.com/obstinix/adk-rust/blob/main/docs/design.md) describes the design in detail and lists every
place where `adkit` departs from the official ADK SDKs.

| Module | Contents |
|---|---|
| `agent` | `Agent` trait, `LlmAgent`, workflow agents, contexts |
| `graph` | Graph workflows: `Workflow`, nodes, edges, retries, human input |
| `model` | `Model` trait, requests and responses, Gemini/OpenAI/Claude clients |
| `tool` | `Tool` and `Toolset` traits, function, agent and built-in tools |
| `runner` | `Runner`: one turn per message, event storage |
| `session` | `Event`, scoped state, `SessionService` and its backends |
| `artifact`, `memory` | Versioned artifacts, searchable memory |
| `plugin` | Runner-wide hooks |
| `mcp`, `a2a` | MCP tools; serving and calling A2A agents |
| `telemetry`, `evaluation` | Tracing spans and OTLP export; eval sets and metrics |

Built with [tokio](https://tokio.rs), [serde](https://serde.rs),
[reqwest](https://github.com/seanmonstar/reqwest),
[schemars](https://graham.cool/schemars/),
[tracing](https://github.com/tokio-rs/tracing), and the official SDKs for
[MCP](https://github.com/modelcontextprotocol/rust-sdk) and
[A2A](https://github.com/a2aproject/a2a-rs).

## Deployment

An `adkit` agent is part of your Rust binary; deploy it like any other Rust
service, for example as a container.

- **Sessions** default to memory. For several instances or restarts, use
  `SqlSessionService` with PostgreSQL (or SQLite for a single instance).
- **Serving:** `A2aServer` gives you an `axum` router to mount in your own
  server. It has no authentication of its own; put it behind your
  authentication and TLS.
- **Credentials** come from the environment (`GEMINI_API_KEY` or
  `GOOGLE_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`) or are passed to
  the clients' builders. They never appear in logs or `Debug` output.
- **Telemetry:** with `otel`, `telemetry::otel::otlp_tracer_provider` sends
  spans to any OpenTelemetry collector.

The [documentation site](https://obstinix.github.io/adk-rust/) is built from
this repository and deployed to GitHub Pages by
[`.github/workflows/pages.yml`](https://github.com/obstinix/adk-rust/blob/main/.github/workflows/pages.yml).

## Versioning

`adkit` follows [Semantic Versioning](https://semver.org/). Before 1.0, a
release that breaks the public API bumps the minor version (0.2 → 0.3), and
patch releases are compatible. CI compares every change with the last release
using `cargo-semver-checks`.

- **Minimum Rust:** 1.85 for the core; some features need newer compilers
  (see [Cargo features](#cargo-features)). Raising a minimum is done in a
  minor release.
- **Other crates' types:** the `a2a`, `otel` and `mcp` features expose types
  of other 0.x crates. Moving to an incompatible version of those is done in
  a minor release.

Changes are listed in [CHANGELOG.md](https://github.com/obstinix/adk-rust/blob/main/CHANGELOG.md).

## Contributing and security

Contributions are welcome; see [CONTRIBUTING.md](https://github.com/obstinix/adk-rust/blob/main/CONTRIBUTING.md). Report
vulnerabilities privately as described in [SECURITY.md](https://github.com/obstinix/adk-rust/blob/main/SECURITY.md).

## Credits and license

`adkit` implements the architecture of Google's
[Agent Development Kit](https://github.com/google/adk-python), and its
behavior is checked against ADK Python and ADK Go. The Porter stemmer used for
evaluation is adapted from [NLTK](https://www.nltk.org/).

Licensed under the [Apache License, Version 2.0](https://github.com/obstinix/adk-rust/blob/main/LICENSE). See
[NOTICE](https://github.com/obstinix/adk-rust/blob/main/NOTICE) for attributions.
