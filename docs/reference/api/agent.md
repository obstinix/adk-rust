---
title: adkit::agent
description: "Agents: the Agent trait, LlmAgent, the workflow agents SequentialAgent, ParallelAgent and LoopAgent, and the closure-based FnAgent."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::agent`

Agents: the [`Agent`](#Agent) trait, [`LlmAgent`](#LlmAgent), the workflow agents
[`SequentialAgent`](#SequentialAgent), [`ParallelAgent`](#ParallelAgent) and [`LoopAgent`](#LoopAgent), and the
closure-based [`FnAgent`](#FnAgent).

An agent produces a stream of [`Event`](session.md#Event)s. The
[`Runner`](runner.md#Runner) drives that stream and stores each
complete event in the session before polling for the next one, so an agent
always sees its earlier events (for example, tool results) in history.
Run agents through a runner rather than calling [`Agent::run`](#Agent.run) directly.

**Guides:** [Agents](../../agents/index.md), [LLM agents](../../agents/llm-agents.md), [Callbacks](../../agents/callbacks.md), [Workflow agents](../../agents/workflow-agents.md), [Custom agents](../../agents/custom-agents.md)

**Uses types from:** [`session`](session.md), [`types`](types.md), [`tool`](tool.md), [`model`](model.md), [`artifact`](artifact.md), [`memory`](memory.md), [`platform`](platform.md), [`error`](error.md)

**Used by:** [`runner`](runner.md), [`tool`](tool.md), [`graph`](graph.md), [`plugin`](plugin.md), [`a2a`](a2a.md), [`evaluation`](evaluation.md)

| Traits | |
|---|---|
| [`Agent`](#Agent) | Something that takes part in a conversation by producing events. |

| Structs | |
|---|---|
| [`CallbackContext`](#CallbackContext) | The context passed to tools and callbacks. |
| [`FnAgent`](#FnAgent) | An agent whose behavior is a closure returning an event stream. |
| [`InvocationContext`](#InvocationContext) | Everything an agent needs while it runs: the session, the current agent, the invocation id and settings. |
| [`LlmAgent`](#LlmAgent) | An agent that answers with a language model and can call tools. |
| [`LlmAgentBuilder`](#LlmAgentBuilder) | Builds an [`LlmAgent`](#LlmAgent). |
| [`LoopAgent`](#LoopAgent) | Runs its sub-agents in order, repeatedly. |
| [`LoopAgentBuilder`](#LoopAgentBuilder) | Builds a [`LoopAgent`](#LoopAgent). Sub-agents run in the order added. |
| [`ParallelAgent`](#ParallelAgent) | Runs its sub-agents concurrently, each on its own branch. |
| [`ParallelAgentBuilder`](#ParallelAgentBuilder) | Builds a [`ParallelAgent`](#ParallelAgent). |
| [`RunConfig`](#RunConfig) | Settings for one [`Runner`](runner.md#Runner) invocation. |
| [`SequentialAgent`](#SequentialAgent) | Runs its sub-agents one after another, in order, within the same invocation. |
| [`SequentialAgentBuilder`](#SequentialAgentBuilder) | Builds a [`SequentialAgent`](#SequentialAgent). Sub-agents run in the order added. |
| [`ToolCall`](#ToolCall) | A function call about to be executed, as seen by tool callbacks. |
| [`TransferPolicy`](#TransferPolicy) | Where an agent that can transfer control may send it, besides its own sub-agents. |

| Enums | |
|---|---|
| [`BeforeModel`](#BeforeModel) | What a before-model callback decided. |
| [`BeforeTool`](#BeforeTool) | What a before-tool callback decided. |
| [`IncludeContents`](#IncludeContents) | Which session events an LLM agent sends to the model. |
| [`StreamingMode`](#StreamingMode) | How model responses are delivered during a run. |

| Type aliases | |
|---|---|
| [`EventStream`](#EventStream) | The stream of events an agent produces. Dropping it cancels the agent. |
| [`ToolContext`](#ToolContext) | The context passed to tools. Same type as [`CallbackContext`](#CallbackContext). |

## `Agent` { #Agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Agent: Send + Sync + 'static</code></pre>

Something that takes part in a conversation by producing events.

The trait is object safe; agents are held as `Arc<dyn Agent>`.

**Required methods**{ .api-part }

### `name` { #Agent.name }

<pre class="api-sig" tabindex="0"><code><b>fn</b> name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

Unique name within the agent tree.

### `run` { #Agent.run }

<pre class="api-sig" tabindex="0"><code><b>fn</b> run(&amp;<b>self</b>, ctx: <a href="#InvocationContext">InvocationContext</a>) -&gt; <a href="#EventStream">EventStream</a></code></pre>

Runs the agent. Events without an author are attributed to the agent.

**Provided methods**{ .api-part }

### `description` { #Agent.description }

<pre class="api-sig" tabindex="0"><code><b>fn</b> description(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

What the agent does. Other agents read this when delegating.

### `sub_agents` { #Agent.sub_agents }

<pre class="api-sig" tabindex="0"><code><b>fn</b> sub_agents(&amp;<b>self</b>) -&gt; &amp;[Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;]</code></pre>

Child agents.

### `transfer_policy` { #Agent.transfer_policy }

<pre class="api-sig" tabindex="0"><code><b>fn</b> transfer_policy(&amp;<b>self</b>) -&gt; Option&lt;<a href="#TransferPolicy">TransferPolicy</a>&gt;</code></pre>

How this agent takes part in LLM-driven transfers between agents.

`None` (the default) means the agent cannot transfer control itself,
which is the case for workflow and custom agents; they can still be
transferred *to*. [`LlmAgent`](#LlmAgent) returns its policy.

### `resumes_sub_agents` { #Agent.resumes_sub_agents }

<pre class="api-sig" tabindex="0"><code><b>fn</b> resumes_sub_agents(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the agent can continue from one of its sub-agents (default:
no).

When the user answers a function call that a sub-agent made in an
earlier turn, the runner runs the sub-agent, or this agent if it
returns `true`. [`InvocationContext::resumes`](#InvocationContext.resumes) then tells which
sub-agent to start from.

**Implemented by:** [`FnAgent`](#FnAgent), [`LlmAgent`](#LlmAgent), [`LoopAgent`](#LoopAgent), [`ParallelAgent`](#ParallelAgent), [`RemoteA2aAgent`](a2a.md#RemoteA2aAgent), [`SequentialAgent`](#SequentialAgent), [`Workflow`](graph.md#Workflow)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/trait.Agent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/mod.rs){ .api-meta }

## `CallbackContext` { #CallbackContext }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> CallbackContext { /* private fields */ }</code></pre>

The context passed to tools and callbacks.

Reads see the session state plus changes made earlier through this
context. Writes ([`set_state`](#CallbackContext.set_state), [`actions`](#CallbackContext.actions))
are recorded in an [`EventActions`](session.md#EventActions) that the agent attaches to the event
it emits next (for a tool, the function response event), so they are
applied and persisted together with that event.

One context type serves tools and every callback, as in ADK Go 2.x.
Cloning shares the recorded actions.

```rust
use adkit::tool::{FunctionTool, ToolContext};

