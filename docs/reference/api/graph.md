---
title: adkit::graph
description: "Graph workflows (ADK 2.0): nodes connected by edges, with routing, joins, retries and human-in-the-loop pauses."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::graph`

Graph workflows (ADK 2.0): nodes connected by edges, with routing,
joins, retries and human-in-the-loop pauses.

A [`Workflow`](#Workflow) is an [`Agent`](agent.md#Agent) built from
[`Node`](#Node)s. A run starts at [`START`](#START) with the user's message text as
input. When a node finishes, its output becomes the input of the nodes its
outgoing edges lead to:

- A plain edge ([`WorkflowBuilder::edge`](#WorkflowBuilder.edge)) is always followed.
- A routed edge ([`WorkflowBuilder::route`](#WorkflowBuilder.route)) is followed when the node chose
  that route value (see [`NodeOutput::route`](#NodeOutput.route) and [`Event::routes`]).
- A default edge ([`WorkflowBuilder::default_route`](#WorkflowBuilder.default_route)) is followed when no
  routed edge matched. Plain edges do not count as a match.

If every outgoing edge is routed and none matches, that path of the
workflow stops there; this is a decision, not an error. Edges may form
loops.

When a node leads to more than one node, those nodes run concurrently,
each on its own [branch](session.md#Event.branch) so an LLM agent on
one branch does not see the others' messages. A join node
([`WorkflowBuilder::join`](#WorkflowBuilder.join)) waits until every node with an edge into it
has completed and receives their outputs as a JSON object keyed by node
name.

**Outputs**

A node reports its output on one event ([`Event::output`]) and its route
choice on one event ([`Event::routes`]); a second of either fails the
workflow. Events a node yields are passed on (and persisted by the
[`Runner`](runner.md#Runner)) as they are produced, before the next
node starts, so a node sees the state changes of the nodes before it.

**Failures and retries**

A node that fails fails the workflow with [`Error::Node`](error.md#Error.Node), cancelling the
nodes still running, unless it has a [`RetryPolicy`](model.md#RetryPolicy)
([`WorkflowBuilder::retry`](#WorkflowBuilder.retry)): it is then run again with the same input
after a backoff delay. Events from a failed attempt have already been
passed on and stay in the history. [`WorkflowBuilder::timeout`](#WorkflowBuilder.timeout) fails a
node that takes too long with [`Error::Timeout`](error.md#Error.Timeout).

**Human input**

A node pauses the workflow by yielding an event with a long-running
function call, usually made with [`NodeContext::request_input`](#NodeContext.request_input) (or by an
[`AgentNode`](#AgentNode)'s long-running tool). When nothing else can run, the
workflow saves its progress in session state and ends the turn. The
user's next message resumes it: a [`FunctionResponse`] whose id is the
request's interrupt id answers that request. When exactly one request is
open, a plain text reply answers it too. A reply that answers no open
request fails and leaves the workflow paused.

What happens to an answered node depends on how it is configured:

- By default the answer becomes the node's output and is handed to the
  nodes after it (plain and default edges only; routed edges need a route
  choice, which an answer does not carry). The node does not run again.
- With [`WorkflowBuilder::rerun_on_resume`](#WorkflowBuilder.rerun_on_resume) (always on for
  [`AgentNode`](#AgentNode)s) the node runs again with the same input, and
  [`NodeContext::resumed_input`](#NodeContext.resumed_input) returns the answer.

A node with several open requests resumes once all of them are answered.
If the resumed run fails, the saved progress is kept and the same reply
can be sent again.

```rust
use adkit::graph::{FnNode, NodeOutput, START, Workflow};
use serde_json::json;

let classify = FnNode::new("classify", |_ctx, input| async move {
    let urgent = input.as_str().unwrap_or("").contains("outage");
    Ok(NodeOutput::value(input).route(if urgent { "urgent" } else { "normal" }))
});
let page = FnNode::new("page_oncall", |_ctx, _input| async move {
    Ok(NodeOutput::value(json!("paged")))
});
let ticket = FnNode::new("file_ticket", |_ctx, _input| async move {
    Ok(NodeOutput::value(json!("ticket filed")))
});
let triage = Workflow::builder("triage")
    .node(classify)
    .node(page)
    .node(ticket)
    .edge(START, "classify")
    .route("classify", "urgent", "page_oncall")
    .default_route("classify", "file_ticket")
    .build()?;
