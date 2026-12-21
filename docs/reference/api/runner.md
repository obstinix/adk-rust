---
title: adkit::runner
description: "Runner: runs an agent against a session."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::runner`

[`Runner`](#Runner): runs an agent against a session.

The runner is where an application meets its agents. It owns the root
agent and the services (sessions, artifacts, memory), runs the
[plugins](plugin.md), and is the only part that writes to a session.

[`Runner::ask`](#Runner.ask) returns the reply's text. [`Runner::run`](#Runner.run) returns the
turn's events as a stream; read it to the end, because work that follows
the last event ([`Plugin::after_run`](plugin.md#Plugin.after_run) and
[compaction](compaction.md)) happens when the stream finishes.
Dropping it earlier cancels the turn.

**Guides:** [Runner](../../runtime/index.md), [Streaming and cancellation](../../runtime/streaming.md)

**Uses types from:** [`agent`](agent.md), [`session`](session.md), [`types`](types.md), [`artifact`](artifact.md), [`memory`](memory.md), [`compaction`](compaction.md), [`plugin`](plugin.md), [`platform`](platform.md), [`error`](error.md)

**Used by:** [`a2a`](a2a.md)

| Structs | |
|---|---|
| [`Runner`](#Runner) | Runs an agent for one user turn at a time and keeps the session up to date. |
| [`RunnerBuilder`](#RunnerBuilder) | Builds a [`Runner`](#Runner). |

| Enums | |
|---|---|
| [`BusySession`](#BusySession) | What [`Runner::run`](#Runner.run) does when a turn is still running in the session. |

## `Runner` { #Runner }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> Runner { /* private fields */ }</code></pre>

Runs an agent for one user turn at a time and keeps the session up to
date.

For each call to [`run`](#Runner.run) the runner loads (or creates) the
session, stores the user's message, picks the agent to answer (the root,
or the agent that took over through a transfer in an earlier turn and can
still transfer back up the tree), runs it, and stores every
complete event the agent produces **before** asking the agent for the
next one. Partial (streaming) events are passed through without being
stored. Every event is also yielded to the caller.

```rust
use adkit::agent::LlmAgent;
use adkit::runner::Runner;
use adkit::testing::MockModel;

let agent = LlmAgent::builder("assistant")
    .model(MockModel::new("mock").reply_text("Hello!"))
    .build()?;