let visits = FunctionTool::new(
    "count_visit",
    "Counts a visit.",
    |_: serde_json::Value, ctx: ToolContext| async move {
        let visits = ctx.state("user:visits").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
        ctx.set_state("user:visits", visits);
        Ok(visits)
    },
)?;
```

**Methods**{ .api-part }

### `invocation` { #CallbackContext.invocation }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> invocation(&amp;<b>self</b>) -&gt; &amp;<a href="#InvocationContext">InvocationContext</a></code></pre>

The invocation this context belongs to.

### `agent_name` { #CallbackContext.agent_name }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent_name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

Name of the agent currently running.

### `function_call_id` { #CallbackContext.function_call_id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> function_call_id(&amp;<b>self</b>) -&gt; Option&lt;&amp;str&gt;</code></pre>

Id of the function call being executed (tools only).

### `tool_confirmation` { #CallbackContext.tool_confirmation }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_confirmation(&amp;<b>self</b>) -&gt; Option&lt;&amp;<a href="../tool/#ToolConfirmation">ToolConfirmation</a>&gt;</code></pre>

The user's answer, when this call runs again after a request for
confirmation (tools only).

### `request_confirmation` { #CallbackContext.request_confirmation }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> request_confirmation(&amp;<b>self</b>, request: <a href="../tool/#ToolConfirmation">ToolConfirmation</a>) -&gt; <a href="../error/#Result">Result</a>&lt;()&gt;</code></pre>

Asks the user to confirm this tool call, from inside the tool. The
turn ends; if the user agrees, the tool runs again with
[`tool_confirmation`](#CallbackContext.tool_confirmation) set. What this run of
the tool returns stands in until then.

Use it when the decision needs work, such as a price lookup.
Otherwise [`FunctionTool::require_confirmation`](tool.md#FunctionTool.require_confirmation) and
[`require_confirmation_if`](tool.md#FunctionTool.require_confirmation_if) are simpler.

Fails with [`Error::InvalidArgument`](error.md#Error.InvalidArgument) outside a tool call.

### `state` { #CallbackContext.state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> state(&amp;<b>self</b>, key: &amp;str) -&gt; Option&lt;Value&gt;</code></pre>

A state value: a change recorded through this context if any,
otherwise the session's value.

### `set_state` { #CallbackContext.set_state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> set_state(&amp;<b>self</b>, key: <b>impl</b> Into&lt;String&gt;, value: <b>impl</b> Into&lt;Value&gt;)</code></pre>

Records a state change. Use `app:`, `user:` or `temp:` prefixes for
other scopes (see [`session`](session.md)).

### `actions` { #CallbackContext.actions }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> actions&lt;R&gt;(&amp;<b>self</b>, f: <b>impl</b> FnOnce(&amp;<b>mut</b> <a href="../session/#EventActions">EventActions</a>) -&gt; R) -&gt; R</code></pre>

Runs `f` with mutable access to the recorded actions, e.g. to set
`skip_summarization` or `escalate`.

### `save_artifact` { #CallbackContext.save_artifact }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> save_artifact(&amp;<b>self</b>, filename: <b>impl</b> Into&lt;String&gt;, artifact: <a href="../types/#Part">Part</a>) -&gt; <a href="../error/#Result">Result</a>&lt;i64&gt;</code></pre>

Saves `artifact` under `filename` in the current session (or for the
user, if the name starts with `user:`), records the new version in the
actions, and returns it.

Fails with [`Error::Configuration`](error.md#Error.Configuration) if the runner has no artifact
service.

### `load_artifact` { #CallbackContext.load_artifact }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> load_artifact(&amp;<b>self</b>, filename: &amp;str, version: Option&lt;i64&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Part">Part</a>&gt;&gt;</code></pre>

Loads an artifact visible to the current session: the given version,
or the latest.

### `list_artifacts` { #CallbackContext.list_artifacts }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> list_artifacts(&amp;<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;Vec&lt;String&gt;&gt;</code></pre>

Names of the artifacts visible to the current session.

### `search_memory` { #CallbackContext.search_memory }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> search_memory(&amp;<b>self</b>, query: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;Vec&lt;<a href="../memory/#MemoryEntry">MemoryEntry</a>&gt;&gt;</code></pre>

Searches the user's memory.

Fails with [`Error::Configuration`](error.md#Error.Configuration) if the runner has no memory
service.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.CallbackContext.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/context.rs){ .api-meta }

## `FnAgent` { #FnAgent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> FnAgent { /* private fields */ }</code></pre>

An agent whose behavior is a closure returning an event stream.

Use it for deterministic steps in a workflow (validation, formatting,
calling an API) without implementing [`Agent`](#Agent) by hand. Create events with
[`InvocationContext::new_event`](#InvocationContext.new_event), which fills in the author, invocation id
and branch; record state changes with
[`Event::with_state`](session.md#Event.with_state).

```rust
use adkit::agent::{Agent, FnAgent, InvocationContext};
use adkit::types::Content;
use futures::stream;

