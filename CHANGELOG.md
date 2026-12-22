# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/); see the versioning policy
in the [reference](https://obstinix.github.io/adk-rust/reference/).

## [Unreleased]

### Added

- Tool confirmation, compatible with ADK: `FunctionTool::require_confirmation`
  and `require_confirmation_if`, `LlmAgentBuilder::confirm_tools` for any tool,
  `ToolContext::request_confirmation` and `tool_confirmation`,
  `Event::confirmation_requests`, `Session::confirmation_requests`,
  `ConfirmationRequest::{approve, reject, respond}`.
- Long-running tools: `FunctionTool::long_running`, `Tool::is_long_running`.
- `FunctionTool::timeout`.
- `SequentialAgent`, `LoopAgent` and `ParallelAgent` stop when a sub-agent
  waits for the user and continue from it. Custom agents can do the same with
  `Agent::resumes_sub_agents` and `InvocationContext::resumes`.
- `RunnerBuilder::busy_session`: a second turn in a busy session fails with
  `Error::SessionBusy` or waits, instead of corrupting the history.
- Retries in the Gemini and OpenAI-compatible clients (`.retry(policy)`), which
  honor the provider's `retry-after`; a 10 s connect timeout;
  `Error::is_transient`; `RetryPolicy::none`.
- `model::openai::OpenAiResponses`: OpenAI's Responses API, with tools,
  reasoning that is kept between tool calls and turns, reasoning summaries,
  structured output, streaming, images and files. Build it with
  `OpenAiResponses::from_env` or `OpenAiBuilder::build_responses`.
- `thinking_level` sets the effort of Claude (`output_config.effort`) and of
  chat completions servers (`reasoning_effort`); both used to reject it.
- Claude: images and PDFs by URL, redacted thinking, thinking token counts,
  and the explanation of a refusal.
- `tests/live.rs`: a test suite against the real provider APIs, and a workflow
  that runs it where keys are set.
- `ThinkingConfig::thinking_level`, which Gemini 3 models use instead of a
  budget.
- The core builds for `wasm32-unknown-unknown` and runs in a browser.
- Documentation: an API reference on the site, generated from the source;
  guides to the architecture, events and error handling; examples on 41 items
  of the API.

### Changed

- `Runner::ask` fails with `Error::InputRequired` when an agent waits for the
  user.
- A message that answers an unknown function call fails with
  `Error::InvalidArgument` and is not stored.
- Function call ids made up by adkit are sent to every provider but Gemini.

### Fixed

- Claude refused most response schemas, `output_schema` included: they are now
  rewritten to the subset of JSON Schema its API accepts.
- An OpenAI account that is out of credit or over a spend limit is no longer
  retried, and `Error::is_transient` is false for it.
- An overload or rate limit that Claude reports inside a stream has its real
  HTTP status, so `Error::is_transient` is true for it.
- The OpenAI client sends `max_output_tokens` to OpenAI as
  `max_completion_tokens`; its reasoning models reject `max_tokens`. Other
  servers still get `max_tokens`.
- The examples and guides name models that are available: Google retired
  `gemini-2.5-flash` on 2026-12-01.
- A turn that was dropped while a tool ran left a call without a response in
  the session, and OpenAI, Claude and Gemini rejected every later request. The
  same call blocked compaction for good.
- Two calls to the same function in one response could get the same id with
  OpenAI-compatible servers and Claude.
- The connection to the model stayed open while tools ran.
- Building a request copied every event of the session.

## [0.2.0] - 2026-12-21

The first version intended for crates.io (0.1.0 was never published). Adds
multi-agent workflows, more model providers, persistence, ADK 2.0 graph
workflows, A2A, OpenTelemetry export and evaluation.

### Added

Agents and workflows:

- `agent::ParallelAgent`: runs sub-agents concurrently on branches
  `parent.child`, isolating their history; a failure or an escalation by a
  direct sub-agent cancels the other branches.
- `agent::LoopAgent`: repeats its sub-agents until a sub-agent escalates,
  `max_iterations` passes, a failure, or the end of the invocation.
  `tool::ExitLoopTool` lets a model end a loop.
- LLM-driven transfer: `LlmAgentBuilder::sub_agent`,
  `disallow_transfer_to_parent`, `disallow_transfer_to_peers`; agents with
  targets get a `transfer_to_agent` tool and ADK's transfer instructions.
  `Agent::transfer_policy` and `TransferPolicy`. The runner sends each new
  turn to the agent that last held the conversation when it can transfer
  back, otherwise to the root.
- `tool::AgentTool`: calls an agent like a function in a temporary session
  seeded with the caller's state; its state changes are copied back.
- `InvocationContext::root_agent`, `find_agent`, `done` and `is_done`.
- `graph` (ADK 2.0 graph workflows): `Workflow` (an `Agent`) and
  `WorkflowBuilder` with plain, routed and default edges, loops, fan-out on
  separate branches, joins, per-node `retry` (`RetryPolicy`), `timeout`,
  `max_concurrency` and `rerun_on_resume`; the `Node` trait, `NodeContext`,
  `FnNode`, `NodeOutput` and `AgentNode`. `NodeContext::request_input`
  pauses the workflow, which saves its progress in session state and
  resumes from the user's reply. `Event::output`, `routes` and `node_info`
  (`NodeInfo`) with ADK's JSON names; `EventActions::route` and
  `Event::route_values` read route choices as ADK Python writes them.
  Example `graph_approval`.

Models and tools:

- `model::openai::OpenAi` (feature `openai`): OpenAI-compatible chat
  completions with tools, images, PDFs and audio input, JSON output,
  streaming with usage, and `reasoning_content` as thoughts.
- `model::anthropic::Claude` (feature `anthropic`, through Anthropic's
  official Rust SDK): tools, signed thinking kept across tool use, images and
  PDFs, structured output, streaming, and refusals as error responses.
- Gemini on Vertex AI: `GeminiBuilder::vertex` and `access_token_source`,
  `StaticToken`, the `AccessTokenSource` trait, and `Gemini::vertex_from_env`
  (feature `vertex`, Application Default Credentials).
- `tool::Toolset`: tools resolved before each model call;
  `LlmAgentBuilder::toolset` and `shared_toolset`. `Tool::process_request`
  and `Tool::is_declared`.
- `mcp::McpToolset` (feature `mcp`, through `rmcp`): the tools of an MCP
  server over stdio (`StdioServer`, environment allowlist) or streamable HTTP
  (`HttpServer`, bearer token), with a tool filter and name prefix.

State, artifacts and memory:

- `artifact`: the `ArtifactService` trait, `ArtifactKey`,
  `InMemoryArtifactService`, and `FileArtifactService` (feature
  `file-artifacts`). `CallbackContext::save_artifact`, `load_artifact`,
  `list_artifacts`; `LoadArtifactsTool`.
- `memory`: the `MemoryService` trait, `MemoryEntry`,
  `InMemoryMemoryService`; `CallbackContext::search_memory`,
  `LoadMemoryTool`, `PreloadMemoryTool`.
- `session::SqlSessionService` (features `sqlite` and `postgres`, through
  `sqlx`), checked by the same conformance suite as the in-memory service.
- `compaction`: ADK's sliding-window event compaction (`CompactionConfig`,
  `EventsSummarizer`, `LlmEventSummarizer`, `RunnerBuilder::compaction`,
  `EventActions::compaction`).

