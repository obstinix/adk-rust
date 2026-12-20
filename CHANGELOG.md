# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/) once published.

## [Unreleased]

### Added

- `a2a` (feature `a2a`, through the official `a2a-rs` SDK, A2A protocol
  1.0): `A2aServer` (JSON-RPC and HTTP+JSON bindings and the agent card as an
  `axum` router), `A2aExecutor`, `agent_card`, and `RemoteA2aAgent`. Parts and
  metadata follow ADK's conventions; streaming, input-required tasks and
  failures are mapped both ways. Interop tests against ADK Python 2.17.1 in
  both directions (CI job `a2a-interop`).
- `telemetry::otel` (feature `otel`): `otlp_tracer_provider` (OTLP over
  HTTP) and `layer` for `tracing-subscriber`. `chat` spans now have span kind
  CLIENT.
- `evaluation` (feature `eval`): `EvalSet` and `EvalConfig` in ADK's JSON
  formats, `AgentEvaluator`, the `tool_trajectory_avg_score` (EXACT, IN_ORDER,
  ANY_ORDER) and `response_match_score` metrics, and `rouge1` with a port of
  NLTK's Porter stemmer, checked against values computed by ADK's Python
  dependencies.
- `Runner::app_name` and `Runner::agent`.

- `graph`: ADK 2.0 graph workflows. `Workflow` (an `Agent`) and
  `WorkflowBuilder` with plain, routed (`route`) and default
  (`default_route`) edges, loops, fan-out on separate branches, join nodes,
  per-node `retry` (`RetryPolicy`, ADK's backoff defaults), `timeout`,
  `max_concurrency` and `rerun_on_resume`. The `Node` trait, `NodeContext`,
  `FnNode` with `NodeOutput`, and `AgentNode`. Human input:
  `NodeContext::request_input` (`RequestInput`, an `adk_request_input`
  long-running call) pauses the workflow, which saves its progress in
  session state and resumes from the user's function response or text
  reply.
- `Event::output`, `Event::routes` and `Event::node_info` (`NodeInfo`), with
  ADK's JSON names; `Event::with_output` and `with_route`.
- `Clock::sleep` (default: a parked thread, no runtime needed) and
  `Platform::sleep`.
- `Error::Node`, `Error::Workflow` and `Error::Timeout`.
- Example `graph_approval`.

- `session::SqlSessionService` (features `sqlite` and `postgres`, through
  `sqlx`): sessions, events and scoped state in SQL tables created on
  connect; one row per state key so concurrent writers never lose updates;
  appends are transactional.
- `artifact::FileArtifactService` (feature `file-artifacts`): artifact
  versions as JSON files under a root directory, with names encoded as
  safe path components and versions claimed atomically.
- `compaction`: ADK's sliding-window event compaction:
  `CompactionConfig`, the `EventsSummarizer` trait, `LlmEventSummarizer`
  (ADK's prompt), `RunnerBuilder::compaction`, and
  `EventActions::compaction` with `EventCompaction`. LLM agents read
  summaries in place of the events they cover.
- `Error::Storage` for database and file-system failures.

- `tool::Toolset`: groups of tools resolved before each model call;
  `LlmAgentBuilder::toolset` and `shared_toolset`.
- `mcp::McpToolset` (feature `mcp`, through `rmcp`): the tools of an MCP
  server over stdio (`StdioServer`, environment allowlist) or streamable
  HTTP (`HttpServer`, bearer token), or any `rmcp` transport; tool filter
  and name prefix; reconnects after a failure.
- `model::openai::OpenAi` (feature `openai`): OpenAI-compatible chat
  completions with tools, images, PDFs and audio input, JSON output,
  streaming with usage, and `reasoning_content` as thoughts.
- `model::anthropic::Claude` (feature `anthropic`, through Anthropic's
  official Rust SDK): tools, signed thinking kept across tool use, images
  and PDFs, structured output, streaming, and refusals as error responses.
- Gemini on Vertex AI: `GeminiBuilder::vertex` and `access_token_source`,
  `StaticToken`, the `AccessTokenSource` trait, and
  `Gemini::vertex_from_env` (feature `vertex`, Application Default
  Credentials through `google-cloud-auth`).

### Changed

- Features `mcp`, `vertex` and `anthropic` need Rust 1.88, 1.93 and 1.94.1;
  the core still needs 1.85.

- `artifact`: the `ArtifactService` trait, `ArtifactKey` and
  `InMemoryArtifactService`: versioned artifacts (from 0), session-scoped or
  user-scoped (`user:` names), with path validation.
- `memory`: the `MemoryService` trait, `MemoryEntry` and
  `InMemoryMemoryService` (keyword search, top 10, per user).
- `RunnerBuilder::artifact_service` and `memory_service`;
  `CallbackContext::save_artifact` (recorded in `artifact_delta`),
  `load_artifact`, `list_artifacts` and `search_memory`.
- Tools: `LoadArtifactsTool`, `LoadMemoryTool`, `PreloadMemoryTool`.
- `Tool::process_request` (adjust each model request) and
  `Tool::is_declared` (keep a tool hidden from the model).

- `plugin::Plugin`: runner-wide hooks registered with
  `RunnerBuilder::plugin`: `on_user_message`, `before_run`, `on_event`,
  `after_run`, `before_agent`, `after_agent`, `before_model`,
  `after_model`, `on_model_error`, `before_tool`, `after_tool`,
  `on_tool_error`. Plugins run before agent callbacks; the first plugin to
  answer wins and skips the rest. They also apply inside `AgentTool` runs.
- `telemetry`: `tracing` spans `invocation`, `invoke_agent {agent}`,
  `chat {model}` (with token usage) and `execute_tool {tool}`, following
  the OpenTelemetry GenAI conventions.
- `InvocationContext::done` and `is_done`: a signal that fires when the
  invocation finishes, fails or its stream is dropped.

- `agent::ParallelAgent`: runs sub-agents concurrently on branches
  `parent.child`, isolating their history; a failure or an escalation by a
  direct sub-agent cancels the other branches.
- `agent::LoopAgent`: repeats its sub-agents until a sub-agent escalates,
  `max_iterations` passes, a failure, or the end of the invocation.
- `tool::ExitLoopTool`: lets a model end a loop (sets `escalate` and
  `skip_summarization`).
- LLM-driven transfer: `LlmAgentBuilder::sub_agent`,
  `disallow_transfer_to_parent`, `disallow_transfer_to_peers`. Agents with
  targets get a `transfer_to_agent` tool (agent names as an enum) and ADK's
  transfer instructions; the target takes over the rest of the turn.
  `Agent::transfer_policy` and `TransferPolicy` describe which agents can
  transfer.
- The runner sends each new turn to the agent that last held the
  conversation, if it and its ancestors can transfer upwards; otherwise to
  the root.
- `tool::AgentTool`: calls an agent like a function in a temporary session
  seeded with the caller's state; its state changes are copied back.
- `InvocationContext::root_agent` and `find_agent`.

### Changed

- Several before-agent (or after-agent) callbacks: the first that returns
  content now wins and the rest are skipped, as in ADK; state changes made
  by the callbacks are emitted together in one event.
- `RunConfig::max_llm_calls` now counts model calls across the whole
  invocation (all agents, all loop passes), as ADK does, instead of per
  agent run.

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
