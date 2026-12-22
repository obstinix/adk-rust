# ADK compatibility

adkit is an independent Rust implementation of the architecture of Google's
Agent Development Kit. It is modeled on ADK Python 2.17 and ADK Go 2.11, and
tested against ADK Python. It is not an official ADK SDK and is not
affiliated with or endorsed by Google.

This page lists how each part of adkit relates to ADK, where behavior
differs, and what is missing.

## Alignment by area

**Same** means ADK's behavior, so ADK's documentation applies. **Adapted**
means the same behavior with a Rust-shaped API. **Partial** means the core
works and named parts are missing. **Extension** means adkit adds something
ADK does not specify.

| Area | Status | Notes |
|---|---|---|
| Event model, runner loop, persist-before-continue | Same | |
| State scopes (`app:`, `user:`, session, `temp:`) | Same | |
| Event and session JSON | Same | ADK Python's camelCase and float timestamps; tested both ways |
| `LlmAgent`: instructions, `{key}` placeholders, `output_key`, structured output | Same | non-string values render as JSON (`true`, not `True`) |
| Callbacks and plugins, first-answer-wins order | Same | |
| `SequentialAgent`, `ParallelAgent`, `LoopAgent` | Same | |
| Transfer rules, `AgentTool` | Same | `AgentTool` forwards memory but not artifacts |
| Tool confirmation, long-running tools | Same | ADK's events and answers; see [differences](#llm-agents-and-tools) |
| Graph workflows: routing, joins, retries, timeouts | Same | routing as in ADK Go; route choices written in both ADK forms |
| Graph agent nodes | Same | single turn on the node's input |
| Graph human input | Partial | see [differences](#graph-workflows) |
| Artifacts, memory | Same | in-memory memory search without mixed-script splitting |
| Compaction | Partial | sliding window only |
| Gemini, Vertex AI | Adapted | REST client written for adkit |
| OpenAI, compatible servers, Claude | Extension | ADK Python reaches these through LiteLLM |
| MCP tools | Partial | tools only |
| A2A | Partial | no push notifications |
| Evaluation | Partial | the two deterministic metrics |
| Tracing | Adapted | `tracing` spans named after the GenAI conventions |
| Builders, streams, `Result`, Cargo features | Adapted | the Rust shape of ADK's API |
| Dropping a stream cancels the turn; no spawned tasks | Extension | |
| One turn per session at a time | Extension | |
| Core in WebAssembly | Extension | `wasm32-unknown-unknown`, without default features |
| Live (bidirectional audio) streaming | Missing | |
| Code executors, Google Search grounding | Missing | |
| Nested workflows as graph nodes, dynamic nodes | Missing | |

## Model providers

**Full** means implemented and covered by unit or mock-server tests that
follow the provider's documentation. **Partial** means it works with the
limit in the notes. **No** means adkit has no support for it.

| Capability | Gemini, Vertex AI | OpenAI Responses | Chat completions | Claude |
|---|---|---|---|---|
| Text and streaming | Full | Full | Full | Full |
| Function tools, parallel calls | Full | Full | Full | Full |
| Forcing or limiting tool choice | Partial [^extra] | Partial [^extra] | Partial [^extra] | Partial [^extra] |
| Structured output | Full | Full | Partial [^schema] | Full |
| Reasoning level | Full | Full | Full | Full |
| Reasoning summaries | Full | Full | Partial [^reasoning] | Full |
| Reasoning kept between tool calls | Full | Full | No | Full |
| Image and PDF input | Full | Full | Full | Full |
| Audio input | Full | No | Full | No [^audio] |
| Images in tool results | No | No | No | No |
| Prompt caching | Partial [^cache] | Full [^auto] | Full [^auto] | Partial [^cache] |
| Token counts, cached and reasoning included | Full | Full | Full | Full |
| Retries, rate limits, typed errors | Full | Full | Full | Full [^sdk] |
| Conversation state on the server | No | No | No | No |
| The provider's built-in tools, citations | No | No | No | No |
| Audio output, live audio, batches | No | No | No | No |

[^extra]: Through the provider's own field in `extra_body`.
[^schema]: The schema is sent, but not as `strict`, so the server may not enforce it.
[^reasoning]: Read from `reasoning_content`, which OpenAI itself does not send.
[^audio]: The Claude API takes no audio.
[^cache]: Turned on through `extra_body`; adkit has no API to create or place caches.
[^auto]: OpenAI caches on its own; adkit keeps the start of a conversation unchanged and reports the cached tokens.
[^sdk]: Retries are those of Anthropic's SDK.

### Tested against the real services

Mock tests show that adkit follows the documentation, not that a service
accepts what it sends. That is checked separately, by
[`tests/live.rs`](https://github.com/obstinix/adk-rust/blob/main/tests/live.rs),
which needs an API key:

| Provider | A bad key is refused, and reported as such | Generation, streaming, tools, multi-turn, structured output |
|---|---|---|
| Gemini | Verified 2026-12-22 | **Not tested against the real service** |
| Vertex AI | Verified 2026-12-22 | **Not tested against the real service** |
| OpenAI, Responses | Verified 2026-12-22 | **Not tested against the real service** |
| OpenAI, chat completions | Verified 2026-12-22 | **Not tested against the real service** |
| Claude | Verified 2026-12-22 | **Not tested against the real service** |

Compatible servers such as Ollama or vLLM have not been tested.
[Testing with real providers](../testing/index.md#testing-with-real-providers)
explains how to run the suite.

## Data formats

- **Events and sessions** use ADK's camelCase JSON. Test fixtures are written
  by ADK Python itself. Timestamps are float seconds, as in ADK Python (ADK
  Go writes RFC 3339 strings, ADK TypeScript milliseconds).
- **Graph route choices** are written in both ADK forms, `routes` (ADK Go)
  and `actions.route` (ADK Python), and either is read.
- **Eval sets and eval configs** use ADK Python's files (`*.evalset.json`,
  `eval_config.json`), in snake_case or camelCase.
- **A2A** messages carry ADK's metadata (`adk_type` on data parts,
  `adk_author`, `adk_invocation_id`, ...).

## Behavior

### LLM agents and tools

- A tool's error is sent to the model as `{"error": ...}` and the run
  continues, as in ADK Go; a callback's error fails the run.
- After-model callbacks see complete responses only, not streaming fragments.
- A before-agent callback that returns content ends the invocation.
- Function declarations go to Gemini as `parametersJsonSchema`, as in ADK Go.
- Tool confirmation uses ADK's `adk_request_confirmation` calls and answers.
  The call that runs is always the stored one. `SequentialAgent`, `LoopAgent`
  and `ParallelAgent` stop for the answer and continue from there; ADK Python
  needs a resumable app for that.
- A function call that was cut short is left out of later requests. A
  long-running call without a result is sent as `{"status": "pending"}`.
- `RunConfig::max_llm_calls` counts model calls across the whole invocation.

### Multi-agent

- `transfer_to_agent` follows ADK Python's target rules: sub-agents always,
  parent and peers only under an LLM parent.
- A `ParallelAgent` stops every branch when a direct sub-agent escalates.
- `AgentTool` gives the nested run the caller's state, `temp:` included, and
  copies its state changes back.

### Sessions and storage

- SQL sessions store state one row per key, so concurrent writers to shared
  `app:` and `user:` state never lose each other's changes.
- Every session backend passes the same conformance suite.

### Compaction

- Ports ADK Python's sliding window, summary-application rules and
  summarizer prompt.
- Leaves out the token-threshold trigger, the "worth compacting" check and
  long-running-call recovery.

### Graph workflows

- Plain edges always fire, routed edges on a matching route value, the
  default edge when no routed edge matched. An unmatched path stops
  silently; more than one terminal output is an error.
- A busy node's next activation waits for the current one.
- Agent nodes run a single turn, as in ADK: the agent sees the node's input
  and its own activation, not the session history, and the input is not
  stored.
- **Differences.** A paused run is saved as JSON in session state, so every
  session backend supports it without changes; ADK Python and ADK Go rebuild
  it from the event history instead, so a run paused by adkit can only be
  resumed by adkit. A node resumes once all of its open requests are
  answered. A lone open request also accepts a plain text reply (an
  extension). An agent node reports its output on a separate event without
  content.

### A2A

- The server keeps one session per A2A context, sends each complete event as
  an artifact and streaming fragments as chunks marked `adk_partial`. A task
  with an open long-running call ends `input-required`.
- `RemoteA2aAgent` sends what happened since its last reply and continues
  `input-required` tasks. It reads responses as ADK Python does: only
  artifacts from a non-streaming task, and the status text of an unfinished
  task as a thought.

### Evaluation

- `tool_trajectory_avg_score` and `response_match_score`, with ADK's
  defaults.
- ROUGE-1 ports ADK's tokenizer and NLTK's Porter stemmer, and matches
  Python's scores on 3,376 stems and 16 sentence pairs, including Chinese,
  Japanese, Thai and Hindi.

## Not supported yet

- **Agents and tools:** streamed function-call arguments; live audio
  streaming; code executors; ADK's Google-service tools.
- **Graph workflows:** nested workflows as nodes, dynamic nodes, node input
  and output schemas.
- **Models:** see [Model providers](#model-providers).
- **MCP:** resources, prompts, sampling, elicitation, OAuth sign-in.
- **Evaluation:** LLM-judged and rubric metrics, user simulation, repeated
  runs.
- **A2A:** push notifications and authentication helpers.

## How compatibility is checked

- Event fixtures are generated by ADK Python and read by adkit's tests.
- Sessions, events and eval sets written by adkit are loaded by ADK Python's
  own `Session` and `EvalSet` models in CI.
- A2A runs against ADK Python in both directions in CI.
- ROUGE scores are compared with Python's `rouge-score` and NLTK.
- Each model client runs the same agent loop against a mock server, with and
  without streaming. The [live suite](#tested-against-the-real-services) runs
  only with API keys.
- The session conformance suite runs against in-memory, SQLite and
  PostgreSQL backends.

## Design

The extension points are object-safe traits whose methods return boxed
futures and streams, so they can be held as `Arc<dyn Trait>`:

| Trait | Implemented by |
|---|---|
| `Agent` | `LlmAgent`, `SequentialAgent`, `ParallelAgent`, `LoopAgent`, `FnAgent`, `graph::Workflow`, `a2a::RemoteA2aAgent` |
| `Model` | `Gemini`, `OpenAiResponses`, `OpenAi`, `Claude`, `MockModel` |
| `Tool`, `Toolset` | `FunctionTool`, `AgentTool`, `ExitLoopTool`, artifact and memory tools, `McpToolset` |
| `SessionService` | `InMemorySessionService`, `SqlSessionService` |
| `ArtifactService`, `MemoryService` | in-memory services, `FileArtifactService` |
| `Plugin` | application plugins |
| `graph::Node` | `FnNode`, `AgentNode`, application nodes |
| `Clock`, `IdGenerator` | system clock and UUIDs; `ManualClock` and `SequentialIds` for tests |

Protocol SDKs and infrastructure are reused: `tokio`, `reqwest`, `serde`,
`schemars`, `tracing`, `rmcp`, `a2a-rs`, `sqlx`, OpenTelemetry. Other agent
frameworks are not: their message and tool types would conflict with ADK's
`Content` and `Event`.
