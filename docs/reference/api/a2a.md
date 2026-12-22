---
title: adkit::a2a
description: "The Agent2Agent (A2A) protocol (feature a2a), through the official a2a-rs SDK."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::a2a`

<div class="requires" markdown><span>Feature `a2a`</span></div>

The Agent2Agent (A2A) protocol (feature `a2a`), through the official
[`a2a-rs`](https://github.com/a2aproject/a2a-rs) SDK.

- [`A2aServer`](#A2aServer) serves an agent: JSON-RPC and HTTP+JSON bindings and the
  agent card, as an `axum` router. [`A2aExecutor`](#A2aExecutor) is the piece that runs
  the agent, for custom servers.
- [`RemoteA2aAgent`](#RemoteA2aAgent) is an agent that calls an agent served over A2A,
  usable anywhere an agent is: as a root agent, a sub-agent to transfer to,
  or a graph node.

Content crosses the protocol as A2A parts: text, files, and data parts
for function calls and responses tagged with ADK's metadata
(`adk_type`, `adk_is_long_running`), so agents built with ADK in other
languages exchange the same information. A2A protocol version 1.0.

The SDK's types are re-exported as `types`.

**Guides:** [Agent2Agent](../../integrations/a2a.md)

**Uses types from:** [`agent`](agent.md), [`runner`](runner.md), [`error`](error.md)

| Structs | |
|---|---|
| [`A2aExecutor`](#A2aExecutor) | Runs an adkit [`Runner`](runner.md#Runner) for each A2A request: an A2A `AgentExecutor` for the official `a2a-rs` server. |
| [`A2aServer`](#A2aServer) | An HTTP service exposing an agent over A2A, as an `axum` router. |
| [`RemoteA2aAgent`](#RemoteA2aAgent) | An agent that forwards the conversation to an agent served over the Agent2Agent (A2A) protocol, such as one served with [`A2aServer`](#A2aServer) or by ADK in another language. |
| [`RemoteA2aAgentBuilder`](#RemoteA2aAgentBuilder) | Builder for [`RemoteA2aAgent`](#RemoteA2aAgent). |

| Functions | |
|---|---|
| [`agent_card`](#agent_card) | An agent card for `agent` served at `base_url` by [`A2aServer`](#A2aServer): its name and description, one skill describing it, text in and out, streaming, and the JSON-RPC (`{base_url}/jsonrpc`) and HTTP+JSON (`{base_url}/rest`) interfaces. |

| Re-exports | |
|---|---|
| `types` | From the `a2a` crate. |

## `A2aExecutor` { #A2aExecutor }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> A2aExecutor { /* private fields */ }</code></pre>

Runs an adkit [`Runner`](runner.md#Runner) for each A2A request: an A2A
`AgentExecutor` for the official `a2a-rs`
server.

Each A2A context is one session: the session id is the context id and
the user id is the authenticated caller's name, or `A2A_USER_{context id}`.
For every complete event with content the executor sends an artifact
update with the event's parts; streamed fragments are sent as chunks of
one artifact. The task then ends:

- `input-required` when an event had a long-running function call (for
  example a graph workflow's request for input), with those calls as the
  status message. The client answers with a function response, or text,
  in the same context.
- `failed` when the run failed or the model reported an error. Model
  errors are described; other failures say only "agent run failed", and
  the details go to the `tracing` log.
- `completed` otherwise.

Parts and metadata use ADK's conventions (`adk_type` on data parts,
`adk_author`, `adk_invocation_id`, ...), so ADK clients in other languages
can read the results.

**Methods**{ .api-part }

### `new` { #A2aExecutor.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(runner: <a href="../runner/#Runner">Runner</a>) -&gt; <b>Self</b></code></pre>

An executor running `runner`'s agent, without model streaming.

### `streaming` { #A2aExecutor.streaming }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> streaming(<b>self</b>, mode: <a href="../agent/#StreamingMode">StreamingMode</a>) -&gt; <b>Self</b></code></pre>

Sets the model streaming mode. With [`StreamingMode::Sse`](agent.md#StreamingMode.Sse), streaming
A2A clients receive text as it is generated.

**Implements:** `AgentExecutor`, `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/a2a/struct.A2aExecutor.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/a2a/server.rs){ .api-meta }

## `A2aServer` { #A2aServer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> A2aServer { /* private fields */ }</code></pre>

An HTTP service exposing an agent over A2A, as an `axum` router.

