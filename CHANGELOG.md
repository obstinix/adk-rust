# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/) once published.

## [Unreleased]

## [0.1.0] - 2026-12-20

First usable version: the ADK core (Tier 1). Not yet published to crates.io.

### Added

- `agent::SequentialAgent`: runs sub-agents in order within one invocation,
  with before/after-agent callbacks; stops when a sub-agent fails or ends
  the invocation.
- `agent::FnAgent`: a custom agent from a closure that returns an event
  stream.
- The runner and `SequentialAgent` attribute events without an author to
  the agent that produced them.
- Examples: `weather` (Gemini + a function tool), `sequential` (Gemini
  pipeline with `output_key`), `custom_agent` (offline; CI runs it).

- `agent`: the `Agent` trait (`run` returns an event stream), `LlmAgent` and
  its builder: templated or computed instructions, tools, generation
  settings, `include_contents`, `output_key`, and before/after callbacks for
  the agent, model calls and tool calls (`BeforeModel`, `BeforeTool`,
  `ToolCall`). Contexts: `InvocationContext`, `CallbackContext` (alias
  `ToolContext`), `RunConfig`, `StreamingMode`.
- LLM step loop: history built from session events (branch filtering,
  other agents' messages quoted as data, framework call ids stripped);
  concurrent tool execution merged into one event; tool errors, invalid
  arguments and unknown tools reported to the model as `{"error": ...}`;
  model-call limit per invocation.
- `tool`: the `Tool` trait and `FunctionTool` with `schemars`-derived
  argument schemas.
- `runner`: `Runner` and its builder: stores each complete event before the
  agent continues, auto-creates sessions, `ask()`.
- `Error`: `ModelError`, `LimitExceeded`, `Other` and `Error::other`.

- `model`: the `Model` trait (`generate` returns a stream; non-streaming
  yields one response, streaming yields partial fragments then one
  aggregated final response), `LlmRequest`, `LlmResponse`,
  `FunctionDeclaration` (JSON Schema parameters), `GenerateConfig`,
  `ThinkingConfig`, `FinishReason`, `UsageMetadata` and `StreamAggregator`.
- `model::Gemini` (feature `gemini`, default): Gemini Developer API client
  over REST with SSE streaming, API key in the `x-goog-api-key` header,
  model-name validation, request timeout and size limits.
- `testing::MockModel` (feature `testing`): scripted responses and request
  recording.
- `Event`: `finish_reason`, `usage_metadata`, `model_version` and
  `Event::with_llm_response`.
- `Error`: `Configuration`, `Api`, `Transport` and `InvalidResponse`.

- `types`: `Content`, `Part`, `PartData`, `Role`, `FunctionCall`,
  `FunctionResponse`, `Blob`, `FileData`, `ExecutableCode`,
  `CodeExecutionResult`, with Gemini/ADK camelCase JSON and base64 binary data.
- `session`: `Event`, `EventActions`, `Event::is_final_response`, state scopes
  (`app:`, `user:`, `temp:`), `apply_event`, the `SessionService` trait and
  `InMemorySessionService`.
- `platform`: `Timestamp`, `Clock`, `IdGenerator`, `Platform`, and the test
  helpers `ManualClock` and `SequentialIds`.
- `Error` and `Result`.
- CI: fmt, clippy, tests on Linux/Windows/macOS, MSRV 1.85, docs, cargo-deny.