let greeter = FnAgent::new("greeter", |ctx: InvocationContext| {
    let event = ctx
        .new_event()
        .with_content(Content::model("Hello!"))
        .with_state("greeted", true);
    Box::pin(stream::once(async move { Ok(event) }))
})
.unwrap();
assert_eq!(greeter.name(), "greeter");
```

For multi-step bodies, build the stream with an async generator such as
`async_stream::try_stream!`.

**Methods**{ .api-part }

### `new` { #FnAgent.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new&lt;F&gt;(name: <b>impl</b> Into&lt;String&gt;, f: F) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;
<b>where</b>
    F: Fn(<a href="#InvocationContext">InvocationContext</a>) -&gt; <a href="#EventStream">EventStream</a> + Send + Sync + 'static,</code></pre>

An agent named `name` that runs `f`. Fails if the name is invalid.

### `with_description` { #FnAgent.with_description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the description.

**Implements:** [`Agent`](#Agent), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.FnAgent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/custom.rs){ .api-meta }

## `InvocationContext` { #InvocationContext }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> InvocationContext { /* private fields */ }</code></pre>

Everything an agent needs while it runs: the session, the current agent,
the invocation id and settings.

An invocation is one user turn: it starts with a user message and ends
when the root agent's event stream ends. Cloning is cheap.

**Methods**{ .api-part }

### `with_agent` { #InvocationContext.with_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_agent(&amp;<b>self</b>, agent: Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

A context for running `agent` within the same invocation.

### `resumes` { #InvocationContext.resumes }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> resumes(&amp;<b>self</b>, agent: &amp;Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;) -&gt; bool</code></pre>

Whether the user has just answered a function call made by `agent` or
an agent below it. Agents that
[resume their sub-agents](#Agent.resumes_sub_agents) start there.

### `with_branch` { #InvocationContext.with_branch }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_branch(&amp;<b>self</b>, branch: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A context whose events are recorded on `branch`.

### `invocation_id` { #InvocationContext.invocation_id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> invocation_id(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

Id of this invocation.

### `agent` { #InvocationContext.agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent(&amp;<b>self</b>) -&gt; &amp;Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;</code></pre>

The agent currently running.

### `agent_name` { #InvocationContext.agent_name }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent_name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

Name of the agent currently running.

### `root_agent` { #InvocationContext.root_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> root_agent(&amp;<b>self</b>) -&gt; &amp;Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;</code></pre>

The root of the agent tree being run.

### `find_agent` { #InvocationContext.find_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> find_agent(&amp;<b>self</b>, name: &amp;str) -&gt; Option&lt;Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;&gt;</code></pre>

Finds an agent by name anywhere in the agent tree.

### `branch` { #InvocationContext.branch }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> branch(&amp;<b>self</b>) -&gt; Option&lt;&amp;str&gt;</code></pre>

The branch events are recorded on, if any.

### `user_content` { #InvocationContext.user_content }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> user_content(&amp;<b>self</b>) -&gt; Option&lt;&amp;<a href="../types/#Content">Content</a>&gt;</code></pre>

The user message that started this invocation.

### `run_config` { #InvocationContext.run_config }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> run_config(&amp;<b>self</b>) -&gt; &amp;<a href="#RunConfig">RunConfig</a></code></pre>

Settings for this invocation.

### `platform` { #InvocationContext.platform }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> platform(&amp;<b>self</b>) -&gt; &amp;<a href="../platform/#Platform">Platform</a></code></pre>

The clock and id source.

### `with_session` { #InvocationContext.with_session }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_session&lt;R&gt;(&amp;<b>self</b>, f: <b>impl</b> FnOnce(&amp;<a href="../session/#Session">Session</a>) -&gt; R) -&gt; R</code></pre>

Runs `f` with read access to the current session (state and events).
Do not block inside `f`.

### `state` { #InvocationContext.state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> state(&amp;<b>self</b>, key: &amp;str) -&gt; Option&lt;Value&gt;</code></pre>

A state value, including `app:`, `user:` and in-invocation `temp:` keys.

### `app_name` { #InvocationContext.app_name }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> app_name(&amp;<b>self</b>) -&gt; String</code></pre>

Application name of the session.

### `user_id` { #InvocationContext.user_id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> user_id(&amp;<b>self</b>) -&gt; String</code></pre>

User id of the session.

### `session_id` { #InvocationContext.session_id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> session_id(&amp;<b>self</b>) -&gt; String</code></pre>

Id of the session.

### `new_event` { #InvocationContext.new_event }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new_event(&amp;<b>self</b>) -&gt; <a href="../session/#Event">Event</a></code></pre>

A new event authored by the current agent, on the current branch.

### `done` { #InvocationContext.done }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> done(&amp;<b>self</b>) -&gt; <b>impl</b> Future&lt;Output = ()&gt; + Send + 'static</code></pre>

Resolves when the invocation stops: it finished, failed, or its event
stream was dropped. Long-running tools and background tasks they
spawn can await this to stop early (like Go's `ctx.Done()`).
Work running directly inside the event stream is cancelled by the drop
itself and does not need it.

### `is_done` { #InvocationContext.is_done }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_done(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the invocation has stopped (see [`done`](#InvocationContext.done)).

### `artifact_service` { #InvocationContext.artifact_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> artifact_service(&amp;<b>self</b>) -&gt; Option&lt;&amp;Arc&lt;<b>dyn</b> <a href="../artifact/#ArtifactService">ArtifactService</a>&gt;&gt;</code></pre>

The runner's artifact service, if one was configured.

### `memory_service` { #InvocationContext.memory_service }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> memory_service(&amp;<b>self</b>) -&gt; Option&lt;&amp;Arc&lt;<b>dyn</b> <a href="../memory/#MemoryService">MemoryService</a>&gt;&gt;</code></pre>

The runner's memory service, if one was configured.

### `end_invocation` { #InvocationContext.end_invocation }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> end_invocation(&amp;<b>self</b>)</code></pre>

Ends the invocation: agents stop at their next check.

### `is_ended` { #InvocationContext.is_ended }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_ended(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether [`end_invocation`](#InvocationContext.end_invocation) was called.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.InvocationContext.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/context.rs){ .api-meta }

## `LlmAgent` { #LlmAgent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LlmAgent { /* private fields */ }</code></pre>

An agent that answers with a language model and can call tools.

Each model call is one *step*: the agent builds a request from its
instruction, the session history and its tools; calls the model; and, if
the model asked for function calls, runs the tools concurrently and
records their results. It repeats until the model gives a final answer.

```rust
use adkit::agent::LlmAgent;
use adkit::testing::MockModel;

