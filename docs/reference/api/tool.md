---
title: adkit::tool
description: "Tools: functions an LLM agent lets the model call."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::tool`

Tools: functions an LLM agent lets the model call.

Most tools are built with [`FunctionTool`](#FunctionTool) from a typed async closure.
[`AgentTool`](#AgentTool) lets a model call another agent like a function, and
[`ExitLoopTool`](#ExitLoopTool) lets it end a [`LoopAgent`](agent.md#LoopAgent).
[`LoadArtifactsTool`](#LoadArtifactsTool), [`LoadMemoryTool`](#LoadMemoryTool) and [`PreloadMemoryTool`](#PreloadMemoryTool) give
models access to artifacts and memory.
Implement [`Tool`](#Tool) directly for full control over the declaration.

**Asking first**

A tool that [requires confirmation](#FunctionTool.require_confirmation)
does not run when the model calls it. The turn ends with an event whose
[`confirmation_requests`](session.md#Event.confirmation_requests)
say what is about to happen; the user's next message carries the answer
([`ConfirmationRequest::approve`](#ConfirmationRequest.approve) or [`reject`](#ConfirmationRequest.reject))
and the agent goes on from there. Because the request is stored in the
session, the answer may come much later, or in another process.
[`LlmAgentBuilder::confirm_tools`](agent.md#LlmAgentBuilder.confirm_tools)
applies one rule to every tool of an agent.

**Long-running tools**

A [long-running](#FunctionTool.long_running) tool starts work that ends
after the turn does. It returns a first status, or nothing. When the
work is done, send the result as a function response with the call's id
in a user message, and the agent that made the call picks it up.

**Errors**

When a tool returns `Err`, the error text is sent back to the model as the
function response `{"error": "..."}` so it can recover (for example, by
retrying with different arguments); the run continues. A result that is
not a JSON object is wrapped as `{"result": value}`.

**Guides:** [Tools](../../tools/index.md), [Function tools](../../tools/function-tools.md), [Approval and long-running tools](../../tools/confirmation.md), [Built-in tools](../../tools/built-in-tools.md)

**Uses types from:** [`agent`](agent.md), [`types`](types.md), [`model`](model.md), [`error`](error.md)

**Used by:** [`agent`](agent.md), [`session`](session.md), [`mcp`](mcp.md)

| Traits | |
|---|---|
| [`Tool`](#Tool) | A function the model can call. |
| [`Toolset`](#Toolset) | A group of tools resolved before each model call. |

| Structs | |
|---|---|
| [`AgentTool`](#AgentTool) | Wraps an agent as a tool: the model calls it with a `request` string, the agent runs to completion, and its final reply comes back as the tool result. |
| [`ConfirmationRequest`](#ConfirmationRequest) | A tool call waiting for the user's decision; see [`Event::confirmation_requests`](session.md#Event.confirmation_requests). |
| [`ExitLoopTool`](#ExitLoopTool) | A tool named `exit_loop` that ends the enclosing [`LoopAgent`](agent.md#LoopAgent). |
| [`FunctionTool`](#FunctionTool) | A tool whose arguments are a Rust type and whose body is an async closure. |
| [`LoadArtifactsTool`](#LoadArtifactsTool) | Lets the model load the session's artifacts on demand, as ADK's `load_artifacts` does. |
| [`LoadMemoryTool`](#LoadMemoryTool) | A tool named `load_memory` that searches the user's memory with a query the model chooses, as ADK's `load_memory` does. |
| [`PreloadMemoryTool`](#PreloadMemoryTool) | Searches memory with the user's message before every model call and adds the results to the request as context, as ADK's `preload_memory` does. |
| [`ToolConfirmation`](#ToolConfirmation) | A request to confirm a tool call, or the user's answer to it. |

| Constants | |
|---|---|
| [`REQUEST_CONFIRMATION_FUNCTION`](#REQUEST_CONFIRMATION_FUNCTION) | The function name of the call that asks the user to confirm a tool call, as in ADK. |

| Re-exports | |
|---|---|
| [`CallbackContext`](agent.md#CallbackContext) | The context passed to tools and callbacks. |
| [`ToolContext`](agent.md#ToolContext) | The context passed to tools. Same type as [`CallbackContext`](agent.md#CallbackContext). |

## `Tool` { #Tool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Tool: Send + Sync + 'static</code></pre>

A function the model can call.

The trait is object safe; agents hold tools as `Arc<dyn Tool>`.

**Required methods**{ .api-part }

### `name` { #Tool.name }

<pre class="api-sig" tabindex="0"><code><b>fn</b> name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The name the model uses to call the tool.

### `declaration` { #Tool.declaration }

<pre class="api-sig" tabindex="0"><code><b>fn</b> declaration(&amp;<b>self</b>) -&gt; <a href="../model/#FunctionDeclaration">FunctionDeclaration</a></code></pre>

The declaration sent to the model: name, description and argument
schema.

### `run` { #Tool.run }

<pre class="api-sig" tabindex="0"><code><b>fn</b> run(&amp;<b>self</b>, ctx: <a href="../agent/#ToolContext">ToolContext</a>, args: <a href="../types/#JsonObject">JsonObject</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Value&gt;&gt;</code></pre>

Runs the tool with the model's arguments.

**Provided methods**{ .api-part }

### `is_declared` { #Tool.is_declared }

<pre class="api-sig" tabindex="0"><code><b>fn</b> is_declared(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the declaration is sent to the model (default: yes). Tools
that only adjust requests in [`process_request`](#Tool.process_request)
return `false`, so the model cannot call them.

### `is_long_running` { #Tool.is_long_running }

<pre class="api-sig" tabindex="0"><code><b>fn</b> is_long_running(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the tool starts work that finishes after the turn (default:
no). Its calls are listed in
[`Event::long_running_tool_ids`](session.md#Event.long_running_tool_ids),
and a result of `null` or `{}` means "no answer yet".

### `requires_confirmation` { #Tool.requires_confirmation }

<pre class="api-sig" tabindex="0"><code><b>fn</b> requires_confirmation&lt;'a&gt;(
    &amp;'a <b>self</b>,
    ctx: &amp;'a <a href="../agent/#ToolContext">ToolContext</a>,
    args: &amp;'a <a href="../types/#JsonObject">JsonObject</a>,
) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;bool&gt;&gt;</code></pre>

Whether the user must agree before the tool runs with `args`
(default: no). A call the user rejects never runs.

### `process_request` { #Tool.process_request }

<pre class="api-sig" tabindex="0"><code><b>fn</b> process_request&lt;'a&gt;(
    &amp;'a <b>self</b>,
    ctx: <a href="../agent/#ToolContext">ToolContext</a>,
    request: &amp;'a <b>mut</b> <a href="../model/#LlmRequest">LlmRequest</a>,
) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;()&gt;&gt;</code></pre>

Adjusts each model request of an agent that has this tool, after the
instruction, history and declarations are in place (for example, to
add instructions or context). The default does nothing.

**Implemented by:** [`AgentTool`](#AgentTool), [`ExitLoopTool`](#ExitLoopTool), [`FunctionTool`](#FunctionTool), [`LoadArtifactsTool`](#LoadArtifactsTool), [`LoadMemoryTool`](#LoadMemoryTool), [`PreloadMemoryTool`](#PreloadMemoryTool)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/trait.Tool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/mod.rs){ .api-meta }

## `Toolset` { #Toolset }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Toolset: Send + Sync + 'static</code></pre>

A group of tools resolved before each model call.

Toolsets suit tools that are discovered at run time, such as the tools of
an MCP server (`McpToolset`, feature `mcp`). An agent asks each
of its toolsets for tools at every model call, so a toolset can connect
lazily, cache, or return different tools as state changes. A tool name
that is already taken in the agent fails the run.

**Required methods**{ .api-part }

### `tools` { #Toolset.tools }

<pre class="api-sig" tabindex="0"><code><b>fn</b> tools&lt;'a&gt;(&amp;'a <b>self</b>, ctx: &amp;'a <a href="../agent/#ToolContext">ToolContext</a>) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;Vec&lt;Arc&lt;<b>dyn</b> <a href="#Tool">Tool</a>&gt;&gt;&gt;&gt;</code></pre>

The tools available for the next model call.

**Implemented by:** [`McpToolset`](mcp.md#McpToolset)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/trait.Toolset.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/mod.rs){ .api-meta }

## `AgentTool` { #AgentTool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> AgentTool { /* private fields */ }</code></pre>

Wraps an agent as a tool: the model calls it with a `request` string, the
agent runs to completion, and its final reply comes back as the tool
result.

Unlike a sub-agent reached by transfer, the wrapped agent does not take
over the conversation. It runs in a separate, temporary session that
starts with a copy of the caller's state (`temp:` values included) and an
empty history, so it sees only the request. State changes it makes are
copied back into the caller's session. The caller's runner plugins and
memory service apply to the nested run too; its artifact service does not
yet (ADK Python forwards artifacts to the caller's session). The result is the text of the
wrapped agent's last message (or its last error message), returned as
`{"result": "..."}`.

```rust
use adkit::agent::LlmAgent;
use adkit::testing::MockModel;
use adkit::tool::AgentTool;

