# Architecture

adkit is one crate. This page shows how its modules fit together, what
happens inside one turn, and where your own code plugs in. The [key
concepts](concepts.md) explain the vocabulary first.

## Layers

| Layer | Module | Holds |
|---|---|---|
| Runs a turn | [`runner`](../reference/api/runner.md) | `Runner`: loads the session, runs the agent, stores each event |
| | [`plugin`](../reference/api/plugin.md) | hooks around every agent, model call and tool call of a runner |
| | [`compaction`](../reference/api/compaction.md) | summaries of old events, made after a turn |
| Decides what happens | [`agent`](../reference/api/agent.md) | the `Agent` trait, `LlmAgent`, workflow agents, contexts, callbacks |
| | [`graph`](../reference/api/graph.md) | graph workflows: nodes, edges, joins, pauses |
| | [`a2a`](../reference/api/a2a.md) | agents served or called over Agent2Agent |
| Called by agents | [`model`](../reference/api/model.md) | the `Model` trait and the Gemini, OpenAI-compatible and Claude clients |
| | [`tool`](../reference/api/tool.md) | the `Tool` trait, function tools, approval |
| | [`mcp`](../reference/api/mcp.md) | tools from MCP servers |
| Keeps data | [`session`](../reference/api/session.md) | events, state and the services that store them |
| | [`artifact`](../reference/api/artifact.md), [`memory`](../reference/api/memory.md) | versioned files; searchable past sessions |
| Shared by all | [`types`](../reference/api/types.md) | messages and their parts |
| | [`error`](../reference/api/error.md), [`platform`](../reference/api/platform.md), [`telemetry`](../reference/api/telemetry.md) | the error type; clock and ids; tracing spans |
| For tests | [`testing`](../reference/api/testing.md), [`evaluation`](../reference/api/evaluation.md) | a scripted model; ADK eval sets |

Two rules keep the layers apart:

- **Only the runner writes to a session.** Agents, tools and callbacks
  describe changes on an event; the runner stores the event and applies them.
- **Agents know traits, not vendors.** An `LlmAgent` holds an `Arc<dyn Model>`
  and `Arc<dyn Tool>`s. Provider types stay inside their client module, so
  switching a provider does not touch agents, sessions or stored data.

Each module's page in the [API reference](../reference/api/index.md) lists the
modules whose types it uses and the ones that use it.

## One turn, step by step

What `Runner::run` does with a user's message:

1. **Take the session's turn.** If another turn is running in the session, fail
   or wait, as [configured](../runtime/index.md#one-turn-per-session-at-a-time).
2. **Load the session**, or create it.
3. **Choose the agent.** If the message answers an open function call, the
   agent that made the call. Otherwise the agent that spoke last, if it can
   still transfer back, or the root agent.
4. **Store the message** as an event, after plugins have seen it.
5. **Run the agent** and, for each event it yields: let plugins see it, store
   it, apply its state changes, pass it to the caller. Only then is the agent
   polled again. Streaming fragments skip the storing.
6. **Finish:** `after_run` plugins, then compaction if it is due.

Inside step 5 an `LlmAgent` has a loop of its own:

1. Build the request: instruction with state filled in, the visible history,
   the declarations of the tools.
2. Run `before_model` hooks, call the model, run `after_model` hooks.
3. Yield the response as an event.
4. If it holds function calls, run the tools concurrently, yield their results
   as one event, and start again. If not, that was the final response.

Because every step is an event that is stored before the next one starts, a
turn that stops halfway, through an error, a dropped stream or a restart,
leaves a history that is true up to that point.

## Where your code plugs in

| Trait | Implement it to | Built in |
|---|---|---|
| [`Agent`](../agents/custom-agents.md) | decide in code what happens next | `LlmAgent`, `SequentialAgent`, `ParallelAgent`, `LoopAgent`, `FnAgent`, `Workflow`, `RemoteA2aAgent` |
| [`Model`](../models/custom.md) | reach another provider | `Gemini`, `OpenAiResponses`, `OpenAi`, `Claude`, `MockModel` |
| [`Tool`](../tools/index.md#writing-a-tool-by-hand) | control a tool's schema and call | `FunctionTool`, `AgentTool`, [others](../tools/built-in-tools.md) |
| [`Toolset`](../tools/index.md#choosing-tools-per-request) | decide the tools per request | `McpToolset` |
| [`Node`](../graphs/index.md) | write a graph step that yields several events | `FnNode`, `AgentNode` |
| [`Plugin`](../runtime/plugins.md) | add a concern to every agent | none |
| `SessionService` | store sessions elsewhere | `InMemorySessionService`, `SqlSessionService` |
| `ArtifactService` | store files elsewhere | `InMemoryArtifactService`, `FileArtifactService` |
| [`MemoryService`](../sessions/memory.md#your-own-service) | search memory your way | `InMemoryMemoryService` |
| [`EventsSummarizer`](../sessions/compaction.md#your-own-summarizer) | summarize differently | `LlmEventSummarizer` |
| `Clock`, `IdGenerator` | control time and ids | `SystemClock`, `UuidV4`, `ManualClock`, `SequentialIds` |

All of them are object safe. Builders take a value (`.tool(t)`) or a shared
one (`.shared_tool(arc)`).

## Dependencies

The core depends on `serde`, `serde_json`, `schemars`, `futures`,
`async-stream`, `futures-timer`, `tracing`, `thiserror`, `uuid` and `base64`.
It starts no threads of its own except one shared timer thread, used when a
graph waits, and needs no particular async runtime.

Everything else comes with a feature: `reqwest` with the Gemini and
OpenAI-compatible clients, `sqlx` with SQL sessions, `rmcp` with MCP, and so
on. [Cargo features](../reference/cargo-features.md) has the full table.

## Next

- [Runner](../runtime/index.md): configuring and calling it.
- [Events and messages](../sessions/events.md): what flows through all of this.
- [ADK compatibility](../reference/compatibility.md): where the design differs
  from ADK's other SDKs.