let agent = LlmAgent::builder("assistant")
    .model(MockModel::new("mock"))
    .instruction("You are a helpful assistant. The user's name is {user:name?}.")
    .build()
    .unwrap();
```

Instruction templates replace `{key}` with session state values (see
[`LlmAgentBuilder::instruction`](#LlmAgentBuilder.instruction)). Cloning is cheap.

**Methods**{ .api-part }

### `builder` { #LlmAgent.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(name: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#LlmAgentBuilder">LlmAgentBuilder</a></code></pre>

A builder for an agent named `name`.

**Implements:** [`Agent`](#Agent), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.LlmAgent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/llm/mod.rs){ .api-meta }

## `LlmAgentBuilder` { #LlmAgentBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LlmAgentBuilder { /* private fields */ }</code></pre>

Builds an [`LlmAgent`](#LlmAgent).

**Methods**{ .api-part }

### `description` { #LlmAgentBuilder.description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Describes the agent (used when other agents delegate to it).

### `model` { #LlmAgentBuilder.model }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> model(<b>self</b>, model: <b>impl</b> <a href="../model/#Model">Model</a>) -&gt; <b>Self</b></code></pre>

The model the agent uses. Required.

### `shared_model` { #LlmAgentBuilder.shared_model }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_model(<b>self</b>, model: Arc&lt;<b>dyn</b> <a href="../model/#Model">Model</a>&gt;) -&gt; <b>Self</b></code></pre>

The model the agent uses, shared with other agents.

### `instruction` { #LlmAgentBuilder.instruction }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> instruction(<b>self</b>, template: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

The system instruction. `{key}` is replaced with the session state
value of `key` (`{user:key}`, `{app:key}`, `{temp:key}` for other
scopes); `{key?}` becomes empty when the key is missing, while a
missing `{key}` fails the run. Text in braces that is not a valid key
name is left as is.

### `instruction_fn` { #LlmAgentBuilder.instruction_fn }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> instruction_fn&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#InvocationContext">InvocationContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;String&gt;&gt; + Send + 'static,</code></pre>

Computes the system instruction for each model call. The returned text
is used as is, without `{key}` substitution.

### `tool` { #LlmAgentBuilder.tool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool(<b>self</b>, tool: <b>impl</b> <a href="../tool/#Tool">Tool</a>) -&gt; <b>Self</b></code></pre>

Adds a tool.

### `shared_tool` { #LlmAgentBuilder.shared_tool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_tool(<b>self</b>, tool: Arc&lt;<b>dyn</b> <a href="../tool/#Tool">Tool</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a tool shared with other agents.

### `toolset` { #LlmAgentBuilder.toolset }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> toolset(<b>self</b>, toolset: <b>impl</b> <a href="../tool/#Toolset">Toolset</a>) -&gt; <b>Self</b></code></pre>

Adds a toolset: a group of tools resolved before each model call,
such as the tools of an MCP server.

### `shared_toolset` { #LlmAgentBuilder.shared_toolset }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_toolset(<b>self</b>, toolset: Arc&lt;<b>dyn</b> <a href="../tool/#Toolset">Toolset</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a toolset shared with other agents.

### `sub_agent` { #LlmAgentBuilder.sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> sub_agent(<b>self</b>, agent: <b>impl</b> <a href="#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

Adds a sub-agent the model can transfer control to.

An agent with transfer targets (its sub-agents, and its parent and
peers when the parent is an LLM agent) gets a `transfer_to_agent`
tool and instructions listing the targets' names and descriptions.
When the model calls it, the target agent takes over the rest of the
turn, and later turns go to it while it can still transfer back.

### `shared_sub_agent` { #LlmAgentBuilder.shared_sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_sub_agent(<b>self</b>, agent: Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a sub-agent that is already shared.

### `disallow_transfer_to_parent` { #LlmAgentBuilder.disallow_transfer_to_parent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> disallow_transfer_to_parent(<b>self</b>, disallow: bool) -&gt; <b>Self</b></code></pre>

Prevents transferring control back to the parent agent. Such an agent
keeps control only for the turn it was transferred to; the next turn
starts again from an ancestor.

### `disallow_transfer_to_peers` { #LlmAgentBuilder.disallow_transfer_to_peers }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> disallow_transfer_to_peers(<b>self</b>, disallow: bool) -&gt; <b>Self</b></code></pre>

Prevents transferring control to the parent's other sub-agents.

### `generate_config` { #LlmAgentBuilder.generate_config }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> generate_config(<b>self</b>, config: <a href="../model/#GenerateConfig">GenerateConfig</a>) -&gt; <b>Self</b></code></pre>

Sampling and output settings for every model call.

### `include_contents` { #LlmAgentBuilder.include_contents }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> include_contents(<b>self</b>, include: <a href="#IncludeContents">IncludeContents</a>) -&gt; <b>Self</b></code></pre>

Which history to send to the model (default: all of it).

### `output_key` { #LlmAgentBuilder.output_key }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> output_key(<b>self</b>, key: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Stores the text of the agent's final response in session state under
`key`, so later agents and instructions can use it.

### `confirm_tools` { #LlmAgentBuilder.confirm_tools }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> confirm_tools(
    <b>self</b>,
    f: <b>impl</b> Fn(&amp;<a href="#ToolCall">ToolCall</a>) -&gt; bool + Send + Sync + 'static,
) -&gt; <b>Self</b></code></pre>

Asks the user before the tool calls for which `f` returns `true`,
whichever tool they are for: function tools, MCP tools, agents. This
is in addition to what the tools ask for themselves; see
[asking first](tool.md).

### `before_agent` { #LlmAgentBuilder.before_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> before_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs before the agent. Returning content skips the agent, uses the
content as its reply and ends the invocation.

### `after_agent` { #LlmAgentBuilder.after_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs after the agent finishes. Returned content is emitted as an
additional reply.

### `before_model` { #LlmAgentBuilder.before_model }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> before_model&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>, <a href="../model/#LlmRequest">LlmRequest</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;<a href="#BeforeModel">BeforeModel</a>&gt;&gt; + Send + 'static,</code></pre>

Runs before each model call; may modify the request or answer in the
model's place. Callbacks run in the order added.

### `after_model` { #LlmAgentBuilder.after_model }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after_model&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>, <a href="../model/#LlmResponse">LlmResponse</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;<a href="../model/#LlmResponse">LlmResponse</a>&gt;&gt; + Send + 'static,</code></pre>

Runs on each complete (non-partial) model response and returns the
response to use.

### `before_tool` { #LlmAgentBuilder.before_tool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> before_tool&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#ToolContext">ToolContext</a>, <a href="#ToolCall">ToolCall</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;<a href="#BeforeTool">BeforeTool</a>&gt;&gt; + Send + 'static,</code></pre>

Runs before each tool call; may change the arguments or answer in the
tool's place.

### `after_tool` { #LlmAgentBuilder.after_tool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after_tool&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#ToolContext">ToolContext</a>, <a href="#ToolCall">ToolCall</a>, Value) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Value&gt;&gt; + Send + 'static,</code></pre>

Runs after each tool call (including failed calls, whose result is
`{"error": ...}`) and returns the result to send to the model.

### `build` { #LlmAgentBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#LlmAgent">LlmAgent</a>&gt;</code></pre>

Builds the agent. Fails if the name is invalid, no model was set, two
tools share a name, or two agents in the tree share a name.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.LlmAgentBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/llm/mod.rs){ .api-meta }

## `LoopAgent` { #LoopAgent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LoopAgent { /* private fields */ }</code></pre>

Runs its sub-agents in order, repeatedly.

The loop ends when a sub-agent emits an event that escalates
([`EventActions::escalate`](session.md#EventActions.escalate), set
for example by [`ExitLoopTool`](tool.md#ExitLoopTool)); after
`max_iterations` passes, if set; when a sub-agent fails; or when the
invocation is ended. On escalation, the escalating sub-agent finishes and
the rest of the pass is skipped.

Without `max_iterations` the loop only ends by escalation, so give LLM
sub-agents a way to escalate. The invocation-wide model-call limit
([`RunConfig::max_llm_calls`](#RunConfig)) still applies.

The loop also stops when a sub-agent waits for the user, and continues
from that sub-agent once the user has answered. Passes are then counted
from the start again.

```rust
use adkit::agent::{LlmAgent, LoopAgent};
use adkit::tool::ExitLoopTool;