let translator = LlmAgent::builder("translator")
    .description("Translates text to French.")
    .model(MockModel::new("mock"))
    .build()?;
let assistant = LlmAgent::builder("assistant")
    .model(MockModel::new("mock"))
    .tool(AgentTool::new(translator)?)
    .build()?;
```

**Methods**{ .api-part }

### `new` { #AgentTool.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(agent: <b>impl</b> <a href="../agent/#Agent">Agent</a>) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A tool named after `agent`, described by its description.

Fails if the agent tree has duplicate names.

### `shared` { #AgentTool.shared }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared(agent: Arc&lt;<b>dyn</b> <a href="../agent/#Agent">Agent</a>&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

Like [`new`](#AgentTool.new) for an agent that is already shared.

### `skip_summarization` { #AgentTool.skip_summarization }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> skip_summarization(<b>self</b>, skip: bool) -&gt; <b>Self</b></code></pre>

Returns the agent's reply to the user as is, without another model
call to summarize it.

**Implements:** [`Tool`](#Tool), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.AgentTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/agent_tool.rs){ .api-meta }

## `ConfirmationRequest` { #ConfirmationRequest }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> ConfirmationRequest {
    <b>pub</b> id: String,
    <b>pub</b> call: <a href="../types/#FunctionCall">FunctionCall</a>,
    <b>pub</b> hint: String,
    <b>pub</b> payload: Option&lt;Value&gt;,
}</code></pre>

A tool call waiting for the user's decision; see
[`Event::confirmation_requests`](session.md#Event.confirmation_requests).

**Fields**{ .api-part }

<span id="ConfirmationRequest.id"></span>`id: String`
:   Id the answer must carry.

<span id="ConfirmationRequest.call"></span>`call: FunctionCall`
:   The tool call to decide on.

<span id="ConfirmationRequest.hint"></span>`hint: String`
:   What the user is asked.

<span id="ConfirmationRequest.payload"></span>`payload: Option<Value>`
:   Data to show with the question.

**Methods**{ .api-part }

### `approve` { #ConfirmationRequest.approve }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> approve(&amp;<b>self</b>) -&gt; <a href="../types/#Part">Part</a></code></pre>

An answer that lets the tool run.

### `reject` { #ConfirmationRequest.reject }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reject(&amp;<b>self</b>) -&gt; <a href="../types/#Part">Part</a></code></pre>

An answer that refuses the call. The model is told.

### `respond` { #ConfirmationRequest.respond }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> respond(&amp;<b>self</b>, answer: <a href="#ToolConfirmation">ToolConfirmation</a>) -&gt; <a href="../types/#Part">Part</a></code></pre>

Any answer, for example an approval with a payload. Send it in the
next user message; one message may answer several requests.

**Implements:** `Clone`, `Debug`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.ConfirmationRequest.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/confirmation.rs){ .api-meta }

## `ExitLoopTool` { #ExitLoopTool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> ExitLoopTool;</code></pre>

A tool named `exit_loop` that ends the enclosing
[`LoopAgent`](agent.md#LoopAgent).

Calling it sets `escalate` (stop the loop) and `skip_summarization` (do
not call the model again for this result) on the function response, as
ADK's `exit_loop` does. Tell the model in its instruction when to call it.

**Methods**{ .api-part }

### `new` { #ExitLoopTool.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

The tool.

**Implements:** [`Tool`](#Tool), `Clone`, `Copy`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.ExitLoopTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/exit_loop.rs){ .api-meta }

## `FunctionTool` { #FunctionTool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> FunctionTool { /* private fields */ }</code></pre>

A tool whose arguments are a Rust type and whose body is an async closure.

The argument schema is derived from `Args` with `schemars`; doc comments
on fields become descriptions the model sees. Arguments the model sends
that do not deserialize into `Args` are reported back to the model as an
error, without running the closure.

```rust
use adkit::tool::{FunctionTool, ToolContext};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, JsonSchema)]
struct WeatherArgs {
    /// City name, e.g. "Paris".
    city: String,
}

