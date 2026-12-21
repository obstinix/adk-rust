# Agent2Agent (A2A)

<div class="requires" markdown><span>Feature `a2a`</span><span>A2A protocol 1.0</span></div>

The [Agent2Agent protocol](https://a2a-protocol.org) lets agents call each
other across processes, machines and languages. adkit serves agents over A2A
and calls agents served by others, through the official `a2a-rs` SDK.

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["a2a"] }
axum = "0.8"
```

## Serve an agent

```rust
--8<-- "tests/snippets/a2a.rs:serve"
```

`A2aServer` exposes:

| Path | Binding |
|---|---|
| `/.well-known/agent-card.json` | the agent card, built from the agent's name and description |
| `/jsonrpc` | JSON-RPC |
| `/rest` | HTTP+JSON |

It keeps one session per A2A context. Each complete event is sent as an
artifact, streaming fragments as chunks, and a task with an open
long-running call (such as a graph's [request for input](../graphs/human-input.md))
ends `input-required`, so the client can answer it.

For a custom server, `A2aExecutor` is the part that runs the agent.

## Call a remote agent

```rust
--8<-- "tests/snippets/a2a.rs:consume"
```

`RemoteA2aAgent` reads the agent card, sends what happened since its last
reply, and continues `input-required` tasks. It works anywhere an agent does:
as a root agent, a transfer target, an `AgentTool`, or a graph node.

## Interoperability with ADK

Content crosses the protocol as A2A parts: text, files, and data parts for
function calls and responses, tagged with ADK's metadata (`adk_type`,
`adk_is_long_running`), so agents built with ADK in other languages exchange
the same information. CI runs an ADK Python client against an adkit server
and an adkit client against an ADK Python server.

## Not supported yet

Push notifications and authentication helpers. Put authentication in front
of the router as axum middleware.