let critic = LlmAgent::builder("critic")
    .model(model)
    .instruction("Improve the draft. Call exit_loop when nothing is left to improve.")
    .tool(ExitLoopTool::new())
    .build()?;
let polish = LoopAgent::builder("polish")
    .sub_agent(critic)
    .max_iterations(5)
    .build()?;
```

**Methods**{ .api-part }

### `builder` { #LoopAgent.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(name: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#LoopAgentBuilder">LoopAgentBuilder</a></code></pre>

A builder for a loop agent named `name`.

**Implements:** [`Agent`](#Agent), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.LoopAgent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/workflow.rs){ .api-meta }

## `LoopAgentBuilder` { #LoopAgentBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LoopAgentBuilder { /* private fields */ }</code></pre>

Builds a [`LoopAgent`](#LoopAgent). Sub-agents run in the order added.

**Methods**{ .api-part }

### `description` { #LoopAgentBuilder.description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Describes the agent.

### `sub_agent` { #LoopAgentBuilder.sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> sub_agent(<b>self</b>, agent: <b>impl</b> <a href="#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

Adds a sub-agent.

### `shared_sub_agent` { #LoopAgentBuilder.shared_sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_sub_agent(<b>self</b>, agent: Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a sub-agent that is already shared.

### `before_agent` { #LoopAgentBuilder.before_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> before_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs before the agent. Returning content skips the agent, uses the
content as the reply and ends the invocation.

### `after_agent` { #LoopAgentBuilder.after_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs after the agent finishes. Returned content is emitted as an
additional reply.

### `max_iterations` { #LoopAgentBuilder.max_iterations }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> max_iterations(<b>self</b>, n: u32) -&gt; <b>Self</b></code></pre>

Stops after `n` passes over the sub-agents.

### `build` { #LoopAgentBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#LoopAgent">LoopAgent</a>&gt;</code></pre>

Builds the agent. Fails if the name is invalid or two agents in the
tree share a name.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.LoopAgentBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/workflow.rs){ .api-meta }

## `ParallelAgent` { #ParallelAgent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> ParallelAgent { /* private fields */ }</code></pre>

Runs its sub-agents concurrently, each on its own branch.

Sub-agent `x` of parallel agent `p` runs on branch `p.x` (appended to the
current branch, if any). Each sees the history that led to the fan-out
plus its own events, but not its siblings'. Session state is shared by all
branches: if two write the same key, the later write wins. Events are
yielded as they are produced, interleaved across branches.

If a sub-agent fails, the other branches are cancelled and the error is
returned. If a direct sub-agent escalates (for example, with
[`ExitLoopTool`](tool.md#ExitLoopTool)), the remaining branches are
cancelled.

```rust
use adkit::agent::{LlmAgent, ParallelAgent};