let weather = FunctionTool::new(
    "get_weather",
    "Returns the current weather for a city.",
    |args: WeatherArgs, ctx: ToolContext| async move {
        ctx.set_state("last_city", args.city.clone());
        Ok(json!({ "city": args.city, "temp_c": 21 }))
    },
)
.unwrap();
```

**Methods**{ .api-part }

### `new` { #FunctionTool.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new&lt;Args, Out, F, Fut&gt;(name: <b>impl</b> Into&lt;String&gt;, description: <b>impl</b> Into&lt;String&gt;, f: F) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;
<b>where</b>
    Args: DeserializeOwned + JsonSchema + Send + 'static,
    Out: Serialize + 'static,
    F: Fn(Args, <a href="../agent/#ToolContext">ToolContext</a>) -&gt; Fut + Send + Sync + 'static,
    Fut: Future&lt;Output = <a href="../error/#Result">Result</a>&lt;Out&gt;&gt; + Send + 'static,</code></pre>

A tool named `name`, described by `description`, running `f`.

Fails if `name` is not a valid function name (1–64 characters from
`a-z A-Z 0-9 _ -`, starting with a letter or `_`).

### `require_confirmation` { #FunctionTool.require_confirmation }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> require_confirmation(<b>self</b>) -&gt; <b>Self</b></code></pre>

Asks the user before every call; see [asking first](tool.md).

### `require_confirmation_if` { #FunctionTool.require_confirmation_if }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> require_confirmation_if&lt;Args, F&gt;(<b>self</b>, f: F) -&gt; <b>Self</b>
<b>where</b>
    Args: DeserializeOwned,
    F: Fn(&amp;Args) -&gt; bool + Send + Sync + 'static,</code></pre>

Asks the user before the calls for which `f` returns `true`. Calls
whose arguments do not parse as `Args` are asked about too.

```rust
#[derive(Deserialize, JsonSchema)]
struct Refund {
    order: String,
    cents: u64,
}

