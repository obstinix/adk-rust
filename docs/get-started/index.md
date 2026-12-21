# Introduction

adkit is a Rust library for building AI agents with the architecture of
Google's [Agent Development Kit](https://adk.dev) (ADK).

## What it is

ADK is a code-first framework for agents: an agent receives a message, may
call a model and tools, and produces events; a runner stores those events in
a session; multi-agent systems are agents made of other agents. Google
maintains ADK SDKs for Python, Go, Java, Kotlin and TypeScript, but not for
Rust.

adkit implements that architecture in Rust:

- **Agents:** LLM agents with instructions, tools, callbacks and structured
  output; sequential, parallel and loop workflows; transfer between agents;
  agents used as tools; your own agents.
- **Graph workflows** from ADK 2.0: nodes, routed edges, joins, retries,
  timeouts and nodes that wait for a person.
- **Runtime:** the runner, sessions with scoped state, streaming,
  cancellation, plugins and tracing.
- **Storage:** sessions in memory, SQLite or PostgreSQL; versioned artifacts;
  searchable memory; compaction of long conversations.
- **Integrations:** Gemini (API key or Vertex AI), OpenAI-compatible APIs,
  Claude, MCP tools, the A2A protocol, OpenTelemetry export, and ADK's
  evaluation format.

## Why it exists

Rust programs that want agents had to embed another runtime or adopt a
framework with its own concepts. adkit gives them ADK's concepts directly,
so the same design, documentation and data carry over between a Rust service
and ADK in other languages.

It is deliberately small: one crate, with each integration behind a Cargo
feature, and no feature added before it works end to end and is tested.

## How it relates to ADK

adkit follows ADK's behavior closely enough that ADK's documentation on
agents, sessions, state, callbacks, plugins and graph workflows applies.
Its API is shaped for Rust: builders, async streams and `Result`s. Where
behavior differs, the difference is documented in
[ADK compatibility](../reference/compatibility.md).

adkit is independent of Google, which does not develop, maintain or endorse
it. It is not one of the official ADK SDKs.

## Where to go next

- [Install](installation.md) the crate and choose its features.
- Build and run [a first agent](quickstart.md).
- Learn the [key concepts](concepts.md): agents, the runner, events, state.
- See how the modules fit together in the [architecture](architecture.md).
- Look something up in the [API reference](../reference/api/index.md).
