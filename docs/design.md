# Design

How `adkit` works, and where it follows or departs from Google's Agent
Development Kit (ADK). ADK has official SDKs in Python, Go, Java, Kotlin and
TypeScript; `adkit` is an independent Rust implementation of the same
architecture, modeled on ADK Python 2.17 and ADK Go 2.11 and tested against
ADK Python.

## Goals

- **ADK's execution model, not a new one.** Agents, events, state scopes,
  callbacks, plugins, transfer and graph workflows behave as in ADK, so ADK's
  documentation applies and data moves between runtimes.
- **One small crate.** Integrations (model providers, MCP, SQL, A2A,
  OpenTelemetry, evaluation) are Cargo features; without default features the
  crate has no HTTP stack.
- **Behavior over surface.** A feature exists only once it works end to end
  and is tested; there are no placeholder types.

## The execution model

![Architecture](architecture.svg)

Everything that happens is an [`Event`](https://obstinix.github.io/adk-rust/api/adkit/session/struct.Event.html):
a user message, a model response, a tool result, a control signal.

1. The `Runner` loads the session, appends the user's message as an event, and
   picks the agent to run: the root agent, or the agent that last held the
   conversation if it can still transfer back.
2. The agent's `run` returns a stream of events. Agents never write to the
   session directly; state changes travel inside events as
   `EventActions::state_delta`.
3. The runner stores each complete event (applying its state delta) **before
   it polls the agent again**, so the next step of the agent sees the stored
   state. Streaming fragments (`partial` events) are passed to the caller but
   never stored.
4. Dropping the event stream cancels the turn, including running tools and
   graph nodes. Nothing is spawned on an executor;
   `InvocationContext::done()` lets background work notice the end.

State keys are scoped by prefix: `app:` (every user of the app), `user:`
(every session of a user), none (this session), `temp:` (this invocation,
never stored).

### Extension points

The extension points are object-safe traits whose methods return boxed
futures and streams, so they can be held as `Arc<dyn Trait>`:

| Trait | Implemented by |
|---|---|
| `Agent` | `LlmAgent`, `SequentialAgent`, `ParallelAgent`, `LoopAgent`, `FnAgent`, `graph::Workflow`, `a2a::RemoteA2aAgent` |
| `Model` | `Gemini`, `openai::OpenAi`, `anthropic::Claude`, `testing::MockModel` |
| `Tool`, `Toolset` | `FunctionTool`, `AgentTool`, `ExitLoopTool`, artifact and memory tools, `mcp::McpToolset` |
| `SessionService` | `InMemorySessionService`, `SqlSessionService` |
| `ArtifactService`, `MemoryService` | in-memory services, `FileArtifactService` |
| `Plugin` | application plugins |
| `graph::Node` | `FnNode`, `AgentNode`, application nodes |
| `Clock`, `IdGenerator` | system clock and UUIDs; `ManualClock` and `SequentialIds` for tests |

Everything else (events, contexts, requests, configs) is a concrete type.

## Compatibility with ADK

### Data formats

- **Events and sessions** use ADK's camelCase JSON. Test fixtures are written
  by ADK Python itself. Timestamps are float seconds, as in ADK Python (ADK
  Go writes RFC 3339 strings, ADK TypeScript milliseconds).
- **Graph route choices** are written in both ADK forms: `routes` (ADK Go)
  and `actions.route` (ADK Python), and either is read.
- **Both directions are tested:** fixtures written by ADK Python are read by
  adkit, and sessions, events and eval sets written by adkit are loaded with
  ADK Python's own models in CI.
- **Eval sets and eval configs** use ADK Python's files (`*.evalset.json`,
  `eval_config.json`), in snake_case or camelCase.
- **A2A** messages carry ADK's metadata (`adk_type` on data parts,
  `adk_author`, `adk_invocation_id`, ...). Interoperability with ADK Python is
  tested in both directions in CI.

### Behavior, by area

**LLM agents and tools.**
- A tool's error is sent to the model as `{"error": ...}` and the run
  continues, as in ADK Go; a callback's error fails the run.
- After-model callbacks see complete responses only, not streaming fragments.
- A before-agent callback that returns content ends the invocation. When
  several callbacks are registered, the first that answers wins.