let refund = FunctionTool::new(
    "refund",
    "Refunds an order.",
    |args: Refund, _: ToolContext| async move { Ok(args.cents) },
)?
.require_confirmation_if(|r: &Refund| r.cents > 5_000);
```

### `long_running` { #FunctionTool.long_running }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> long_running(<b>self</b>) -&gt; <b>Self</b></code></pre>

Marks the tool as one that starts work and returns before it is done;
see [long-running tools](tool.md). The model is told
not to call it again while it waits.

### `timeout` { #FunctionTool.timeout }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> timeout(<b>self</b>, timeout: Duration) -&gt; <b>Self</b></code></pre>

Gives up on a call that takes longer than `timeout`. The model gets
the error, as for any other failure of the tool.

**Implements:** [`Tool`](#Tool), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.FunctionTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/function.rs){ .api-meta }

## `LoadArtifactsTool` { #LoadArtifactsTool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LoadArtifactsTool;</code></pre>

Lets the model load the session's artifacts on demand, as ADK's
`load_artifacts` does.

On every model call the tool lists the visible artifacts in the
instruction. When the model calls `load_artifacts` with some names, the
next model request carries those artifacts' contents right after the
function response. The contents are added to that request only, not to
the session, so the model has to load them again in later turns.

Before an artifact is sent, it is made safe for the model: text and
text-like data (`text/*`, JSON, CSV, XML) become text; images, audio,
video and PDFs are sent as inline data; other binary data is replaced by a
short description. Requires an artifact service on the runner.

**Methods**{ .api-part }

### `new` { #LoadArtifactsTool.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

The tool.

**Implements:** [`Tool`](#Tool), `Clone`, `Copy`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.LoadArtifactsTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/artifacts.rs){ .api-meta }

## `LoadMemoryTool` { #LoadMemoryTool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LoadMemoryTool;</code></pre>

A tool named `load_memory` that searches the user's memory with a query
the model chooses, as ADK's `load_memory` does.

Also tells the model, in its instruction, that it has memory. Requires a
memory service on the runner.

**Methods**{ .api-part }

### `new` { #LoadMemoryTool.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

The tool.

**Implements:** [`Tool`](#Tool), `Clone`, `Copy`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.LoadMemoryTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/memory.rs){ .api-meta }

## `PreloadMemoryTool` { #PreloadMemoryTool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> PreloadMemoryTool;</code></pre>

Searches memory with the user's message before every model call and adds
the results to the request as context, as ADK's `preload_memory` does.

The model never calls this tool; it is not declared. Memories go into a
user-role message placed just before the user's message, inside
`<PAST_CONVERSATIONS>` tags. Requires a memory service on the runner; a
failing search is skipped rather than failing the turn.

**Methods**{ .api-part }

### `new` { #PreloadMemoryTool.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

The tool.

**Implements:** [`Tool`](#Tool), `Clone`, `Copy`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.PreloadMemoryTool.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/memory.rs){ .api-meta }

## `ToolConfirmation` { #ToolConfirmation }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> ToolConfirmation {
    <b>pub</b> hint: String,
    <b>pub</b> confirmed: bool,
    <b>pub</b> payload: Option&lt;Value&gt;,
}</code></pre>

A request to confirm a tool call, or the user's answer to it.

```rust
use adkit::tool::ToolConfirmation;

let question = ToolConfirmation::request("Send 40 invoices?");
let answer = ToolConfirmation::answer(true);
assert!(!question.confirmed && answer.confirmed);
```

**Fields**{ .api-part }

<span id="ToolConfirmation.hint"></span>`hint: String`
:   What the user is asked.

<span id="ToolConfirmation.confirmed"></span>`confirmed: bool`
:   Whether the user agreed.

<span id="ToolConfirmation.payload"></span>`payload: Option<Value>`
:   Data shown with the question, or sent with the answer.

**Methods**{ .api-part }

### `request` { #ToolConfirmation.request }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> request(hint: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A question for the user.

### `answer` { #ToolConfirmation.answer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> answer(confirmed: bool) -&gt; <b>Self</b></code></pre>

An answer: `true` lets the tool run.

### `with_payload` { #ToolConfirmation.with_payload }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_payload(<b>self</b>, payload: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

Adds data.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/struct.ToolConfirmation.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/confirmation.rs){ .api-meta }

## `REQUEST_CONFIRMATION_FUNCTION` { #REQUEST_CONFIRMATION_FUNCTION }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> REQUEST_CONFIRMATION_FUNCTION: &amp;str = "adk_request_confirmation";</code></pre>

The function name of the call that asks the user to confirm a tool call,
as in ADK.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/tool/constant.REQUEST_CONFIRMATION_FUNCTION.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/tool/confirmation.rs){ .api-meta }