let runner = Runner::builder("my_app", agent).build()?;
let reply = runner.ask("user-1", "session-1", "Hi").await?;
assert_eq!(reply, "Hello!");
```

A session has one turn at a time; see [`BusySession`](#BusySession) for what happens to
a second one.

**Methods**{ .api-part }

### `builder` { #Runner.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(app_name: <b>impl</b> Into&lt;String&gt;, agent: <b>impl</b> <a href="../agent/#Agent">Agent</a>) -&gt; <a href="#RunnerBuilder">RunnerBuilder</a></code></pre>

A builder for a runner of `agent` in application `app_name`. Uses an
[`InMemorySessionService`](session.md#InMemorySessionService) unless another is set.

### `builder_shared` { #Runner.builder_shared }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder_shared(app_name: <b>impl</b> Into&lt;String&gt;, agent: Arc&lt;<b>dyn</b> <a href="../agent/#Agent">Agent</a>&gt;) -&gt; <a href="#RunnerBuilder">RunnerBuilder</a></code></pre>

Like [`builder`](#Runner.builder) for an agent that is already shared.

### `app_name` { #Runner.app_name }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> app_name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The application name.

### `agent` { #Runner.agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent(&amp;<b>self</b>) -&gt; &amp;Arc&lt;<b>dyn</b> <a href="../agent/#Agent">Agent</a>&gt;</code></pre>

The root agent.

### `artifact_service` { #Runner.artifact_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> artifact_service(&amp;<b>self</b>) -&gt; Option&lt;&amp;Arc&lt;<b>dyn</b> <a href="../artifact/#ArtifactService">ArtifactService</a>&gt;&gt;</code></pre>

The artifact service, if configured.

### `memory_service` { #Runner.memory_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> memory_service(&amp;<b>self</b>) -&gt; Option&lt;&amp;Arc&lt;<b>dyn</b> <a href="../memory/#MemoryService">MemoryService</a>&gt;&gt;</code></pre>

The memory service, if configured. Call
[`MemoryService::add_session_to_memory`](memory.md#MemoryService.add_session_to_memory) on it to turn a finished
session into memory.

### `session_service` { #Runner.session_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> session_service(&amp;<b>self</b>) -&gt; &amp;Arc&lt;<b>dyn</b> <a href="../session/#SessionService">SessionService</a>&gt;</code></pre>

The session service in use.

### `run` { #Runner.run }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> run(
    &amp;<b>self</b>,
    user_id: <b>impl</b> Into&lt;String&gt;,
    session_id: <b>impl</b> Into&lt;String&gt;,
    message: <a href="../types/#Content">Content</a>,
) -&gt; <a href="../agent/#EventStream">EventStream</a></code></pre>

Runs one turn with default settings. See
[`run_with_config`](#Runner.run_with_config).

### `run_with_config` { #Runner.run_with_config }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> run_with_config(
    &amp;<b>self</b>,
    user_id: <b>impl</b> Into&lt;String&gt;,
    session_id: <b>impl</b> Into&lt;String&gt;,
    message: <a href="../types/#Content">Content</a>,
    config: <a href="../agent/#RunConfig">RunConfig</a>,
) -&gt; <a href="../agent/#EventStream">EventStream</a></code></pre>

Runs one turn: stores `message` as the user's event, runs the root
agent and yields its events. The message's role is set to user.

If the session does not exist it is created, unless automatic
creation was turned off, in which case the stream fails with
[`Error::SessionNotFound`](error.md#Error.SessionNotFound). Dropping the stream cancels the turn;
events already yielded stay stored.

### `ask` { #Runner.ask }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> ask(
    &amp;<b>self</b>,
    user_id: <b>impl</b> Into&lt;String&gt;,
    session_id: <b>impl</b> Into&lt;String&gt;,
    text: <b>impl</b> Into&lt;String&gt;,
) -&gt; <a href="../error/#Result">Result</a>&lt;String&gt;</code></pre>

Runs one turn with a text message and returns the text of the last
final response from an agent.

Fails with [`Error::ModelError`](error.md#Error.ModelError) if that response is a model error
(for example, a safety block), with [`Error::InputRequired`](error.md#Error.InputRequired) if an
agent waits for the user instead of replying, and with
[`Error::InvalidResponse`](error.md#Error.InvalidResponse) if no agent produced a final response.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/runner/struct.Runner.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/runner.rs){ .api-meta }

## `RunnerBuilder` { #RunnerBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> RunnerBuilder { /* private fields */ }</code></pre>

Builds a [`Runner`](#Runner).

**Methods**{ .api-part }

### `session_service` { #RunnerBuilder.session_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> session_service(<b>self</b>, service: <b>impl</b> <a href="../session/#SessionService">SessionService</a>) -&gt; <b>Self</b></code></pre>

Stores sessions in `service`.

### `shared_session_service` { #RunnerBuilder.shared_session_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_session_service(<b>self</b>, service: Arc&lt;<b>dyn</b> <a href="../session/#SessionService">SessionService</a>&gt;) -&gt; <b>Self</b></code></pre>

Stores sessions in a shared `service`.

### `platform` { #RunnerBuilder.platform }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> platform(<b>self</b>, platform: <a href="../platform/#Platform">Platform</a>) -&gt; <b>Self</b></code></pre>

Takes invocation ids, event ids and timestamps from `platform`.

### `plugin` { #RunnerBuilder.plugin }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> plugin(<b>self</b>, plugin: <b>impl</b> <a href="../plugin/#Plugin">Plugin</a>) -&gt; <b>Self</b></code></pre>

Adds a plugin. Plugins apply to every agent the runner runs, in the
order added; see [`plugin`](plugin.md).

### `shared_plugin` { #RunnerBuilder.shared_plugin }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_plugin(<b>self</b>, plugin: Arc&lt;<b>dyn</b> <a href="../plugin/#Plugin">Plugin</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a plugin that is already shared.

### `artifact_service` { #RunnerBuilder.artifact_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> artifact_service(<b>self</b>, service: <b>impl</b> <a href="../artifact/#ArtifactService">ArtifactService</a>) -&gt; <b>Self</b></code></pre>

Stores artifacts in `service`, making them available to agents, tools
and callbacks.

### `shared_artifact_service` { #RunnerBuilder.shared_artifact_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_artifact_service(<b>self</b>, service: Arc&lt;<b>dyn</b> <a href="../artifact/#ArtifactService">ArtifactService</a>&gt;) -&gt; <b>Self</b></code></pre>

Stores artifacts in a shared `service`.

### `memory_service` { #RunnerBuilder.memory_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> memory_service(<b>self</b>, service: <b>impl</b> <a href="../memory/#MemoryService">MemoryService</a>) -&gt; <b>Self</b></code></pre>

Searches memory in `service`.

### `shared_memory_service` { #RunnerBuilder.shared_memory_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_memory_service(<b>self</b>, service: Arc&lt;<b>dyn</b> <a href="../memory/#MemoryService">MemoryService</a>&gt;) -&gt; <b>Self</b></code></pre>

Searches memory in a shared `service`.

### `compaction` { #RunnerBuilder.compaction }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> compaction(<b>self</b>, config: <a href="../compaction/#CompactionConfig">CompactionConfig</a>) -&gt; <b>Self</b></code></pre>

Compacts long sessions after each invocation (see
[`compaction`](compaction.md)).

### `auto_create_session` { #RunnerBuilder.auto_create_session }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> auto_create_session(<b>self</b>, enabled: bool) -&gt; <b>Self</b></code></pre>

Whether [`Runner::run`](#Runner.run) creates missing sessions (default: yes).

### `busy_session` { #RunnerBuilder.busy_session }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> busy_session(<b>self</b>, policy: <a href="#BusySession">BusySession</a>) -&gt; <b>Self</b></code></pre>

What happens to a turn that starts while another one is running in
its session (default: it fails).

### `build` { #RunnerBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#Runner">Runner</a>&gt;</code></pre>

Builds the runner. Fails if `app_name` is empty or two agents in the
tree share a name.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/runner/struct.RunnerBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/runner.rs){ .api-meta }

## `BusySession` { #BusySession }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> BusySession {
    Reject,
    Wait,
}</code></pre>

What [`Runner::run`](#Runner.run) does when a turn is still running in the session.

Two turns at once would each miss what the other adds to the history and
overwrite its state. The runner and its clones know of each other's
turns; separate runners, or processes, on the same storage do not.

**Variants**{ .api-part }

<span id="BusySession.Reject"></span>`Reject`
:   Fail with [`Error::SessionBusy`](error.md#Error.SessionBusy) and store nothing.

<span id="BusySession.Wait"></span>`Wait`
:   Wait for the turns before it, in order. A turn that is neither
    finished nor dropped keeps the others waiting, so do not hold on to an
    event stream while you wait for another turn of the same session.

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `Eq`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/runner/enum.BusySession.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/runner.rs){ .api-meta }
