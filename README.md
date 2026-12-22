# adkit

[![CI](https://github.com/obstinix/adk-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/obstinix/adk-rust/actions/workflows/ci.yml)
[![Docs](https://img.shields.io/badge/docs-obstinix.github.io%2Fadk--rust-blue)](https://obstinix.github.io/adk-rust/)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](https://github.com/obstinix/adk-rust/blob/main/LICENSE)
[![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange)](https://obstinix.github.io/adk-rust/reference/cargo-features/)

**Build AI agents in Rust with the architecture of Google's
[Agent Development Kit (ADK)](https://adk.dev).**

`adkit` gives Rust programs the pieces ADK is made of: LLM agents with tools,
multi-agent workflows, graph workflows that can pause for a person, sessions
and state, and the protocols agents use to talk to each other. It follows
ADK's execution model closely enough that ADK's documentation applies, and
its events, sessions and eval sets read and write the same JSON as ADK
Python.

> `adkit` is independent of Google, which does not maintain or endorse it. It
> is not an official ADK SDK.

**[Run an agent in your browser](https://obstinix.github.io/adk-rust/#console)** ·
[Documentation](https://obstinix.github.io/adk-rust/get-started/) ·
[Quickstart](https://obstinix.github.io/adk-rust/get-started/quickstart/) ·
[API reference](https://obstinix.github.io/adk-rust/reference/api/) ·
[ADK compatibility](https://obstinix.github.io/adk-rust/reference/compatibility/)

<p align="center">
  <img src="https://raw.githubusercontent.com/obstinix/adk-rust/main/docs/assets/architecture.svg" alt="Your application sends a message to the Runner, which runs the agent. The agent calls models and tools and yields events; the Runner stores each event and its state changes before the agent continues, and streams the events back." width="760">
</p>

## Install

adkit 0.2.0 is not on crates.io yet; add it from this repository:

```sh
cargo add adkit --git https://github.com/obstinix/adk-rust
cargo add tokio --features macros,rt-multi-thread
```

Gemini is the default model client. Other integrations are
[Cargo features](https://obstinix.github.io/adk-rust/reference/cargo-features/),
for example `cargo add adkit --git https://github.com/obstinix/adk-rust --features openai,mcp,sqlite`.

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
        .model(Gemini::from_env("gemini-3.8-flash")?)
        .instruction("You are a helpful assistant. Use tools when useful.")
        .tool(weather)
        .build()?;

    let runner = Runner::builder("my_app", agent).build()?;
    let reply = runner.ask("user-1", "session-1", "What's the weather in Paris?").await?;
    println!("{reply}");
    Ok(())
}
```

The [quickstart](https://obstinix.github.io/adk-rust/get-started/quickstart/)
walks through it, shows the events of a turn, and tests the agent with a
scripted model that needs no API key.

## What's included

| | Guide |
|---|---|
| LLM agents: instructions from state, function tools, callbacks, structured output | [LLM agents](https://obstinix.github.io/adk-rust/agents/llm-agents/) |
| Sequential, parallel and loop workflows; transfer; agents as tools | [Multi-agent systems](https://obstinix.github.io/adk-rust/agents/multi-agent/) |
| Graph workflows (ADK 2.0): routes, joins, retries, timeouts, human input | [Graph workflows](https://obstinix.github.io/adk-rust/graphs/) |
| Gemini (API key or Vertex AI), OpenAI (Responses API), chat completions servers, Claude | [Models](https://obstinix.github.io/adk-rust/models/) |
| MCP tools over stdio or HTTP | [MCP tools](https://obstinix.github.io/adk-rust/tools/mcp/) |
| Sessions in memory, SQLite or PostgreSQL; artifacts; memory; compaction | [Sessions and state](https://obstinix.github.io/adk-rust/sessions/) |
| Streaming, cancellation, plugins, tracing and OTLP export | [Runtime](https://obstinix.github.io/adk-rust/runtime/) |
| The A2A protocol, interoperable with ADK Python | [A2A](https://obstinix.github.io/adk-rust/integrations/a2a/) |
| A scripted mock model; ADK eval sets and metrics | [Testing](https://obstinix.github.io/adk-rust/testing/) |

Agents depend only on the `Model` trait, so one system can mix providers, and
a session can move from one to another. The
[provider matrix](https://obstinix.github.io/adk-rust/reference/compatibility/#model-providers)
says what each client supports and what has been checked against the real
services.

What adkit does not have yet, and every place it differs from the official
SDKs, is listed under
[ADK compatibility](https://obstinix.github.io/adk-rust/reference/compatibility/).

## Examples

| Example | Shows | Needs |
|---|---|---|
| [`custom_agent`](https://github.com/obstinix/adk-rust/blob/main/examples/custom_agent.rs) | Hand-written agents and state between them | nothing |
| [`graph_approval`](https://github.com/obstinix/adk-rust/blob/main/examples/graph_approval.rs) | A graph workflow that pauses for approval | nothing |
| [`weather`](https://github.com/obstinix/adk-rust/blob/main/examples/weather.rs) | An LLM agent with a function tool | `GEMINI_API_KEY` |
| [`approve_refund`](https://github.com/obstinix/adk-rust/blob/main/examples/approve_refund.rs) | A tool that asks before it runs | `GEMINI_API_KEY` |
| [`sequential`](https://github.com/obstinix/adk-rust/blob/main/examples/sequential.rs) | A two-agent pipeline | `GEMINI_API_KEY` |

```sh
cargo run --example graph_approval
```

## Versioning

`adkit` follows [Semantic Versioning](https://semver.org/); before 1.0, a
release that breaks the public API bumps the minor version. The core needs
Rust 1.85, and some features need newer compilers. Changes are listed in
[CHANGELOG.md](https://github.com/obstinix/adk-rust/blob/main/CHANGELOG.md).

## Contributing and security

Contributions are welcome; see
[CONTRIBUTING.md](https://github.com/obstinix/adk-rust/blob/main/CONTRIBUTING.md).
Report vulnerabilities privately as described in
[SECURITY.md](https://github.com/obstinix/adk-rust/blob/main/SECURITY.md).

## Credits and license

`adkit` implements the architecture of Google's
[Agent Development Kit](https://github.com/google/adk-python), and its
behavior is checked against ADK Python and ADK Go. The Porter stemmer used
for evaluation is adapted from [NLTK](https://www.nltk.org/).

Licensed under the
[Apache License, Version 2.0](https://github.com/obstinix/adk-rust/blob/main/LICENSE).
See [NOTICE](https://github.com/obstinix/adk-rust/blob/main/NOTICE) for
attributions.