- Instruction placeholders render non-string state values as JSON (`true`,
  not Python's `True`).
- Function declarations go to Gemini as `parametersJsonSchema`, like ADK Go.
- `RunConfig::max_llm_calls` counts model calls across the whole invocation.

**Multi-agent.**
- `transfer_to_agent` follows ADK Python's target rules: sub-agents always,
  parent and peers only under an LLM parent.
- A `ParallelAgent` stops every branch when a direct sub-agent escalates.
- `AgentTool` gives the nested run the caller's state, `temp:` included, and
  copies its state changes back. It forwards memory but not artifacts.

**Plugins and telemetry.**
- Plugins follow ADK's hooks and first-answer-wins order, ahead of agent
  callbacks.
- Spans are `tracing` spans named after the OpenTelemetry GenAI conventions
  (`invoke_agent`, `chat`, `execute_tool`). The core has no OpenTelemetry
  dependency; the `otel` feature adds OTLP export. Prompts and arguments are
  never recorded.

**Models.**
- The Gemini and OpenAI-compatible clients are written for this crate over
  REST and server-sent events.
- The Claude client uses Anthropic's official Rust SDK. Current Claude models
  reject sampling parameters and thinking budgets, so the client refuses them
  instead of dropping them silently.

**Artifacts, memory, sessions.**
- Artifacts and memory follow ADK Python's scoping: `user:` names are shared
  across a user's sessions, and memory is per app and user.
- Memory search matches keywords without ADK Python's mixed-script splitting.
- SQL sessions store state one row per key, so concurrent writers to shared
  `app:` and `user:` state never lose each other's changes. SQLite runs on a
  single connection.
- Every session backend passes the same conformance suite.

**Compaction.**
- Ports ADK Python's sliding window, summary-application rules and
  summarizer prompt.
- Leaves out the token-threshold trigger, the "worth compacting" check and
  long-running-call recovery.

**Graph workflows (ADK 2.0).**
- Routing follows ADK Go: plain edges always fire, routed edges on a matching
  route value, the default edge when no routed edge matched. An unmatched path
  stops silently, and more than one terminal output is an error.
- Nodes run concurrently inside one stream; a busy node's next activation
  waits for the current one.
- Agent nodes run a single turn, as in ADK: the agent sees the node's input
  and its own activation, not the session history, and the input is not
  stored.
- A paused run is saved as JSON in session state, so every session backend
  supports it without changes. ADK Python and ADK Go rebuild it from the
  event history instead, so a run paused by adkit can only be resumed by
  adkit.
- A node resumes once all of its open requests are answered, and a lone open
  request also accepts a plain text reply.

**A2A.**
- The server keeps one session per A2A context. It sends each complete event
  as an artifact, and streaming fragments as chunks also marked
  `adk_partial`. A task with an open long-running call ends `input-required`.
- `RemoteA2aAgent` sends what happened since its last reply and continues
  `input-required` tasks.
- It follows ADK Python's reading of responses: only artifacts from a
  non-streaming task, and status text of an unfinished task as a thought.

**Evaluation.**
- Implements the deterministic metrics, `tool_trajectory_avg_score` and
  `response_match_score`.
- ROUGE-1 ports ADK's tokenizer and NLTK's Porter stemmer. It matches Python's
  scores on 3,376 stems and 16 sentence pairs, including Chinese, Japanese,
  Thai and Hindi.

### Not supported yet

- **Agents and tools:** long-running tools and tool confirmation (human
  approval of a tool call); streamed function-call arguments; live
  (bidirectional audio) streaming; code executors.
- **Graph workflows:** nested workflows as nodes, dynamic nodes, input and
  output schemas.
- **Evaluation:** LLM-judged and rubric metrics, user simulation, repeated
  runs.
- **A2A:** push notifications and authentication helpers.

## Dependencies

Protocol SDKs and infrastructure are reused: `tokio`, `reqwest`, `serde`,
`schemars`, `tracing`, `rmcp` (MCP), `a2a-rs` (A2A), `sqlx`,
OpenTelemetry. Agent frameworks are not: their message and tool types would
conflict with ADK's `Content` and `Event`.

The core needs Rust 1.85. Features whose dependencies need newer compilers say
so: `mcp` 1.88, `vertex` 1.93, `sqlite` and `postgres` 1.94, `anthropic`
1.94.1. CI builds each group on its minimum version.

## Testing

- `testing::MockModel` scripts model responses, and `ManualClock` and
  `SequentialIds` make event logs reproducible, so agent behavior is tested
  without network access.
- Conformance suites run the same checks against every session backend
  (in-memory, SQLite, and PostgreSQL in CI) and every artifact backend.
- Golden data comes from the reference implementations: event fixtures from
  ADK Python, ROUGE scores from `rouge-score` and NLTK.
- A2A interoperability runs against ADK Python in both directions in CI.
- `cargo-semver-checks` compares the public API with the last release.