let search = |name: &str| {
    LlmAgent::builder(name)
        .model(model.clone())
        .output_key(name) // each branch writes its own state key
        .build()
};
let research = ParallelAgent::builder("research")
    .sub_agent(search("papers")?)
    .sub_agent(search("news")?)
    .build()?;
```

**Methods**{ .api-part }

### `builder` { #ParallelAgent.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(name: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#ParallelAgentBuilder">ParallelAgentBuilder</a></code></pre>

A builder for a parallel agent named `name`.

**Implements:** [`Agent`](#Agent), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.ParallelAgent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/workflow.rs){ .api-meta }

## `ParallelAgentBuilder` { #ParallelAgentBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> ParallelAgentBuilder { /* private fields */ }</code></pre>

Builds a [`ParallelAgent`](#ParallelAgent).

**Methods**{ .api-part }

### `description` { #ParallelAgentBuilder.description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Describes the agent.

### `sub_agent` { #ParallelAgentBuilder.sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> sub_agent(<b>self</b>, agent: <b>impl</b> <a href="#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

Adds a sub-agent.

### `shared_sub_agent` { #ParallelAgentBuilder.shared_sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_sub_agent(<b>self</b>, agent: Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a sub-agent that is already shared.

### `before_agent` { #ParallelAgentBuilder.before_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> before_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs before the agent. Returning content skips the agent, uses the
content as the reply and ends the invocation.

### `after_agent` { #ParallelAgentBuilder.after_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs after the agent finishes. Returned content is emitted as an
additional reply.

### `build` { #ParallelAgentBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#ParallelAgent">ParallelAgent</a>&gt;</code></pre>

Builds the agent. Fails if the name is invalid or two agents in the
tree share a name.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.ParallelAgentBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/workflow.rs){ .api-meta }

## `RunConfig` { #RunConfig }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> RunConfig {
    <b>pub</b> streaming_mode: <a href="#StreamingMode">StreamingMode</a>,
    <b>pub</b> max_llm_calls: u32,
}</code></pre>

Settings for one [`Runner`](runner.md#Runner) invocation.

```rust
use adkit::agent::{RunConfig, StreamingMode};

