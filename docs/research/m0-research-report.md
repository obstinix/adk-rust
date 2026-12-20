# ADK-Rust: Research Report and Architecture Proposal (M0)

*Prepared 2026-12-20.*

> **Decisions (approved 2026-12-20):** Q1: build an independent, minimal alternative; crate name **`adkit`**. Q2: core execution model first, ADK 2.0 graph workflows later (M10). Q3: shared session lock, never held across `.await`. Q4: commits use the GitHub noreply address. Q5: edition 2024, MSRV 1.85.
>
> **Deviation found during M1:** event timestamps differ across the official SDKs (Python: float seconds; TypeScript: milliseconds; Go: RFC 3339 string). adkit follows ADK Python (float seconds).
>
> **Finding during M2:** ADK Go sends function parameters to Gemini as `parametersJsonSchema` (standard JSON Schema), not the OpenAPI-subset `parameters` field. adkit does the same, so the schemars-to-Gemini schema adapter planned in sections 6.1 and 11 is not needed; `schemars` moves to M3 with function tools. Streamed function-call arguments (`partialArgs`) are not yet handled.
>
> **Decisions made during M3:** (1) a tool's `Err` is sent to the model as `{"error": ...}` and the run continues (ADK Go behavior), while a callback's `Err` fails the run; (2) after-model callbacks run on complete responses only, not on streaming fragments; (3) a before-agent callback that returns content ends the whole invocation, as in ADK Go and Python; (4) instruction placeholders render non-string state values as JSON (`true`, not Python's `True`); (5) long-running tools and `transfer_to_agent` handling are deferred to M5.
>
> **Decisions made during M5:** (1) `transfer_to_agent` follows ADK Python's target rules (sub-agents always; parent and peers only when the parent is an LLM agent) and its turn-routing rules, minus resuming long-running function calls, which waits for long-running tool support; (2) the "transfer to your parent" sentence is added only when the parent is actually a target; (3) a `ParallelAgent` stops all branches when a direct sub-agent escalates, as in ADK Python 2.17; (4) `AgentTool` passes the caller's `temp:` state to the nested run and copies the nested run's state changes back; (5) the model-call limit now counts per invocation.
>
> **Decisions made during M6:** (1) plugins follow ADK's hook set and first-answer-wins order, ahead of agent callbacks; `on_model_error` receives the error but not the request; (2) agent before/after callbacks now also stop at the first answer, as in ADK; (3) spans use OpenTelemetry GenAI names via `tracing`, with no OpenTelemetry dependency in the core (export is the application's choice, e.g. `tracing-opentelemetry`); (4) cooperative cancellation is `InvocationContext::done()`, which fires on completion, failure or drop; dropping the stream remains the primary cancellation; (5) tool confirmation (human-in-the-loop approval) is **deferred**: it needs pausing an invocation and resuming it from a later user message, which belongs with long-running tools in a dedicated milestone.
>
> **Decisions made during M7:** (1) artifacts and memory follow ADK Python's scoping (`user:` names shared across a user's sessions; memory per app and user); (2) `Tool` gains ADK's request-processing hook (`process_request`) and a way to stay undeclared, which `LoadArtifactsTool` and `PreloadMemoryTool` need; (3) the in-memory memory search uses keyword overlap without ADK Python's mixed-script splitting and NFC normalization; (4) `LoadArtifactsTool` makes artifacts safe for the model with a small built-in conversion (text-like data to text, unsupported binaries to a description) and does not parse DOCX or spreadsheets; (5) `AgentTool` forwards memory but not yet artifacts to its nested run.
>
> **Decisions made during M8:** (1) a `Toolset` trait, resolved before each model call as in ADK, carries dynamic tools; `McpToolset` lists the server's tools at every call and reconnects after a failure; (2) stdio MCP servers get only an environment allowlist (the official MCP SDKs' list) plus explicit variables; an MCP `isError` result reaches the model as a tool error; (3) the OpenAI-compatible client is hand-written over `/chat/completions` like the Gemini client, sharing an HTTP/SSE module with it; (4) the Claude client uses Anthropic's official Rust SDK (`anthropic` 0.3, beta) instead of raw HTTP, at the user's choice, so it raises that feature's minimum Rust to 1.94.1; current Claude models reject sampling parameters and thinking budgets, so the client refuses them rather than dropping them silently; (5) Vertex AI auth uses an `AccessTokenSource` trait, with Application Default Credentials from Google's official `google-cloud-auth` behind the `vertex` feature (Rust 1.93); (6) the minimum Rust version is now per feature (core 1.85, `mcp` 1.88, `vertex` 1.93, `anthropic` 1.94.1), checked by a CI matrix.
>
> **Decisions made during M9:** (1) one `SqlSessionService` serves SQLite and PostgreSQL through sqlx's `Any` driver, with the same SQL for both (`$n` parameters, `ON CONFLICT` upserts); sqlx 0.9 is used, so these features need Rust 1.94; (2) state is stored one row per key and scope rather than as a JSON blob, so concurrent writers to shared `app:`/`user:` state cannot lose each other's keys, and events are stored as their JSON; (3) SQLite is used through one connection because it allows a single writer; PostgreSQL table creation is serialized with an advisory lock; (4) the session tests became a conformance suite run against every backend (PostgreSQL in CI through a service container); (5) `FileArtifactService` stores each version as the part's JSON, encodes every name as a safe path component, and claims version numbers with an exclusive hard link; (6) compaction ports ADK Python's sliding window and summary-application rules and its summarizer prompt, runs after each invocation as best effort, and leaves out ADK's token-threshold trigger, the 'worth compacting' check and long-running-call recovery.
>
> **Decisions made during M10:** (1) graphs live in one `graph` module; a `Workflow` is an ordinary `Agent`, so it runs under the existing `Runner`, persistence and plugins; (2) the routing rules follow Go's `findSuccessors`: plain edges always fire, routed edges fire on a matching route value, the default edge fires when no routed edge matched, an unmatched path stops silently, and a run with more than one terminal output fails; (3) nodes are not spawned: all running activations are streams in one `SelectAll`, so dropping the turn cancels them and each event is persisted before the scheduler continues; a busy node's next activation waits for the current one; (4) a paused run is saved as a JSON `RunState` in a session-scoped state key, instead of Go's reconstruction from event history, which reuses every session backend unchanged; (5) resume follows Go's two modes, hand-off (default) and rerun (`rerun_on_resume`, always on for `AgentNode`), but a node resumes only when all of its open requests are answered, and a lone open request also accepts a plain text reply; (6) retry delays and node timeouts use a new `Clock::sleep` hook whose default needs no async runtime; (7) left out for now: nested workflows as nodes, dynamic nodes, input/output schemas and validation, and `WaitForOutput`.
>
> **Decisions made during M11:** (1) A2A uses the official `a2a-rs` SDK (protocol 1.0) behind feature `a2a`; the server runs one session per A2A context, sends each complete event as an artifact (fragments as chunks, also marked `adk_partial` because `lastChunk: false` is dropped on the wire), and ends the task input-required on long-running calls; (2) `RemoteA2aAgent` follows ADK: it sends what happened since its last reply, keeps the context id in `a2a:` event metadata, continues an input-required task, reads only artifacts from a non-streaming task, and marks working-status text as thought; (3) interop was verified against ADK Python 2.17.1 in both directions and runs in CI; Go was not tested; (4) the `chrono` unmaintained advisory is ignored because the A2A SDK requires it; (5) OTel export is a thin helper (`otlp_tracer_provider`, `layer`) over `tracing-opentelemetry`, since the spans already follow the GenAI conventions; `chat` spans are CLIENT; (6) evaluation reads ADK's eval set and config formats and implements only the deterministic metrics, `tool_trajectory_avg_score` and `response_match_score`; ROUGE-1 ports ADK's tokenizer and NLTK's Porter stemmer and matches Python on 3,376 stems and 16 sentence pairs; (7) left out: LLM-judged and rubric metrics, user simulation, repeated runs, A2A push notifications and authentication helpers, and a docs site.
>
> **Decisions made during M12:** (1) the first crates.io release is 0.2.0, not 1.0, because the API exposes types of 0.x crates (`a2a-rs`, `axum`, OpenTelemetry, `rmcp`); the README states the semver and MSRV policy; (2) `cargo-semver-checks` runs in CI against the latest crates.io release and is skipped until one exists; a docs.rs-style nightly build checks the feature badges; (3) a security review found one leak, `mcp::StdioServer`'s `Debug` printing environment values (fixed); `SECURITY.md` lists what the crate guarantees and what is left to applications (no authentication on `A2aServer`, agent cards are trusted); (4) the package ships only sources, examples, tests and top-level docs; publishing stays a manual, owner-approved step (`RELEASING.md`); (5) tests guard the thread safety and object safety of the public types and traits.