```

**Guides:** [Graph workflows](../../graphs/index.md), [Routing](../../graphs/routing.md), [Fan-out and joins](../../graphs/fan-out-and-joins.md), [Retries and timeouts](../../graphs/retries-and-timeouts.md), [Human input](../../graphs/human-input.md)

**Uses types from:** [`agent`](agent.md), [`session`](session.md), [`types`](types.md), [`model`](model.md), [`error`](error.md)

| Traits | |
|---|---|
| [`Node`](#Node) | One step of a [`Workflow`](#Workflow). |

| Structs | |
|---|---|
| [`AgentNode`](#AgentNode) | A node that runs an agent, such as an [`LlmAgent`](agent.md#LlmAgent). |
| [`FnNode`](#FnNode) | A node that runs an async function once per activation and reports what it returns as one event. |
| [`NodeContext`](#NodeContext) | What a node knows about its activation. |
| [`NodeOutput`](#NodeOutput) | What an [`FnNode`](#FnNode) produced. |
| [`RequestInput`](#RequestInput) | A request for input from the user; see [`NodeContext::request_input`](#NodeContext.request_input). |
| [`Workflow`](#Workflow) | A graph workflow agent; see the [module documentation](graph.md). |
| [`WorkflowBuilder`](#WorkflowBuilder) | Builder for [`Workflow`](#Workflow). Nodes and edges may be added in any order; everything is checked by [`build`](#WorkflowBuilder.build). |

| Constants | |
|---|---|
| [`REQUEST_INPUT_FUNCTION`](#REQUEST_INPUT_FUNCTION) | The function name of the call [`NodeContext::request_input`](#NodeContext.request_input) makes, as in ADK. |
| [`START`](#START) | The name of the implicit node every workflow run starts from. Use it as the source of the first edges. |

| Re-exports | |
|---|---|
| [`RetryPolicy`](model.md#RetryPolicy) | How often, and how long apart, something that failed is tried again: a [graph node](#WorkflowBuilder.retry), or a request to a model provider (`GeminiBuilder::retry`, `OpenAiBuilder::retry`). |

## `Node` { #Node }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Node: Send + Sync + 'static</code></pre>

One step of a [`Workflow`](#Workflow).

A node receives its input (the output of the node that triggered it, the
user's message text for nodes after [`START`](#START), or a JSON object of
predecessor outputs for a join) and yields events. At most one event may
carry an [`output`](session.md#Event.output) and at most one may carry
[`routes`](session.md#Event.routes). Events with no author, branch or
node info get the workflow's.

[`FnNode`](#FnNode) covers nodes that compute one result; [`AgentNode`](#AgentNode) runs an
agent. Implement the trait for anything else.

**Required methods**{ .api-part }

### `name` { #Node.name }

<pre class="api-sig" tabindex="0"><code><b>fn</b> name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The node's name: an identifier, unique within its workflow.

### `run` { #Node.run }

<pre class="api-sig" tabindex="0"><code><b>fn</b> run(&amp;<b>self</b>, ctx: <a href="#NodeContext">NodeContext</a>, input: Value) -&gt; <a href="../agent/#EventStream">EventStream</a></code></pre>

Runs one activation of the node.

**Provided methods**{ .api-part }

### `rerun_on_resume` { #Node.rerun_on_resume }

<pre class="api-sig" tabindex="0"><code><b>fn</b> rerun_on_resume(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the node runs again, rather than handing the answer on, when
the user answers its request for input. See the
[module documentation](graph.md).

**Implemented by:** [`AgentNode`](#AgentNode), [`FnNode`](#FnNode)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/trait.Node.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }

## `AgentNode` { #AgentNode }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> AgentNode { /* private fields */ }</code></pre>

A node that runs an agent, such as an [`LlmAgent`](agent.md#LlmAgent).

The node is named after the agent. As in ADK, the agent runs in a
*single turn*: an LLM agent's request holds the node's input as the
user's message, then only what the agent did in this activation, not the
whole session history. The input is not stored in the session. A string
input is sent as is; any other input, such as a join's object, as JSON.

The agent's events are passed on unchanged. When it finishes, the node's
output is the text of the agent's final responses (see
[`Event::is_final_response`](session.md#Event.is_final_response)),
reported on one extra event with no content.

An agent node is always [rerun on resume](#WorkflowBuilder.rerun_on_resume):
when one of the agent's long-running tools pauses the workflow and the user
answers, the agent runs again and sees its earlier calls and the answer.

```rust
use adkit::agent::LlmAgent;
use adkit::graph::{START, Workflow};