let config = RunConfig::default()
    .streaming(StreamingMode::Sse)
    .max_llm_calls(20);
assert_eq!(config.max_llm_calls, 20);
```

**Fields**{ .api-part }

<span id="RunConfig.streaming_mode"></span>`streaming_mode: StreamingMode`
:   How model responses are delivered.

<span id="RunConfig.max_llm_calls-field"></span>`max_llm_calls: u32`
:   Upper bound on model calls in one invocation (default 500), guarding
    against runaway tool loops. Exceeding it fails the run with
    [`Error::LimitExceeded`](error.md#Error.LimitExceeded).

**Methods**{ .api-part }

### `streaming` { #RunConfig.streaming }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> streaming(<b>self</b>, mode: <a href="#StreamingMode">StreamingMode</a>) -&gt; <b>Self</b></code></pre>

Sets the streaming mode.

### `max_llm_calls` { #RunConfig.max_llm_calls }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> max_llm_calls(<b>self</b>, n: u32) -&gt; <b>Self</b></code></pre>

Sets the model-call limit.

**Implements:** `Clone`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.RunConfig.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/context.rs){ .api-meta }

## `SequentialAgent` { #SequentialAgent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> SequentialAgent { /* private fields */ }</code></pre>

Runs its sub-agents one after another, in order, within the same
invocation.

Every sub-agent sees the session as left by the previous ones: the
previous agents' messages appear in its history (as quoted context, since
they come from another agent) and their state changes, such as values
stored with [`output_key`](#LlmAgentBuilder.output_key), are visible
to it and to its instruction template. The sequence stops early if a
sub-agent fails or ends the invocation (for example, through a
before-agent callback that returns content).

```rust
use adkit::agent::{LlmAgent, SequentialAgent};
use adkit::testing::MockModel;

let researcher = LlmAgent::builder("researcher")
    .model(MockModel::new("mock"))
    .instruction("Collect facts about the user's topic.")
    .output_key("facts")
    .build()?;
let writer = LlmAgent::builder("writer")
    .model(MockModel::new("mock"))
    .instruction("Write a short summary of these facts: {facts}")
    .build()?;
let pipeline = SequentialAgent::builder("pipeline")
    .sub_agent(researcher)
    .sub_agent(writer)
    .build()?;