Integration and operations:

- `plugin::Plugin`: runner-wide hooks for user messages, runs, events,
  agents, model calls, tool calls and errors, ahead of agent callbacks;
  the first plugin to answer wins.
- `telemetry`: `tracing` spans `invocation`, `invoke_agent {agent}`,
  `chat {model}` (CLIENT, with token usage) and `execute_tool {tool}`, after
  the OpenTelemetry GenAI conventions; `telemetry::otel` (feature `otel`)
  exports them over OTLP.
- `a2a` (feature `a2a`, through the official `a2a-rs` SDK, A2A 1.0):
  `A2aServer`, `A2aExecutor`, `agent_card` and `RemoteA2aAgent`, following
  ADK's conventions; tested against ADK Python in both directions.
- `evaluation` (feature `eval`): ADK's eval set and eval config formats,
  `AgentEvaluator`, the `tool_trajectory_avg_score` and
  `response_match_score` metrics, and `rouge1`, matching ADK Python's scores.
- `Runner::app_name` and `Runner::agent`; `Clock::sleep` and
  `Platform::sleep`.
- `Error::Storage`, `Error::Node`, `Error::Workflow` and `Error::Timeout`.
- Documentation: a guides site at <https://obstinix.github.io/adk-rust/>
  (getting started, agents, graph workflows, tools, models, sessions,
  runtime, integrations, testing, and an ADK compatibility report that lists
  every difference from ADK) with the API reference under `/api/`;
  `SECURITY.md` and `RELEASING.md`; feature badges on docs.rs. The guides'
  Rust examples are compiled and run as tests (`tests/doc_snippets.rs`), and
  the README's as doctests.

### Changed

- Graph workflow agent nodes run a single turn, as in ADK: the agent sees
  the node's input and its own activation, and the input is no longer stored
  in the session as a user message.
- Graph workflows write route choices in both ADK forms (`routes` for ADK
  Go, `actions.route` for ADK Python).
- `Clock::sleep`'s default waits on one shared timer thread
  (`futures-timer`) instead of starting a thread per wait.
- Several before-agent (or after-agent) callbacks: the first that returns
  content now wins and the rest are skipped, as in ADK.
- `RunConfig::max_llm_calls` counts model calls across the whole
  invocation, as ADK does, instead of per agent run.
- `mcp::StdioServer`'s `Debug` output no longer shows environment variable
  values.
- Features `mcp`, `vertex` and `anthropic` need Rust 1.88, 1.93 and 1.94.1,
  and `sqlite` and `postgres` need 1.94; the core and the other features need
  1.85.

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