let drafter = LlmAgent::builder("drafter").model(model.clone()).build()?;
let editor = LlmAgent::builder("editor").model(model).build()?;
let writing = Workflow::builder("writing")
    .agent(drafter) // short for .node(AgentNode::new(drafter))
    .agent(editor)
    .chain([START, "drafter", "editor"])
    .build()?;
```

**Methods**{ .api-part }

### `new` { #AgentNode.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(agent: <b>impl</b> <a href="../agent/#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

A node running `agent`.

### `shared` { #AgentNode.shared }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared(agent: Arc&lt;<b>dyn</b> <a href="../agent/#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

A node running an agent that is already shared.

**Implements:** [`Node`](#Node), `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.AgentNode.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/agent_node.rs){ .api-meta }

## `FnNode` { #FnNode }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> FnNode { /* private fields */ }</code></pre>

A node that runs an async function once per activation and reports what
it returns as one event.

The function may also ask for user input with
[`NodeOutput::request_input`](#NodeOutput.request_input).

**Methods**{ .api-part }

### `new` { #FnNode.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new&lt;F, Fut&gt;(name: <b>impl</b> Into&lt;String&gt;, f: F) -&gt; <b>Self</b>
<b>where</b>
    F: Fn(<a href="#NodeContext">NodeContext</a>, Value) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;<a href="#NodeOutput">NodeOutput</a>&gt;&gt; + Send + 'static,</code></pre>

A node named `name` that runs `f`.

### `rerun_on_resume` { #FnNode.rerun_on_resume }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> rerun_on_resume(<b>self</b>, rerun: bool) -&gt; <b>Self</b></code></pre>

Runs the function again, with [`NodeContext::resumed_input`](#NodeContext.resumed_input) set,
when the user answers its request for input. Without this, the answer
becomes the node's output.

**Implements:** [`Node`](#Node), `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.FnNode.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }

## `NodeContext` { #NodeContext }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> NodeContext { /* private fields */ }</code></pre>

What a node knows about its activation.

**Methods**{ .api-part }

### `invocation` { #NodeContext.invocation }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> invocation(&amp;<b>self</b>) -&gt; &amp;<a href="../agent/#InvocationContext">InvocationContext</a></code></pre>

The invocation the workflow runs in, on this activation's branch.

### `workflow_name` { #NodeContext.workflow_name }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> workflow_name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The workflow's name.

### `node_name` { #NodeContext.node_name }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> node_name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

This node's name.

### `triggered_by` { #NodeContext.triggered_by }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> triggered_by(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The node whose completion started this activation ([`START`](#START) for the
first nodes).

### `attempt` { #NodeContext.attempt }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> attempt(&amp;<b>self</b>) -&gt; u32</code></pre>

Which attempt this is: 1, or more when a [`RetryPolicy`](model.md#RetryPolicy) reruns the
node.

### `state` { #NodeContext.state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> state(&amp;<b>self</b>, key: &amp;str) -&gt; Option&lt;Value&gt;</code></pre>

The value of a session state key.

### `resumed_input` { #NodeContext.resumed_input }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> resumed_input(&amp;<b>self</b>, interrupt_id: &amp;str) -&gt; Option&lt;&amp;Value&gt;</code></pre>

The user's answer to the request with this interrupt id, when the node
is rerun after a pause (see [`WorkflowBuilder::rerun_on_resume`](#WorkflowBuilder.rerun_on_resume)).

### `is_resumed` { #NodeContext.is_resumed }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_resumed(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether this activation is a rerun after the user answered its
requests.

### `new_event` { #NodeContext.new_event }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new_event(&amp;<b>self</b>) -&gt; <a href="../session/#Event">Event</a></code></pre>

A new event from this node: authored by the workflow, on this
activation's branch, with this node's [`NodeInfo`](session.md#NodeInfo).

### `request_input` { #NodeContext.request_input }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> request_input(&amp;<b>self</b>, request: <a href="#RequestInput">RequestInput</a>) -&gt; <a href="../session/#Event">Event</a></code></pre>

An event asking the user for input. Yielding it pauses the workflow
once nothing else can run (see the [module documentation](graph.md)).

The event carries an [`adk_request_input`](#REQUEST_INPUT_FUNCTION)
function call whose id, the interrupt id, is marked long-running. Its
arguments are `interruptId`, `message` and, if set, `payload`.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.NodeContext.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }

## `NodeOutput` { #NodeOutput }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> NodeOutput {
    <b>pub</b> output: Option&lt;Value&gt;,
    <b>pub</b> routes: Vec&lt;String&gt;,
    <b>pub</b> content: Option&lt;<a href="../types/#Content">Content</a>&gt;,
    <b>pub</b> state: <a href="../session/#StateDelta">StateDelta</a>,
    <b>pub</b> request: Option&lt;<a href="#RequestInput">RequestInput</a>&gt;,
}</code></pre>

What an [`FnNode`](#FnNode) produced.

**Fields**{ .api-part }

<span id="NodeOutput.output"></span>`output: Option<Value>`
:   The output passed to the next nodes.

<span id="NodeOutput.routes"></span>`routes: Vec<String>`
:   Chosen route values.

<span id="NodeOutput.content"></span>`content: Option<Content>`
:   A message to record in the history (visible to LLM agents).

<span id="NodeOutput.state-field"></span>`state: StateDelta`
:   State changes.

<span id="NodeOutput.request"></span>`request: Option<RequestInput>`
:   A request for user input; when set, the node pauses instead of
    producing `output` and `routes`.

**Methods**{ .api-part }

### `new` { #NodeOutput.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

Nothing: no output, routes, message or state change.

### `value` { #NodeOutput.value }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> value(output: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

The given output.

### `request_input` { #NodeOutput.request_input }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> request_input(request: <a href="#RequestInput">RequestInput</a>) -&gt; <b>Self</b></code></pre>

Asks the user for input; see [`NodeContext::request_input`](#NodeContext.request_input).

### `route` { #NodeOutput.route }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> route(<b>self</b>, route: <b>impl</b> ToString) -&gt; <b>Self</b></code></pre>

Adds a chosen route value.

### `message` { #NodeOutput.message }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> message(<b>self</b>, content: <a href="../types/#Content">Content</a>) -&gt; <b>Self</b></code></pre>

Sets the message.

### `state` { #NodeOutput.state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> state(<b>self</b>, key: <b>impl</b> Into&lt;String&gt;, value: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

Adds a state change.

**Implements:** `Clone`, `Debug`, `Default`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.NodeOutput.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }

## `RequestInput` { #RequestInput }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> RequestInput {
    <b>pub</b> interrupt_id: Option&lt;String&gt;,
    <b>pub</b> message: String,
    <b>pub</b> payload: Option&lt;Value&gt;,
}</code></pre>

A request for input from the user; see [`NodeContext::request_input`](#NodeContext.request_input).

**Fields**{ .api-part }

<span id="RequestInput.interrupt_id"></span>`interrupt_id: Option<String>`
:   The interrupt id. Generated when `None`. Give a fixed id to a node
    that is rerun on resume, so it can find the answer with
    [`NodeContext::resumed_input`](#NodeContext.resumed_input).

<span id="RequestInput.message"></span>`message: String`
:   What to ask.

<span id="RequestInput.payload-field"></span>`payload: Option<Value>`
:   Data to show alongside the question.

**Methods**{ .api-part }

### `new` { #RequestInput.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(message: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A request with this message.

### `id` { #RequestInput.id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> id(<b>self</b>, interrupt_id: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the interrupt id.

### `payload` { #RequestInput.payload }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> payload(<b>self</b>, payload: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

Sets the payload.

**Implements:** `Clone`, `Debug`, `Default`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.RequestInput.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }

## `Workflow` { #Workflow }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> Workflow { /* private fields */ }</code></pre>

A graph workflow agent; see the [module documentation](graph.md).

Build one with [`Workflow::builder`](#Workflow.builder). Nested workflows are not supported
as nodes; run another agent with [`AgentNode`](#AgentNode) instead.

**Methods**{ .api-part }

### `builder` { #Workflow.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(name: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#WorkflowBuilder">WorkflowBuilder</a></code></pre>

Starts building a workflow agent named `name`.

**Implements:** [`Agent`](agent.md#Agent), `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.Workflow.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/workflow.rs){ .api-meta }

## `WorkflowBuilder` { #WorkflowBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> WorkflowBuilder { /* private fields */ }</code></pre>

Builder for [`Workflow`](#Workflow). Nodes and edges may be added in any order;
everything is checked by [`build`](#WorkflowBuilder.build).

**Methods**{ .api-part }

### `description` { #WorkflowBuilder.description }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> description(<b>self</b>, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Describes the workflow agent.

### `node` { #WorkflowBuilder.node }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> node(<b>self</b>, node: <b>impl</b> <a href="#Node">Node</a>) -&gt; <b>Self</b></code></pre>

Adds a node.

### `shared_node` { #WorkflowBuilder.shared_node }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared_node(<b>self</b>, node: Arc&lt;<b>dyn</b> <a href="#Node">Node</a>&gt;) -&gt; <b>Self</b></code></pre>

Adds a node that is already shared.

### `agent` { #WorkflowBuilder.agent }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> agent(<b>self</b>, agent: <b>impl</b> <a href="../agent/#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

Adds a node that runs `agent`; shorthand for
`node(AgentNode::new(agent))`.

### `join` { #WorkflowBuilder.join }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> join(<b>self</b>, name: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Adds a join node named `name`: it runs once every node with an edge
into it has completed, and outputs their outputs as a JSON object
keyed by node name (`null` for a node that produced none).

### `edge` { #WorkflowBuilder.edge }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> edge(<b>self</b>, from: <b>impl</b> Into&lt;String&gt;, to: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Adds an edge that is always followed when `from` completes. `from`
may be [`START`](#START).

### `chain` { #WorkflowBuilder.chain }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> chain&lt;I, S&gt;(<b>self</b>, nodes: I) -&gt; <b>Self</b>
<b>where</b>
    I: IntoIterator&lt;Item = S&gt;,
    S: Into&lt;String&gt;,</code></pre>

Adds edges `nodes[0] → nodes[1] → …`.

### `route` { #WorkflowBuilder.route }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> route(
    <b>self</b>,
    from: <b>impl</b> Into&lt;String&gt;,
    value: <b>impl</b> ToString,
    to: <b>impl</b> Into&lt;String&gt;,
) -&gt; <b>Self</b></code></pre>

Adds an edge that is followed when `from` chooses the route `value`.

### `default_route` { #WorkflowBuilder.default_route }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> default_route(<b>self</b>, from: <b>impl</b> Into&lt;String&gt;, to: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Adds an edge that is followed when none of `from`'s routed edges
matched. A node may have one.

### `retry` { #WorkflowBuilder.retry }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> retry(<b>self</b>, node: <b>impl</b> Into&lt;String&gt;, policy: <a href="../model/#RetryPolicy">RetryPolicy</a>) -&gt; <b>Self</b></code></pre>

Reruns node `node` when it fails, as `policy` allows.

### `timeout` { #WorkflowBuilder.timeout }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> timeout(<b>self</b>, node: <b>impl</b> Into&lt;String&gt;, timeout: Duration) -&gt; <b>Self</b></code></pre>

Fails an activation of node `node` that runs longer than `timeout`,
with [`Error::Timeout`](error.md#Error.Timeout). Combine with [`retry`](#WorkflowBuilder.retry) to try
again.

### `rerun_on_resume` { #WorkflowBuilder.rerun_on_resume }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> rerun_on_resume(<b>self</b>, node: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Reruns node `node` when the user answers its request for input,
instead of handing the answer on as its output.

### `max_concurrency` { #WorkflowBuilder.max_concurrency }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> max_concurrency(<b>self</b>, n: usize) -&gt; <b>Self</b></code></pre>

Runs at most `n` nodes at the same time (0, the default, for no
limit). Others wait their turn, in the order they became ready.

### `build` { #WorkflowBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#Workflow">Workflow</a>&gt;</code></pre>

Checks the graph and builds the workflow.

Fails with [`Error::InvalidArgument`](error.md#Error.InvalidArgument) when the workflow or a node has
an invalid or duplicate name, an edge or setting names an unknown
node, no edge leaves [`START`](#START), an edge from `START` has a route value
(`START` chooses none), a node has two default edges, a join has no
incoming edge or one from `START`, or a node cannot be reached from
`START`.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/struct.WorkflowBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/workflow.rs){ .api-meta }

## `REQUEST_INPUT_FUNCTION` { #REQUEST_INPUT_FUNCTION }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> REQUEST_INPUT_FUNCTION: &amp;str = "adk_request_input";</code></pre>

The function name of the call [`NodeContext::request_input`](#NodeContext.request_input) makes, as in
ADK.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/constant.REQUEST_INPUT_FUNCTION.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }

## `START` { #START }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> START: &amp;str = "START";</code></pre>

The name of the implicit node every workflow run starts from. Use it as
the source of the first edges.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/graph/constant.START.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/graph/mod.rs){ .api-meta }