```

**Methods**{ .api-part }

### `builder` { #SequentialAgent.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(name: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#SequentialAgentBuilder">SequentialAgentBuilder</a></code></pre>

A builder for a sequential agent named `name`.

**Implements:** [`Agent`](#Agent), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.SequentialAgent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/workflow.rs){ .api-meta }

## `SequentialAgentBuilder` { #SequentialAgentBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> SequentialAgentBuilder { /* private fields */ }</code></pre>

Builds a [`SequentialAgent`](#SequentialAgent). Sub-agents run in the order added.

**Methods**{ .api-part }

### `description` { #SequentialAgentBuilder.description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Describes the agent.

### `sub_agent` { #SequentialAgentBuilder.sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> sub_agent(<b>self</b>, agent: <b>impl</b> <a href="#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

Adds a sub-agent.

### `shared_sub_agent` { #SequentialAgentBuilder.shared_sub_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_sub_agent(<b>self</b>, agent: Arc&lt;<b>dyn</b> <a href="#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a sub-agent that is already shared.

### `before_agent` { #SequentialAgentBuilder.before_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> before_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs before the agent. Returning content skips the agent, uses the
content as the reply and ends the invocation.

### `after_agent` { #SequentialAgentBuilder.after_agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after_agent&lt;F, Fut&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#CallbackContext">CallbackContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt; + Send + 'static,</code></pre>

Runs after the agent finishes. Returned content is emitted as an
additional reply.

### `build` { #SequentialAgentBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#SequentialAgent">SequentialAgent</a>&gt;</code></pre>

Builds the agent. Fails if the name is invalid or two agents in the
tree share a name.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.SequentialAgentBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/workflow.rs){ .api-meta }

## `ToolCall` { #ToolCall }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> ToolCall {
    <b>pub</b> name: String,
    <b>pub</b> id: Option&lt;String&gt;,
    <b>pub</b> args: <a href="../types/#JsonObject">JsonObject</a>,
}</code></pre>

A function call about to be executed, as seen by tool callbacks.

**Fields**{ .api-part }

<span id="ToolCall.name"></span>`name: String`
:   Tool name.

<span id="ToolCall.id"></span>`id: Option<String>`
:   Function call id.

<span id="ToolCall.args"></span>`args: JsonObject`
:   Arguments from the model.

**Implements:** `Clone`, `Debug`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.ToolCall.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/llm/mod.rs){ .api-meta }

## `TransferPolicy` { #TransferPolicy }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> TransferPolicy {
    <b>pub</b> allow_transfer_to_parent: bool,
    <b>pub</b> allow_transfer_to_peers: bool,
}</code></pre>

Where an agent that can transfer control may send it, besides its own
sub-agents.

**Fields**{ .api-part }

<span id="TransferPolicy.allow_transfer_to_parent"></span>`allow_transfer_to_parent: bool`
:   May transfer back to its parent (when the parent can transfer too).

<span id="TransferPolicy.allow_transfer_to_peers"></span>`allow_transfer_to_peers: bool`
:   May transfer to its parent's other sub-agents.

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `Eq`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.TransferPolicy.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/mod.rs){ .api-meta }

## `BeforeModel` { #BeforeModel }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> BeforeModel {
    Continue(<a href="../model/#LlmRequest">LlmRequest</a>),
    Respond(<a href="../model/#LlmResponse">LlmResponse</a>),
}</code></pre>

What a before-model callback decided.

**Variants**{ .api-part }

<span id="BeforeModel.Continue"></span>`Continue(LlmRequest)`
:   Call the model with this (possibly modified) request.

<span id="BeforeModel.Respond"></span>`Respond(LlmResponse)`
:   Skip the model and use this response instead.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/enum.BeforeModel.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/llm/mod.rs){ .api-meta }

## `BeforeTool` { #BeforeTool }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> BeforeTool {
    Continue(<a href="#ToolCall">ToolCall</a>),
    Respond(Value),
}</code></pre>

What a before-tool callback decided.

**Variants**{ .api-part }

<span id="BeforeTool.Continue"></span>`Continue(ToolCall)`
:   Run the tool with this (possibly modified) call.

<span id="BeforeTool.Respond"></span>`Respond(Value)`
:   Skip the tool and use this result instead.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/enum.BeforeTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/llm/mod.rs){ .api-meta }

## `IncludeContents` { #IncludeContents }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> IncludeContents {
    Default,
    None,
}</code></pre>

Which session events an LLM agent sends to the model.

**Variants**{ .api-part }

<span id="IncludeContents.Default"></span>`Default`
:   The whole visible conversation history.

<span id="IncludeContents.None"></span>`None`
:   Only the current turn: events from the latest user message on.

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `Eq`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/enum.IncludeContents.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/llm/contents.rs){ .api-meta }

## `StreamingMode` { #StreamingMode }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> StreamingMode {
    None,
    Sse,
}</code></pre>

How model responses are delivered during a run.

**Variants**{ .api-part }

<span id="StreamingMode.None"></span>`None`
:   One complete response per model call.

<span id="StreamingMode.Sse"></span>`Sse`
:   Partial responses as they are generated (server-sent events), followed
    by the complete response. Partial events are yielded to the caller but
    never stored in the session.

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `Eq`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/enum.StreamingMode.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/context.rs){ .api-meta }

## `EventStream` { #EventStream }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>type</b> EventStream = BoxStream&lt;'static, <a href="../error/#Result">Result</a>&lt;<a href="../session/#Event">Event</a>&gt;&gt;;</code></pre>

The stream of events an agent produces. Dropping it cancels the agent.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/type.EventStream.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/mod.rs){ .api-meta }

## `ToolContext` { #ToolContext }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>type</b> ToolContext = <a href="#CallbackContext">CallbackContext</a>;</code></pre>

The context passed to tools. Same type as [`CallbackContext`](#CallbackContext).

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/agent/type.ToolContext.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/agent/context.rs){ .api-meta }