Serves the JSON-RPC binding under `/jsonrpc`, the HTTP+JSON binding under
`/rest`, and the agent card at `/.well-known/agent-card.json`. Tasks are
kept in memory. For other task stores, authentication or routes, build
the router from the `a2a-server` crate with an [`A2aExecutor`](#A2aExecutor).

```rust
use adkit::a2a::A2aServer;
use adkit::prelude::*;

let agent = LlmAgent::builder("helper")
    .model(Gemini::from_env("gemini-3.8-flash")?)
    .build()?;
let runner = Runner::builder("helper_app", agent).build()?;
let app = A2aServer::new(runner, "http://localhost:8080").router();
let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await.unwrap();
axum::serve(listener, app).await.unwrap();
```

**Methods**{ .api-part }

### `new` { #A2aServer.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(runner: <a href="../runner/#Runner">Runner</a>, base_url: &amp;str) -&gt; <b>Self</b></code></pre>

A server for `runner`'s agent, reachable at `base_url`, with the card
from [`agent_card`](#agent_card).

### `card` { #A2aServer.card }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> card(<b>self</b>, card: AgentCard) -&gt; <b>Self</b></code></pre>

Replaces the agent card.

### `streaming` { #A2aServer.streaming }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> streaming(<b>self</b>, mode: <a href="../agent/#StreamingMode">StreamingMode</a>) -&gt; <b>Self</b></code></pre>

Sets the model streaming mode; see [`A2aExecutor::streaming`](#A2aExecutor.streaming).

### `agent_card` { #A2aServer.agent_card }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent_card(&amp;<b>self</b>) -&gt; &amp;AgentCard</code></pre>

The agent card.

### `router` { #A2aServer.router }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> router(<b>self</b>) -&gt; Router</code></pre>

The routes.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/a2a/struct.A2aServer.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/a2a/server.rs){ .api-meta }

## `RemoteA2aAgent` { #RemoteA2aAgent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> RemoteA2aAgent { /* private fields */ }</code></pre>

An agent that forwards the conversation to an agent served over the
Agent2Agent (A2A) protocol, such as one served with
[`A2aServer`](#A2aServer) or by ADK in another language.

Each turn it sends what happened since its last reply (the user's
messages, and other agents' messages as quoted context) as one A2A
message, in the A2A context of its previous replies, so the remote agent
keeps one conversation per session. The remote agent's messages,
artifacts and status messages come back as events authored by this agent,
with the A2A task and context ids in their custom metadata (`a2a:task_id`,
`a2a:context_id`).

Text the remote agent sends in a `submitted` or `working` status update
is marked as a thought, as ADK does: it reports progress, and the answer
follows as an artifact.

When the remote task needs input, its open function calls become
long-running calls; the user's next message (a function response or text)
continues the same remote task. A failed remote task becomes an event with
error code `A2A_TASK_FAILED`.

Responses stream when the invocation's [`StreamingMode`](agent.md#StreamingMode) is
[`Sse`](agent.md#StreamingMode.Sse) and the agent card allows it.

```rust
use adkit::a2a::RemoteA2aAgent;
use adkit::prelude::*;

let helper = RemoteA2aAgent::builder("helper")
    .description("Answers questions about our products.")
    .agent_card_url("http://localhost:8080")
    .build()?;
let runner = Runner::builder("app", helper).build()?;
println!("{}", runner.ask("user", "session", "What do you sell?").await?);
```

**Methods**{ .api-part }

### `builder` { #RemoteA2aAgent.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(name: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#RemoteA2aAgentBuilder">RemoteA2aAgentBuilder</a></code></pre>

Starts building a remote agent named `name`.

**Implements:** [`Agent`](agent.md#Agent), `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/a2a/struct.RemoteA2aAgent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/a2a/remote.rs){ .api-meta }

## `RemoteA2aAgentBuilder` { #RemoteA2aAgentBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> RemoteA2aAgentBuilder { /* private fields */ }</code></pre>

Builder for [`RemoteA2aAgent`](#RemoteA2aAgent).

**Methods**{ .api-part }

### `description` { #RemoteA2aAgentBuilder.description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Describes the agent (used by other agents deciding whom to transfer
to).

### `agent_card_url` { #RemoteA2aAgentBuilder.agent_card_url }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent_card_url(<b>self</b>, base_url: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Fetches the agent card from `base_url`'s
`/.well-known/agent-card.json` on first use.

### `agent_card` { #RemoteA2aAgentBuilder.agent_card }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent_card(<b>self</b>, card: AgentCard) -&gt; <b>Self</b></code></pre>

Uses this agent card.

### `build` { #RemoteA2aAgentBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#RemoteA2aAgent">RemoteA2aAgent</a>&gt;</code></pre>

Builds the agent. Fails if the name is not a valid agent name or no
agent card source was set.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/a2a/struct.RemoteA2aAgentBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/a2a/remote.rs){ .api-meta }

## `agent_card` { #agent_card }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent_card(agent: &amp;<b>dyn</b> <a href="../agent/#Agent">Agent</a>, base_url: &amp;str) -&gt; AgentCard</code></pre>

An agent card for `agent` served at `base_url` by [`A2aServer`](#A2aServer): its name
and description, one skill describing it, text in and out, streaming, and
the JSON-RPC (`{base_url}/jsonrpc`) and HTTP+JSON (`{base_url}/rest`)
interfaces.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/a2a/fn.agent_card.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/a2a/server.rs){ .api-meta }