**Labels used throughout**

- **[V] Verified**: checked in source code, crates.io metadata, or official docs on 2026-12-20. A file path or link is given.
- **[R] Recommendation**: my architectural proposal.
- **[A] Assumption**: believed but not verified.
- **[Q] Open question**: needs your decision.

---

## 0. Executive summary (read this first)

1. **[V] A community "ADK-Rust" already exists and already owns the name.** [`zavora-ai/adk-rust`](https://github.com/zavora-ai/adk-rust) is at **v3.0.0** (released 2026-11-30, last commit 2026-12-20). It has **51 workspace crates**, about **1.68M lines of Rust**, Apache-2.0, and over 1M total crates.io downloads across its crates. It holds the crates.io names **`adk-rust`, `adk-core`, `adk-agent`** and others. `adk` is held by an unrelated, stale MIT crate. `adk-rs` is also taken. **You cannot publish under `adk-rust`.** This changes the project's position: it is not filling an empty gap. It would be a second, deliberately smaller alternative. Section 7 covers it, and **[Q1]** asks you to choose a direction.
2. **[V] Google's ADK is now at 2.x in all five official SDKs:** Python 2.17.1, Go 2.11.0, Java 2.0.1, Kotlin 2.2.0, TypeScript 2.7.0 (all as of 2026-12-18/19). ADK 2.0 adds **graph-based workflows** (nodes, edges, routes, joins, human-in-the-loop interrupts, resume). The 1.x model is still the kernel: an agent tree, an LLM agent loop, the runner, and an event log with state deltas. The 2.0 graph engine is built on top of it. Go's `workflow.Node.Run` returns the same event stream as `Agent.Run`.
3. **[V] The real architectural core is small, and it is the same in every SDK.** Agents yield a **stream of `Event`s**. The **Runner** persists each non-partial event to a **SessionService** before passing it on. State changes travel *inside* events as `state_delta`, and the session service applies them. Everything else (tools, callbacks, transfer, workflow agents, memory, artifacts, plugins) is a producer or consumer of that event stream.
4. **[R] Proposed shape:** **one crate**, Cargo features for optional integrations, and about 8 top-level modules. Use **dyn-compatible traits whose methods return `BoxStream`/`BoxFuture`**, with no `async-trait` in the public API. Run on **tokio** without making the core depend on spawning. Write **our own Gemini REST client** and **our own serde `Content`/`Part` types**, wire-compatible with Gemini JSON. **Tier 1 targets the ADK 1.x kernel** and keeps the event schema forward-compatible with 2.0 graph workflows.
5. **[R] Do not start M1 until Q1 (positioning and name) and Q2 (1.x kernel first vs 2.0 graph first) are answered.**

---

## 1. ADK overview

ADK is a code-first framework for building LLM agents and multi-agent systems. Google maintains SDKs in Python, Go, Java, Kotlin and TypeScript, plus docs at [adk.dev](https://adk.dev) ([source](https://github.com/google/adk-docs)). [V] All repos are Apache-2.0. The ADK 2.0 landing page ([`docs/2.0/index.md`](https://github.com/google/adk-docs/blob/main/docs/2.0/index.md)) lists three headline 2.0 features: graph-based workflows, dynamic workflows and collaborative workflows. Each language has a breaking-change migration guide.

ADK is model-agnostic in principle but Gemini-first in practice. Every SDK's request and response types are Google GenAI `Content`/`Part`/`FunctionCall` types.

---

## 2. Core architecture: the execution model

### 2.1 The vocabulary of one run

The clearest statement is in Go [`agent/context.go`](https://github.com/google/adk-go/blob/main/agent/context.go) [V]:

```
┌─────────────────────── invocation ──────────────────────────┐
┌──────────── llm_agent_call_1 ────────────┐ ┌─ agent_call_2 ─┐
┌──── step_1 ────────┐ ┌───── step_2 ──────┐
[call_llm] [call_tool] [call_llm] [transfer]
```

- **Invocation**: one user message, ending with a final response. It is driven by `Runner.run` and has one `invocation_id`.
- **Agent call**: one `Agent.run(ctx)`. It ends when that agent's stream ends.
- **Step** (LLM agents only): **one** model call, plus executing any function calls it requested.

### 2.2 The data flow

```
user msg ─► Runner ──get/create──► SessionService ──► Session{id, app, user, state, events[]}
              │  append user Event (persisted)
              │  pick agent to run (root, or last agent that was transferred to / asked a function call)
              │  build InvocationContext{session, agent, services, run_config, invocation_id, branch}
              ▼
          Agent.run(ctx)  ──►  Stream<Result<Event>>
              │                       │
              │   for each event:     ▼
              │   if !partial ─► SessionService.append_event(session, event)
              │                    └─ applies event.actions.state_delta
              │                       (app:/user: scopes are shared, temp: is dropped)
              │   plugins.on_event ─► yield to caller
              ▼
          stream ends ─► (Go) optional compaction ─► done
```

[V] Sources: Go [`runner/runner.go`](https://github.com/google/adk-go/blob/main/runner/runner.go) (`run`, `appendMessageToSession`, `findAgentToRun`, `compactAfterInvocation`). Python [`runners.py`](https://github.com/google/adk-python/blob/main/src/google/adk/runners.py). State prefixes `app:`, `user:` and `temp:` are in Python [`sessions/state.py`](https://github.com/google/adk-python/blob/main/src/google/adk/sessions/state.py) (lines 108–110).

**Key invariant [V]:** the runner persists an event **before** the next step runs. Each step rebuilds the LLM request *from the session's event history*. This is what lets later steps and transferred agents see earlier tool results. A Rust design must keep it. The consequence is that the agent's stream is **pulled** by the runner. It is not a fire-and-forget producer.

### 2.3 Agent

[V] The Go [`agent.Agent`](https://github.com/google/adk-go/blob/main/agent/agent.go) interface is `Name, Description, Run(InvocationContext) iter.Seq2[*Event, error], SubAgents, FindAgent, FindSubAgent`. The base `agent.Run` wraps the user `run` function with:

1. telemetry span
2. `before_agent` callbacks (plugins first, then agent callbacks). If one returns content, it becomes a final event and the invocation ends.
3. the agent body. Events with no `Author` get the agent's name.
4. `after_agent` callbacks
5. on-error callbacks

Every SDK uses the same template-method shape: Python `BaseAgent.run_async` → `_run_async_impl`, Java `BaseAgent.runAsync`, Kotlin `BaseAgent.runAsync` → `Flow<Event>`, TS `async *runAsync`.

### 2.4 LLM agent and the LLM flow

[V] Python [`flows/llm_flows/base_llm_flow.py`](https://github.com/google/adk-python/blob/main/src/google/adk/flows/llm_flows/base_llm_flow.py) `run_async` loops `_run_one_step_async` until the last event `is_final_response()` or the invocation is aborted. One step runs:

1. **Preprocess.** An ordered list of *request processors* builds an `LlmRequest`. Go names them in [`internal/llminternal`](https://github.com/google/adk-go/tree/main/internal/llminternal):
   - `basic` (model config)
   - `auth_preprocessor`
   - `request_confirmation`
   - `instruction` (templated system instruction with `{state_key}` injection)
   - `identity`
   - `contents`: rebuilds history from session events, filtered by **branch** and rewriting other agents' messages as context
   - `context_cache`, `compaction`
   - `agent_transfer`: injects a `transfer_to_agent` tool plus instructions
   - `tools` (tool declarations)
   - `outputschema`
2. `before_model` callbacks. They can short-circuit with a canned response.
3. `model.generate_content(req, stream)` yields `LlmResponse` chunks. Partial chunks are yielded as `partial=true` events and are not persisted.
4. `after_model` callbacks.
5. **Postprocess.** If the response holds function calls, run the tools in parallel (`functions.go`, `functions.py`). Each tool gets a **ToolContext** with its own `EventActions`. Tool results are merged into **one function-response event** that carries the merged `state_delta`, `artifact_delta`, `transfer_to_agent`, `escalate`, `skip_summarization`, auth requests and confirmation requests.
6. If `actions.transfer_to_agent` is set, the flow finds that agent in the tree and runs it inside the same invocation.

`Event::is_final_response()` [V] (Go [`session/session.go`](https://github.com/google/adk-go/blob/main/session/session.go)) returns true when the event has no function calls, no function responses, is not partial, and has no trailing code-execution result. It also returns true if `skip_summarization` is set or long-running tool IDs are present.

### 2.5 Tools

[V] Go [`tool/tool.go`](https://github.com/google/adk-go/blob/main/tool/tool.go) defines a minimal `Tool{Name, Description, IsLongRunning}`. Execution goes through internal interfaces: a declaration for the model, plus `Run(ctx, args) (map[string]any, error)`. A `Toolset{Name, Tools(ReadonlyContext)}` resolves tools dynamically per request. This is how MCP works, and it allows filtering and confirmation wrapping. [`functiontool.New[TArgs, TResults]`](https://github.com/google/adk-go/blob/main/tool/functiontool/function.go) infers the JSON schema from a Go struct. That is the closest analogue to what Rust can do with `schemars`.

Special tools are not special-cased in the runtime. `transfer_to_agent`, `exit_loop` (sets `escalate`), `agent_tool` (an agent wrapped as a tool), `load_memory` and `load_artifacts` are all ordinary tools that set `EventActions`. **[R]** This is an important simplification to keep.

### 2.6 Multi-agent orchestration

- **LLM-driven delegation [V]:** a `transfer_to_agent(agent_name)` function call sets `actions.transfer_to_agent`. Allowed targets are sub-agents, the parent and peers, unless disallowed. On the *next* user message the runner resumes with the last-active agent (`findAgentToRun`).
- **Workflow agents [V]:** `SequentialAgent`, `ParallelAgent` and `LoopAgent` ([`agent/workflowagents`](https://github.com/google/adk-go/tree/main/agent/workflowagents)) are deterministic `Agent`s.
  - `ParallelAgent` runs children concurrently, each on its own **branch** (`parent.child`), so their histories stay isolated.
  - `LoopAgent` repeats until `max_iterations` or a child event has `escalate=true`.
- **Agent-as-tool [V]:** `agenttool` runs a child agent in an isolated sub-invocation and returns its final text as the tool result.
- **ADK 2.0 graphs [V]:** in Go [`workflow/workflow.go`](https://github.com/google/adk-go/blob/main/workflow/workflow.go), `Node{Name, Config, Input/OutputSchema, Validate*, Run(ctx, input) iter.Seq2[*Event, error]}`. `Edge{From, To, Route}` uses routes matched against `event.Routes`. There are join nodes, retry, a dynamic scheduler, persistence and resume via `RequestInput{InterruptID}`. `Event` gained `Routes`, `RequestedInput`, `Output` and `NodeInfo{Path}`. Python's [`workflow/`](https://github.com/google/adk-python/tree/main/src/google/adk/workflow) mirrors it.

### 2.7 Callbacks and plugins

[V] Callbacks are per agent: before/after agent, before/after model, before/after tool, plus on-error. A callback that returns a value **replaces** the step's result. Plugins ([`plugin/`](https://github.com/google/adk-go/tree/main/plugin)) are runner-wide bundles of the same hooks plus `on_user_message` and `on_event`, and they run *before* agent-level callbacks. They are a cross-cutting layer over the same hook points, not a new mechanism.

### 2.8 Memory and artifacts

[V] `ArtifactService` stores versioned binary `Part`s keyed by `(app, user, session?, filename)`. Saves are recorded in `actions.artifact_delta`. `MemoryService` provides `add_session_to_memory` and `search_memory(query)`, exposed to the model through the `load_memory`/`preload_memory` tools. Both are optional services injected into the runner and reached from contexts.

### 2.9 Streaming (two different things)

1. **Token streaming in normal runs [V]:** `RunConfig.streaming_mode = SSE`. The model yields partial `LlmResponse`s, which become `partial` events that are not persisted, followed by an aggregated final event.
2. **Live/bidirectional (audio/video) [V]:** `run_live` with a `LiveRequestQueue` over a websocket model connection (`BaseLlmConnection`). Per the docs badge it is available in Python, Java and Kotlin, and Go has `agent/live.go`. It is a separate execution path with significant extra complexity.

### 2.10 Auth, observability, evaluation

- **Auth [V]:** tools request credentials by setting `actions.requested_auth_configs`. The client completes OAuth and returns the credential in a function response. The docs badge for tool authentication lists Python only; the other SDKs have partial implementations (Go `tool/toolauth`, TS `auth/`).
- **Observability [V]:** OpenTelemetry spans for invocation, agent, LLM call and tool call, using GenAI semantic conventions. Go [`telemetry/`](https://github.com/google/adk-go/tree/main/telemetry).
- **Evaluation [V]:** a full framework (eval sets, trajectory and response metrics, user simulation) exists **only in Python** ([`evaluation/`](https://github.com/google/adk-python/tree/main/src/google/adk/evaluation)). The docs badge says Python only. Go and TS expose eval *routes and CLI storage* for the dev UI, not a scoring framework.

---

## 3. Source-code findings that matter for Rust

| # | Finding [V] | Consequence for Rust [R] |
|---|---|---|
| F1 | Every SDK models an agent run as a **lazy, pull-based stream of events**: Go `iter.Seq2`, Java `Flowable`, Kotlin `Flow`, TS `AsyncGenerator`, Python `AsyncGenerator`. | `fn run(&self, ctx) -> BoxStream<'static, Result<Event>>`. Dropping the stream cancels the run, which is native Rust cancellation and needs no token plumbing. |
| F2 | Go's model API is **one method** with a `stream bool` flag that returns a sequence. Non-streaming is a 1-item sequence. | Same in Rust. One `generate(req) -> BoxStream<Result<LlmResponse>>`, with streaming chosen in the request. This avoids two code paths in the flow. |
| F3 | State is **never mutated directly** by agents or tools. Writes go to the `EventActions.state_delta` of the event under construction, and the session service applies them on append. | Tools get their own `EventActions` buffer, so concurrent tool calls never share a mutable state map. No locks are needed on session state during a step. This fits Rust well. |
| F4 | Go v2 unified `ToolContext` and `CallbackContext` into one `agent.Context` ([README-v2](https://github.com/google/adk-go/blob/main/README-v2.md)), and the change broke every mock. | Start with **one `Context` type** instead of four. Use concrete structs, not traits, so the surface can grow without breaking implementors. |
| F5 | Go v2 made event IDs and timestamps come from a `platform` provider on the context, for deterministic replay. | Inject `Clock` and `IdGen` via the runner from day one. This makes tests deterministic and is required later for 2.0 resume. |
| F6 | Event JSON is **camelCase** in Go (`invocationId`, `stateDelta`, …) and in Python's pydantic aliases. | `#[serde(rename_all = "camelCase")]`. This could enable interop with the ADK web dev UI and stored sessions later. Compatibility is [A] until tested against golden fixtures. |
| F7 | Request processors are an ordered, named, replaceable list (Python `insert_request_processor_before`, …). | Keep them **internal** in v0.x. Expose them later only if users need it. They are an easy source of semver lock-in. |
| F8 | The 2.0 graph engine is large: Go `workflow/` has about 40 source files plus about 40 test files. | Do not put it in Tier 1. Design `Event` so the 2.0 fields (`routes`, `output`, `node_info`, `requested_input`) can be added as optional fields without a breaking change. |
| F9 | All SDKs depend on Google GenAI types. Go and Python use the official `genai` SDK. Rust has **no official Google GenAI SDK** [A, see 6.3]. | We must own `Content`, `Part`, `FunctionCall`, `FunctionResponse`, `Schema`, `GenerateContentConfig`. Keep them minimal and serde-compatible with Gemini REST JSON. |

---

## 4. Comparison of the official SDKs

| | Python | Go | Java | Kotlin | TypeScript |
|---|---|---|---|---|---|
| Version (2026-12) [V] | 2.17.1 | 2.11.0 | 2.0.1 | 2.2.0 | 2.7.0 |
| Async model [V] | `asyncio` async generators | `iter.Seq2` + `context.Context` (sync iterators, goroutines inside) | RxJava 3 `Flowable`/`Single` | coroutines `Flow`, KMP (JVM + Android) | `async *` generators |
| Agent definition | Pydantic classes, subclass `BaseAgent` | `Config` struct + `New()`. Custom agent = `Run` func, not a subclass | Builder (`LlmAgent.builder()`) | DSL / builders | Classes + options objects |
| Tool definition | Python function plus docstring introspection | `functiontool.New[Args,Res]` with reflection schema | Annotations / reflection | KSP-generated schemas (`jvmAndroidKspTest`) | Zod / JSON schema |
| Model providers in core [V] | Gemini, Anthropic, LiteLLM, Apigee, Gemma | Gemini, Anthropic, OpenAI, Apigee | Gemini, Claude, Apigee | Gemini core, plus Anthropic/OpenAI in `integrations/` | Gemini, Gemma, Apigee, Chrome Prompt API |
| Packaging | One package + extras | One module, many packages | Maven multi-module (`core`, `a2a`, `contrib/*`) | Gradle multi-module (`core`, `a2a`, `firebase`, `integrations/*`) | `core` package |

**Shared concepts [V]:** Agent tree; Runner; Session/State/Event with `EventActions`; SessionService/ArtifactService/MemoryService interfaces with in-memory defaults; LLM agent step loop; tools/toolsets; transfer; Sequential/Parallel/Loop; callbacks; plugins; 2.0 graph workflows.

**Language-specific choices worth noting:**

- **Go is the best template for Rust.** It uses interfaces, not inheritance. Its config struct plus constructor maps to a Rust builder. Its explicit `context.Context` maps to an explicit `Context`. Its iterator streams map to `Stream`. Errors are values.
- **Java and Kotlin use builders.** That validates the builder-pattern proposal for Rust.
- **Python is the feature superset and the reference for semantics**, but it relies on runtime introspection (docstrings, pydantic, `isinstance`), which does not translate. Do not copy its class hierarchy.
- **Concurrency:** Go runs parallel tool calls and `ParallelAgent` children in goroutines and merges results. Kotlin uses structured concurrency. Rust can do the same *without spawning*, using `FuturesUnordered` / `stream::select_all`. That keeps the core runtime-neutral, and dropping the parent cancels the children.

---

## 5. Feature compatibility matrix

Legend: ● present in source **and** listed by the docs badge · ◐ present in source, docs badge omits it or partial · ○ absent. All [V] as of 2026-12-20.

| Feature | Py | Go | Java | Kt | TS | **Rust plan** |
|---|---|---|---|---|---|---|
| LlmAgent, tools, runner, sessions | ● | ● | ● | ● | ● | Tier 1 |
| Sequential / Parallel / Loop | ● | ● | ● | ● | ● | Seq T1, Par/Loop T2 |
| Agent transfer / agent-as-tool | ● | ● | ● | ● | ● | T2 |
| Callbacks | ● | ● | ● | ● | ● | T1 (agent/model/tool hooks) |
| Plugins | ● | ● | ● | ● | ● | T2 |
| Memory / Artifacts | ● | ● | ● | ● | ● | T2 (in-memory), T3 (persistent) |
| Context compaction | ● | ● | ● | ● | ● | T3 |
| Graph workflows (2.0) | ● | ● | ● | ● | ● | T3 (see Q2) |
| MCP tools | ● | ● | ● | ● | ● | T2 via `rmcp` |
| A2A | ● | ● | ◐ (`a2a/` module) | ● | ● | T3 via `a2a-lf` |
| Live bidi streaming | ● | ◐ (`agent/live.go`) | ● | ● | ◐ | Not planned before 1.0 |
| Tool authentication (OAuth flow) | ● | ◐ | ◐ | ◐ | ◐ | T3 |
| Code executors / planners | ● | ○ | ◐ (code executors) | ○ | ● | Not planned |
| Evaluation framework | ● | ○ (dev-server routes only) | ○ | ○ | ◐ (CLI storage) | T3, minimal |
| OpenTelemetry | ● | ● | ◐ | ● | ◐ | T2 (`tracing` spans), T3 (OTel export) |
| Non-Google model providers | Anthropic, LiteLLM | Anthropic, OpenAI | Claude | Anthropic, OpenAI | ○ | T2: OpenAI-compatible first |

---

## 6. Rust ecosystem research

All numbers are from the crates.io API on 2026-12-20 [V]. "Recent" means downloads in the last 90 days.

### 6.1 Foundations

| Need | Choice [R] | Version, license, recent downloads | Rationale / rejected |
|---|---|---|---|
| Async runtime | **tokio** | 1.54.2, MIT, 391M | De-facto standard, and `reqwest`, `rmcp` and `a2a-lf` all require it. The core avoids `tokio::spawn` so it is not tied to tokio's executor. async-std is discontinued, and smol has a thin ecosystem. |
| Streams | **futures** (`Stream`, `BoxStream`, `FuturesUnordered`) + **async-stream** (`try_stream!`, internal use only) | 0.3.34 / 0.3.6, MIT/Apache | `Stream` is still not in std [V: google-cloud-rust README says the same]. `async-stream` is low-churn (last release 2024) but stable. An alternative is hand-written channels. |
| HTTP | **reqwest** (`rustls`, `json`, `stream`), behind provider features | 0.13.5, MIT/Apache, 333M | Standard. Default TLS = rustls, so no OpenSSL on Windows/musl. |
| SSE parsing | **hand-rolled** (about 80 lines) | none | Gemini `?alt=sse` and OpenAI streams are simple. This saves a dependency and lets us test it directly. |
| Serialization | **serde** + **serde_json** | 1.0.230 / 1.0.157 | Not optional. |
| Errors | **thiserror** for one `adk::Error` enum | 2.0.21 | Library code must not expose `anyhow`. Examples may use it. |
| Async traits | **No `async-trait` in the public API.** Methods return `BoxFuture<'_, _>` / `BoxStream<'static, _>` explicitly. | — | Native async-fn-in-trait is still **not dyn-compatible**. The Rust project's 2026 goal ([afidt-box](https://goals.rust-lang.org/2026/afidt-box.html)) is to *settle a design* in 2026–27, not to stabilize it. We need `Arc<dyn Agent>` (heterogeneous agent trees) and `Arc<dyn Tool>`. Explicit boxed returns are stable, macro-free, and readable in rustdoc. Users rarely implement `Tool` by hand anyway (see `FunctionTool`). `dynosaur`/`trait-variant` were considered; revisit when native dyn async lands. |
| JSON Schema generation | **schemars 1.x** | 1.2.3, MIT, 320M | Derives the tool parameter schema from `#[derive(JsonSchema, Deserialize)]` args. Output must be **post-processed to Gemini's OpenAPI subset** (strip `$schema`, inline `$ref`s, map `oneOf`/nullable). This is a known pain point, and the zavora project has a `schema_adapter.rs` for it. |
| JSON Schema validation | **none in core** | (`jsonschema` 0.66 if needed) | serde deserialization of typed args *is* validation. Use it only for untyped/MCP tools, behind a feature, if needed. |
| IDs / time | **uuid** (v4) + **std `SystemTime`** behind an injected `Clock` | uuid 1.29.3 | Avoid `chrono` in the public API. Timestamps serialize as f64 seconds, as in Python ADK [A: check the Go format]. `jiff` is excellent but not needed yet. |
| Logging / tracing | **tracing** spans in core. OTel export via `tracing-opentelemetry` + `opentelemetry` behind feature `otel`. | 0.1.45 / 0.34 / 0.33.1 | Users already have `tracing` subscribers. OTel crates are still 0.x and break often, so keep them out of default features. |
| Config | **none** | — | ADK config is code-first. The Python YAML agent-config loader is out of scope. Provider keys come from explicit constructor args or `GOOGLE_API_KEY`/`GEMINI_API_KEY` env lookup helpers. |
| Persistence | **sqlx** (sqlite/postgres) behind feature `sqlx`, Tier 3 | 0.9.1 | In-memory session service first. |
| MCP | **rmcp** (official MCP Rust SDK), feature `mcp`, client side only | 3.16.0, Apache-2.0, 40M, released 2026-12-17 | Official and very active. Features `client`, `transport-child-process`, `transport-streamable-http-client-reqwest`. We wrap it as a `Toolset`. |
| A2A | **a2a-lf / a2a-client-lf / a2a-server-lf** (official `a2aproject/a2a-rs`), feature `a2a` | 0.4.4 / 0.3.1 / 0.6.1, Apache-2.0, MSRV 1.85 | Listed as the official Rust SDK on [a2a-protocol.org/latest/sdk](https://a2a-protocol.org/latest/sdk). Rejected: `a2a-rs` (emillindfors, MIT, community) and `a2a-types` (radkit). Still 0.x, so pin carefully. |
| HTTP server (A2A serve / dev API) | **axum**, Tier 3 only | 0.8.9 | Already required by `a2a-server-lf`. |

### 6.2 Testing

| Purpose | Crate [R] |
|---|---|
| Mock model / tools | **Hand-written `MockModel`** (scripted responses) in `adk::testing`, behind feature `testing`, so downstream users can test their agents. No `mockall`: trait objects with boxed futures make it noisy. |
| HTTP fixtures for Gemini client | **wiremock** 0.6.5 (last release 2025-08, still widely used) |
| Golden event logs / JSON compat | **insta** 1.49 (snapshot) |
| Property tests (state-delta merge, SSE parser) | **proptest** 1.12 |
| Supply chain | **cargo-deny** (licenses, advisories, duplicates) + **cargo-audit** in CI |

### 6.3 Model access (Gemini)

- [V] Official Google Rust clients exist for **Google Cloud** ([`googleapis/google-cloud-rust`](https://github.com/googleapis/google-cloud-rust), for example `google-cloud-aiplatform-v1` 1.20.0, Apache-2.0). Streaming support is behind an `unstable-streams` feature. MSRV is 1.93 (`google-cloud-gax`). It targets **Vertex AI**, not the Gemini Developer API (API key), and pulls in large generated code.
- [A] There is **no official Google GenAI SDK for Rust**. `google-genai` on crates.io is a 2024 v0.0.2 squat. `gemini-rust` (MIT, 3.0.0, active, third-party) exists, but adopting it would tie our core `Content` types to an external crate's breaking-change cadence.
- **[R]** Write our own thin client (`model::gemini`, feature `gemini`, on by default) over the REST `generateContent` / `streamGenerateContent?alt=sse` endpoints. Support API key first; Vertex (OAuth via `gcp_auth` or `google-cloud-auth`) comes in Tier 2. This is about 600–900 lines including conversions, and it lets the `Content` types be *ours*.
- **[R] Second provider:** an **OpenAI-compatible chat-completions** client covers OpenAI, Ollama, vLLM, OpenRouter, LM Studio and others with one implementation. Do Anthropic after that. Wrapping `genai` (jeremychone, multi-provider, MIT/Apache) instead is possible, but its types would leak; consider it as an optional adapter only.

---

## 7. Existing Rust agent frameworks

| Project | Status [V] | What it solves | Gap vs ADK |
|---|---|---|---|
| **zavora-ai/adk-rust** | v3.0.0, Apache-2.0, 51 crates, about 1.68M LOC, edition 2024, MSRV 1.95, very active. Crates: `adk-rust`, `adk-core`, `adk-agent`, `adk-model`, `adk-tool`, `adk-session`, `adk-graph`, `adk-eval`, `adk-realtime`, `adk-server`, … | **An ADK-inspired Rust framework with very broad scope**: LLM/workflow agents, sessions, artifacts, memory, MCP, A2A, graph, realtime, eval, telemetry, plus a lot beyond ADK (governance, budgets, payments, browser/computer use, kernel, harness, durable runs). Core traits ([`adk-core/src/agent.rs`](https://github.com/zavora-ai/adk-rust/blob/main/adk-core/src/agent.rs)): `Agent: Send+Sync` with `EventStream = Pin<Box<dyn Stream<Item=Result<Event>>+Send>>`, and `Llm` via `async-trait`. | Not a gap in features. The difference is **philosophy**: it is the "10–50 crates" architecture you explicitly asked to avoid, and it has grown well past ADK's scope. Its `Agent`/`Llm` trait shape is very close to what this report independently recommends, which validates the approach but leaves little room for differentiation on the API alone. |
| **rig** (`rig-core`) | 0.47.2, MIT, 2.76M recent downloads, active | Excellent provider abstraction (about 20 providers), embeddings/RAG, a simple agent with tools | No sessions/event log, no runner, no multi-agent orchestration, no callbacks/plugins. Lacks ADK's execution model. MIT, still 0.x with frequent breaks. |
| **genai** (jeremychone) | 0.7.7, MIT/Apache | Multi-provider chat client | Client only. A possible optional model adapter. |
| **langchain-rust** | 8.0.0, MIT | LangChain port | A different paradigm (chains), not ADK. |
| **graph-flow** | 0.8.1, MIT | Graph execution for LLM workflows | Close to ADK 2.0 graphs but no ADK semantics. |
| **AutoAgents / swarms-rs / kalosm / llm-chain** | Small, or stale (llm-chain last released 2023, kalosm 2025-02) | — | Not suitable foundations. |

**Reuse decision [R]:** reuse **protocol SDKs** (`rmcp`, `a2a-lf`) and **infrastructure** (tokio, reqwest, serde, schemars, tracing). Do **not** build on another agent framework: each would impose its own `Message`/`Tool` types, which conflict with ADK's `Content`/`Event` model.

### 7.1 [Q1] Positioning: the decision you need to make

Options, with my assessment:

| Option | Pros | Cons |
|---|---|---|
| **A. Contribute to zavora-ai/adk-rust instead** | Largest existing user base, and no duplicated effort | Its architecture is the opposite of your stated philosophy. You would not own the design. |
| **B. Build a deliberately minimal, ADK-faithful alternative** (my recommendation, *if* you want your own project) | Clear niche: "small, auditable, ADK-semantics-first, wire-compatible with ADK event/session JSON, one crate". Easy for others to read and trust. | Must pick a **different crates.io name** and be explicit about the difference. The README must not claim to "fill the gap". |
| **C. Proceed as originally framed** | — | Not viable: the name and the "no Rust ADK" premise are already taken. |

**Name [V]:** taken are `adk-rust`, `adk`, `adk-core`, `adk-agent`, `adk-rs`, `agentkit`. Free as of 2026-12-20 are `adkit`, `rust-adk`, `adk-lite`, `adk-sdk`, `ferrous-adk`, `oxadk`. Also consider trademark: "ADK"/"Agent Development Kit" are Google's names. A name like `adk-sdk` could read as official. **[R]** Pick something descriptive and clearly unofficial, state "unofficial, community-maintained, not affiliated with Google" in the README, and do not use Google logos. The GitHub repo can keep its current name.

---

## 8. Recommended architecture

### 8.1 Principles

1. **One crate until a split is forced.** Only two things justify a second crate: (a) a proc-macro (`#[tool]`, which must be its own crate), and (b) an integration whose dependencies are heavy *and* whose release cadence differs (for example, if `a2a-lf` 0.x churn forces frequent majors). Neither applies in M1.
2. **Concrete structs for data, traits only at true extension points.** The extension points are `Agent`, `Model`, `Tool`/`Toolset`, `SessionService`, `ArtifactService`, `MemoryService` and `Plugin`. Everything else (`Event`, `Context`, `LlmRequest`, `RunConfig`) is a struct with private fields plus accessors and builders. That allows adding fields without semver breaks (`#[non_exhaustive]`).
3. **The runner owns persistence; agents own behavior.** Agents never touch the session service directly.
4. **No spawning in core.** Concurrency comes from combinators, so cancellation by drop is total and tests are deterministic.

### 8.2 Critique of the proposed folder layout

The suggested `src/{agent,model,tool,runtime,workflow,session,event,context,streaming,memory,artifact,callback}/` has 12 modules. Comments:

- **`streaming/` should not be a module.** Streaming is a property of `Model::generate` and of the event stream. Live bidi streaming is out of scope.
- **`event/` and `session/` belong together.** `Event`, `EventActions`, `State` and `SessionService` are one concept: the session log. Splitting them creates circular imports.
- **`context/` is one struct**, which belongs next to the runner.
- **`workflow/` vs `agent/`:** Sequential/Parallel/Loop are just `Agent` impls. Put them in `agent/workflow.rs`. Reserve a future top-level `graph/` for ADK 2.0 nodes.
- **`callback/`** is a few type aliases. It lives with `agent/` (agent callbacks) and `plugin.rs`.
- **`memory/` and `artifact/`** are fine as small modules, but they are not Tier 1. Add them when implemented, with no empty placeholders.
- **`config.rs`**: drop it (see 6.1).

### 8.3 Proposed layout (Tier 1 end state)

```
adk-rust/                     (repo; crate name per Q1)
├── Cargo.toml                single [package]; [features]
├── README.md  LICENSE  CONTRIBUTING.md  CHANGELOG.md
├── deny.toml                 cargo-deny config
├── src/
│   ├── lib.rs                docs, re-exports, `prelude`
│   ├── error.rs              `Error` (thiserror, #[non_exhaustive]), `Result<T>`
│   ├── types.rs              Content, Part, Role, FunctionCall, FunctionResponse, Blob  (Gemini-compatible serde)
│   ├── session/
│   │   ├── mod.rs            Session, State (+ scope prefixes), SessionService trait
│   │   ├── event.rs          Event, EventActions, is_final_response()
│   │   └── in_memory.rs      InMemorySessionService
│   ├── model/
│   │   ├── mod.rs            Model trait, LlmRequest, LlmResponse, GenerateConfig
│   │   ├── gemini.rs         [feature "gemini"] REST client + conversions
│   │   └── sse.rs            minimal SSE decoder (internal)
│   ├── tool/
│   │   ├── mod.rs            Tool, Toolset traits, ToolDeclaration
│   │   ├── function.rs       FunctionTool::new(name, desc, |args: T, ctx| async {..})
│   │   └── schema.rs         schemars → Gemini schema adapter (internal)
│   ├── agent/
│   │   ├── mod.rs            Agent trait, callbacks, agent tree helpers
│   │   ├── llm/              LlmAgent + builder; flow.rs (step loop); request processors (private)
│   │   └── workflow.rs       SequentialAgent (T1); ParallelAgent, LoopAgent (T2)
│   ├── runner.rs             Runner + builder, RunConfig, Context, Clock/IdGen injection
│   └── testing.rs            [feature "testing"] MockModel, recording helpers
├── examples/                 hello.rs, tools.rs, sequential.rs (all compile in CI)
└── tests/                    integration tests against MockModel; wiremock tests for gemini
```

**Feature flags [R]:** `default = ["gemini", "rustls"]`, plus `testing`. Tier 2/3 adds `openai`, `anthropic`, `mcp`, `a2a`, `otel` and `sqlx`. With `--no-default-features`, the core compiles with **no HTTP stack**. CI tests that combination.

**Future crate splits (only if justified):** `adk-macros` (a proc-macro `#[tool]` / `#[derive(Tool)]`, Tier 2, optional sugar over `FunctionTool`). A separate server/CLI crate if a dev-UI-compatible HTTP API is added (Tier 3), because binaries should not bloat the library.

### 8.4 Core types (sketch, not implementation)

```rust
pub type EventStream = BoxStream<'static, Result<Event>>;

pub trait Agent: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn description(&self) -> &str { "" }
    fn sub_agents(&self) -> &[Arc<dyn Agent>] { &[] }
    /// Lazily produces this agent's events. Dropping the stream cancels the run.
    fn run(&self, ctx: InvocationContext) -> EventStream;
}

pub trait Model: Send + Sync + 'static {
    fn name(&self) -> &str;
    /// Non-streaming requests yield exactly one final response.
    fn generate(&self, req: LlmRequest) -> BoxStream<'static, Result<LlmResponse>>;
}

pub trait Tool: Send + Sync + 'static {
    fn declaration(&self) -> ToolDeclaration;          // name, description, parameters schema
    fn is_long_running(&self) -> bool { false }
    fn call<'a>(&'a self, ctx: ToolContext, args: serde_json::Value)
        -> BoxFuture<'a, Result<serde_json::Value>>;
}

pub trait SessionService: Send + Sync + 'static {
    fn create(&self, req: CreateSession) -> BoxFuture<'_, Result<Session>>;
    fn get(&self, key: &SessionKey, opts: GetOptions) -> BoxFuture<'_, Result<Option<Session>>>;
    fn list(&self, app: &str, user: &str) -> BoxFuture<'_, Result<Vec<SessionMeta>>>;
    fn delete(&self, key: &SessionKey) -> BoxFuture<'_, Result<()>>;
    fn append_event(&self, session: &mut Session, event: Event) -> BoxFuture<'_, Result<Event>>;
}
```

Design notes:

- **`'static` streams** mean contexts are *owned*. `InvocationContext` is a cheap `Clone` (an `Arc` inside) holding the session snapshot handle, the services, the agent, `RunConfig`, `invocation_id`, `branch`, and an `ended` flag (`Arc<AtomicBool>`). This avoids lifetime-parameterized public types, which would be the biggest DX risk.
- **One context per role, all built on a shared inner:** `InvocationContext` (agents), `ToolContext` = callback context (state read through + a local `EventActions` buffer, `function_call_id`, artifact/memory access). This follows Go v2's unification (F4).
- **Session snapshot inside a run:** the runner holds the authoritative `Session` and appends events. Agents read history through `ctx.session()`, which returns a read guard over a shared `Arc<RwLock<Session>>`. The guard is never held across `.await`, and an API that only exposes clones/iterators enforces that. **[Q3, minor]** The alternative is pure message-passing, where agents receive history slices. I prefer the lock, because ADK semantics need "read latest state" mid-step.
- **Typed tools:**

```rust
#[derive(Deserialize, JsonSchema)]
struct WeatherArgs { /// City name
    city: String }

let weather = FunctionTool::new("get_weather", "Get current weather",
    |args: WeatherArgs, ctx: ToolContext| async move {
        ctx.state().set("last_city", &args.city)?;          // recorded into state_delta
        Ok(json!({ "temp_c": 21 }))                          // any Serialize
    });
```

---

## 9. Proposed public API

### 9.1 Hello world

Your illustrative API is **practical with three adjustments**:

```rust
use adk::prelude::*;   // crate name per Q1

#[tokio::main]
async fn main() -> adk::Result<()> {
    let model = Gemini::from_env("gemini-2.5-flash")?;        // reads GEMINI_API_KEY / GOOGLE_API_KEY

    let agent = LlmAgent::builder("assistant")                // (1) name is required, so it is a constructor arg
        .model(model)
        .instruction("You are a helpful assistant.")
        .build()?;

    let runner = Runner::builder("my_app", agent).build()?;    // (2) app_name is part of ADK's session key; in-memory sessions by default

    // (3) ADK is session-centric: the low-level API is the event stream...
    let mut events = runner.run("user-123", "session-1", Content::user("Hello!"));
    while let Some(ev) = events.next().await {
        let ev = ev?;
        if ev.is_final_response() { println!("{}", ev.text()); }
    }

    // ...and a convenience for the common case:
    let reply: String = runner.ask("user-123", "session-1", "Hello again!").await?;
    println!("{reply}");
    Ok(())
}
```

Why the changes:

1. Required fields go in the constructor, so `build()` can only fail on genuinely invalid combinations. Builders can also be `const`-friendly later.
2. `run(user, msg)` without a session ID hides ADK's core concept. Sessions are how state persists. `ask()` is the beginner shortcut. A `session_id` is still required, but sessions are auto-created [R], which matches Go's `getOrCreateSession`.
3. Returning `String` from `run` would discard tool events, transfers, partials and state deltas. The stream is the primitive.

### 9.2 Evolution

```rust
// Custom tools + callbacks
let agent = LlmAgent::builder("weather")
    .model(model.clone())
    .tool(weather)                                   // impl Into<Arc<dyn Tool>>
    .toolset(mcp_toolset)                            // T2, feature "mcp"
    .before_model(|ctx, req| async move { Ok(None) })  // Some(resp) short-circuits
    .output_key("forecast")                          // final text → state["forecast"]
    .build()?;

// Sequential (T1), Parallel/Loop (T2)
let pipeline = SequentialAgent::builder("pipeline")
    .sub_agent(researcher).sub_agent(writer).build()?;
let fanout   = ParallelAgent::builder("fanout").sub_agents([a, b, c]).build()?;
let refine   = LoopAgent::builder("refine").sub_agents([critic, reviser]).max_iterations(5).build()?;

// Delegation (T2): sub-agents on an LlmAgent enable transfer_to_agent automatically
let coordinator = LlmAgent::builder("coordinator").model(model)
    .sub_agents([billing, support]).build()?;

// Custom agent: implement the trait, or use a closure
let custom = FnAgent::new("greeter", |ctx| try_stream! {
    yield ctx.new_event().text("hi").state("greeted", true);
});

// Streaming tokens
let cfg = RunConfig::default().streaming(StreamingMode::Sse);
let mut s = runner.run_with(user, sid, msg, cfg);   // partial events have ev.partial == true

// Persistence (T3)
let runner = Runner::builder("app", agent)
    .session_service(SqliteSessionService::connect("sqlite://adk.db").await?)
    .build()?;
```

**Cancellation:** drop the stream. `runner.run(..)` combined with `tokio::time::timeout`/`select!` works naturally. Tools that must clean up get a `ctx.cancelled()` future (from an internal `tokio_util::sync::CancellationToken`) [R, T2].

---

## 10. Feature prioritization (revised after research)

Changes from your draft: callbacks move **up** to Tier 1, because the flow is built around hook points and adding them later means restructuring it. Delegation and agent-as-tool are **one feature**, built on `EventActions`. Graph workflows (2.0) and compaction are added explicitly. Live streaming and code executors are explicitly excluded.

**Tier 1, foundational (a usable ADK kernel):**
core types (`Content`/`Part`), `Event`/`EventActions`/`State` with scoped prefixes, `SessionService` + in-memory impl, `Model` trait + Gemini (API key, streaming and non-streaming), `Tool`/`Toolset` + `FunctionTool` with schemars, `LlmAgent` step loop (instructions with `{state}` templating, history assembly, parallel tool calls, `output_key`), agent/model/tool callbacks, `Runner` (persistence invariant, auto-create sessions, `ask`), `SequentialAgent`, `FnAgent`, the `Error` model, `MockModel` + test harness, CI.

**Tier 2, advanced ADK:**
`ParallelAgent` (branches), `LoopAgent` (escalate/exit_loop), `transfer_to_agent` + resume-last-agent, `AgentTool`, plugins, token streaming polish (aggregation), in-memory artifacts + `load_artifacts`, in-memory memory + `load_memory`, MCP toolset (`rmcp`), OpenAI-compatible provider, Anthropic provider, Vertex auth, `tracing` spans, cooperative cancellation, tool confirmation (HITL basic), optional `#[tool]` macro.

**Tier 3, extended ecosystem:**
ADK 2.0 graph workflows (nodes/edges/routes/join/interrupt-resume), A2A (`RemoteA2aAgent` client + serve agent), OTel export, persistent sessions (sqlx), GCS/file artifacts, context compaction, tool OAuth flow, OpenAPI toolset, evaluation (eval set runner + trajectory/response-match metrics only), dev-UI-compatible HTTP API, deployment guides.

**Feature dependencies:**

```
types ─► Event/State ─► SessionService ─► Runner ◄─ Model trait ◄─ Gemini
                 │                          ▲
                 └──► Tool/ToolContext ─► LlmAgent flow ─► callbacks ─► plugins
                                          │
     EventActions.transfer/escalate ──────┼─► transfer / LoopAgent / AgentTool
     Event.branch ────────────────────────┼─► ParallelAgent
     ArtifactService/MemoryService ───────┴─► load_artifacts / load_memory tools
     Toolset ─► MCP ;  Agent ─► A2A remote agent ;  Clock/IdGen + Event.node_info ─► 2.0 graphs/resume
```

---

## 11. Milestone roadmap

Each milestone ends with: CI green (fmt, clippy `-D warnings`, test, doc, deny), examples compiling, a CHANGELOG entry, and **no public item without a test that exercises its behavior**.

| M | Scope | Key deliverables | Acceptance criteria / required tests |
|---|---|---|---|
| **M0** | Research + architecture (this doc) | Approved report; Q1–Q5 answered; repo scaffolding plan | Your explicit approval |
| **M1** | Core types + session log | `types`, `Event`, `EventActions`, `State` (scopes), `SessionService`, `InMemorySessionService`, `Error`, `Clock`/`IdGen`, CI pipeline, `cargo-deny` | Unit: state-delta application per scope (`app:`/`user:` shared across sessions, `temp:` dropped); `is_final_response` truth table ported from Go/Python tests; serde round-trip + **golden JSON fixtures produced by Python ADK** (camelCase compatibility); proptest on delta merge |
| **M2** | Model layer | `Model` trait, `LlmRequest`/`LlmResponse`, Gemini REST client (stream + non-stream, function calling, system instruction, generation config), SSE decoder, schemars→Gemini adapter, `MockModel` | wiremock tests for request shape and for streaming chunk assembly; SSE parser fuzz/proptest; schema adapter snapshot tests (nested structs, enums, `Option`, `Vec`); one `#[ignore]` live test gated on an env key |
| **M3** | LLM agent + tools + runner | `Agent`, `LlmAgent` flow, `FunctionTool`, parallel tool execution, `ToolContext` actions merge, `Runner` (persistence invariant, auto-create, `ask`), callbacks, instruction templating, `output_key` | Lifecycle tests with MockModel: text-only turn; tool call → response → final; 2 parallel tool calls with merged deltas; tool error surfaced as a function-response error (ADK semantics) vs a runtime `Err`; callback short-circuit at each hook; drop-mid-stream cancels pending tool futures; history rebuilt from session across turns |
| **M4** | Sequential + custom agents → **v0.1.0 (Tier 1 complete)** | `SequentialAgent`, `FnAgent`, examples, rustdoc for all public items, README | Sequential state handoff via `output_key`; nested sequential; doc tests; examples in CI; MSRV check. *Do not publish to crates.io before Q1 is resolved.* |
| **M5** | Workflow + multi-agent | `ParallelAgent` (branches), `LoopAgent`, `exit_loop`, `transfer_to_agent`, resume-last-agent, `AgentTool` | Branch isolation of history; parallel event interleaving is deterministic under MockModel; loop terminates on escalate and on max; transfer to child, parent and peer; disallowed transfer rejected; next turn resumes the transferred agent |
| **M6** | Streaming, plugins, cancellation, tracing | SSE partial events + aggregation, `Plugin` trait, `tracing` spans, `ctx.cancelled()`, tool confirmation | Partial events are not persisted; final aggregated event equals the non-streaming result; plugin ordering before agent callbacks; span tree asserted with a test subscriber |
| **M7** | Memory + artifacts | Traits, in-memory impls, `load_artifacts`, `load_memory`/`preload_memory` | Versioning; `artifact_delta` recorded; memory search through the tool |
| **M8** | MCP + more providers | `McpToolset` (stdio + streamable HTTP), OpenAI-compatible, Anthropic, Vertex auth | MCP integration test against an in-process `rmcp` server; provider wiremock suites sharing one conformance test set |
| **M9** | Persistence + compaction | sqlx session service (sqlite/postgres), file artifacts, compaction | Session service conformance suite (the same tests for in-memory and sqlx, like Go's `sessiontestsuite`); restart-and-resume test |
| **M10** | ADK 2.0 graphs | Node/Edge/Route/Join, interrupt + resume, retries | Port of key Go `workflow/*_test.go` scenarios |
| **M11** | A2A, OTel export, evaluation, docs site | `RemoteA2aAgent`, A2A serve, OTel, eval runner | Interop test against a Python/Go ADK A2A agent; eval golden runs |
| **M12** | 1.0 readiness | API review, semver policy, `cargo-semver-checks` in CI, security review, publishing | No `#[doc(hidden)]` escape hatches in prelude; all features documented; publish |

---

## 12. Testing strategy

- **Layers:** unit tests (pure logic: deltas, `is_final_response`, schema adapter, SSE), component tests (flow + runner with `MockModel` and in-memory services), HTTP-fixture tests (providers via wiremock), conformance suites (any `SessionService`/`Model` impl must pass a shared test set), and live tests (`#[ignore]`, run manually or in a nightly job with secrets).
- **Determinism:** inject `Clock`/`IdGen`. The core never spawns. MockModel scripts include tool-call responses. Parallel tests assert on *sets* of events, or use the deterministic poll order of `FuturesUnordered` with ready futures.
- **Cross-SDK parity:** generate golden event logs and session JSON with Python ADK for canonical scenarios, then assert Rust produces equivalent logs (modulo IDs/timestamps) with `insta`. This is the only honest way to claim semantic compatibility.
- **CI:** `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, `cargo test` (default, all-features and no-default-features), `cargo doc -D warnings`, `cargo deny check`, MSRV job, examples build. Windows + Linux runners, since you develop on Windows.
- **Policy:** a feature counts as "implemented" only with behavior tests. No `todo!()` or `unimplemented!()` in public paths.

---

## 13. Security considerations

- **Prompt injection through tool results.** Tools can return attacker-controlled text. Provide `before_tool`/`after_tool` hooks and tool confirmation (HITL) for side-effecting tools, and document that ADK does not sanitize.
- **Secrets:** API keys are held in a `SecretString`-like newtype with redacted `Debug`, never logged, and never put in spans. Error messages from providers must not echo request headers.
- **MCP stdio servers** spawn processes. They require an explicit command, inherit no env by default (allowlist), and are documented as trusted-code-only.
- **State scopes:** `app:` state is shared across all users. Document this clearly, because it is a data-leak footgun.
- **Deserialization limits:** cap SSE line/event sizes and response bodies, to avoid memory DoS from a malicious endpoint.
- **TLS:** rustls by default, and no `danger_accept_invalid_certs`.
- **Supply chain:** `cargo-deny` (advisories, licenses: allow MIT/Apache/BSD/ISC/Unicode/Zlib, deny copyleft in the default graph), minimal default features, committed `Cargo.lock` for examples/CI.
- **Future HTTP server (T3):** bind 127.0.0.1 by default and validate origins/CORS. The zavora v3 changelog notes they had to add exactly this.

## 14. Performance considerations

- Model latency dominates, by orders of magnitude. Optimize for **not adding** latency: stream partials immediately, run tool calls concurrently, and avoid re-serializing history needlessly.
- One `Box` allocation per stream/future at trait boundaries is negligible next to network I/O, so it is an acceptable cost for dyn-compatibility.
- History rebuild per step is O(events). Keep `Event` cheap to clone (`Arc<str>` / `bytes::Bytes` for blobs) and add compaction in M9 for long sessions.
- Never hold locks across `.await`. Contention on the session lock should be near zero, since a single runner owns a session at a time. Document that concurrent `run` calls on **the same session** are unsupported, as in other SDKs [A: matches Python behavior], and detect them with an in-flight flag.
- Compile time: keep proc-macros out of the core path (serde/schemars derive only) and gate heavy deps behind features.

## 15. Major technical risks

| Risk | Impact | Mitigation |
|---|---|---|
| **Name/positioning collision with zavora-ai/adk-rust** | High: discoverability, confusion, crates.io | Q1 decision before any public release |
| Moving target: ADK ships minor releases weekly in 5 languages, and 2.0 changed core contexts | Medium | Track Go + Python as references, pin a "target ADK version" per release, and keep the parity matrix in the repo |
| Gemini schema subset vs schemars output | Medium: tools silently rejected | Adapter + snapshot tests + live test |
| Owning GenAI types (Content/Part) means a large surface that grows with Gemini features | Medium | Model only what Tier 1 needs. Use `#[non_exhaustive]` and an `extra: Map` passthrough for unknown fields |
| Dyn async ergonomics (boxed futures, `'static` bounds) frustrate users | Medium | `FunctionTool`/`FnAgent` closures cover 90% of cases. Hide `BoxFuture` behind them. Revisit when native dyn async lands |
| Semantic drift from ADK (subtle flow behavior) | Medium | Golden-log parity tests from Python ADK |
| 0.x dependencies (`rmcp` 3.x is fine; `a2a-lf` 0.x, OTel 0.x) | Low/Med | Optional features; isolate behind our own types |
| Scope creep (the zavora trajectory) | High for a small team | This tiering; every new module needs a written justification |

## 16. Licensing considerations

- [V] Your repo is **Apache-2.0** (LICENSE in the initial commit). All official ADK SDKs, `rmcp`, `a2a-lf` and the Google Cloud Rust crates are Apache-2.0, so they are compatible.
- **Porting design is fine. Copying code or text carries obligations:** if we port prompt text verbatim (for example, the `transfer_to_agent` instruction template in Go `agent_transfer.go`) or test cases, keep the Apache-2.0 notice and add a `NOTICE`/attribution file. **[R]** Add `NOTICE` from the start, crediting Google ADK as the design reference.
- Dependencies are MIT or MIT/Apache, which is compatible. `cargo-deny` will enforce it.
- **Trademark:** "Google", "Gemini" and, arguably, "Agent Development Kit"/"ADK" are Google's marks. The README should say *unofficial / community / not affiliated with or endorsed by Google*.
- If you ever contribute to or borrow code from zavora-ai/adk-rust (Apache-2.0), attribution rules apply the same way.

---

## 17. Repository and Git findings

- [V] `obstinix/adk-rust` holds exactly one commit, `2bc3635 Initial commit`, with only `LICENSE` (Apache-2.0).
- [V] **Identity discrepancy:** your **global** git config is `user.name=obstinix`, `user.email=obstinix@gmail.com`. The existing commit on GitHub, however, was authored as `Piyush Pandey <139326479+obstinix@users.noreply.github.com>` (the GitHub noreply address). Both are presumably yours, but I can't verify from here which one GitHub associates with the account. **[Q4]** Which email should commits use? I recommend setting the **noreply** address *repo-locally* (`git config user.email 139326479+obstinix@users.noreply.github.com`), since it is the one GitHub already linked to this repo and it keeps your Gmail out of public history.
- Commits will carry no AI co-author trailers, per your instructions. That instruction takes precedence over my default attribution.

---

## 18. Open questions for you

- **Q1 (blocking): positioning and crate name.** Contribute to zavora-ai/adk-rust, or build a minimal ADK-faithful alternative under a new crate name? If the latter, which name? Candidates free today: `adkit`, `adk-lite`, `ferrous-adk`, `oxadk`, `rust-adk`.
- **Q2 (blocking): 1.x kernel first, or ADK 2.0 graph-first?** My recommendation is to build the kernel first (M1–M5) and add graphs in M10. 2.0 sits on the same kernel, and the event schema will be kept forward-compatible.
- **Q3:** Shared `Arc<RwLock<Session>>` snapshot vs message-passing history. I recommend the lock, with no guards held across `.await`.
- **Q4:** Commit email: noreply (recommended) or Gmail?
- **Q5:** MSRV policy. I propose **edition 2024, MSRV 1.85**, which matches `a2a-lf` and keeps the bar low. Alternatively, track stable minus 2.

---

## Appendix A: Sources inspected

Shallow clones taken on 2026-12-20. Key paths:

- Go `google/adk-go` @ 9b48688: `agent/agent.go`, `agent/context.go`, `runner/runner.go`, `session/session.go`, `session/service.go`, `model/llm.go`, `tool/tool.go`, `tool/functiontool/function.go`, `agent/workflowagents/*`, `internal/llminternal/*`, `workflow/*`, `README-v2.md`, `go.mod`
- Python `google/adk-python` @ 0a39bd4: `flows/llm_flows/base_llm_flow.py`, `sessions/state.py`, `agents/*`, `workflow/*`, `models/*`, `version.py`
- Java `google/adk-java` @ 5089c74: `core/.../agents/BaseAgent.java`, `models/BaseLlm.java`, `runner/Runner.java`, `tools/BaseTool.java`, module layout
- Kotlin `google/adk-kotlin` @ 46ac33a: `core/src/commonMain/.../agents/BaseAgent.kt`, runners, sessions, module layout
- TypeScript `google/adk-js` @ b0f884a: `core/src/agents/base_agent.ts`, `models/base_llm.ts`, `runner/runner.ts`
- Docs `google/adk-docs` @ 7b4125a: `docs/2.0/*`, language-support badges across feature pages
- `zavora-ai/adk-rust` @ HEAD 2026-12-20: workspace `Cargo.toml`, `README.md`, `adk-core/src/{agent,model,tool}.rs`
- crates.io API metadata for every crate cited; [Rust project goals 2026](https://goals.rust-lang.org/2026/afidt-box.html); [A2A SDK list](https://a2a-protocol.org/latest/sdk); [rmcp README](https://github.com/modelcontextprotocol/rust-sdk/blob/main/crates/rmcp/README.md)

**Not done in M0 (honest scope):** I did not run any SDK's test suite. I did not read every request processor line by line. I did not verify the timestamp wire format across SDKs. I did not evaluate zavora-ai/adk-rust's runtime behavior, only its structure and core traits.
