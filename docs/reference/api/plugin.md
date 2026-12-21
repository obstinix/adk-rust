---
title: adkit::plugin
description: "Plugins: runner-wide hooks into every agent, model call and tool call."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::plugin`

Plugins: runner-wide hooks into every agent, model call and tool call.

A [`Plugin`](#Plugin) is registered on the [`Runner`](runner.md#Runner) and
applies to every agent it runs. Plugins use the same hook points as agent
callbacks and run **before** them. For each hook, plugins run in the order
they were added; the first plugin that returns a value (or `Respond`)
decides the outcome, and the remaining plugins and the agent's own
callbacks for that hook are skipped, as in ADK.

Every method has a default that does nothing, so a plugin implements only
the hooks it needs. A plugin error fails the run.

```rust
use adkit::plugin::Plugin;
use adkit::prelude::*;
use futures::future::BoxFuture;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts model calls across all agents.
#[derive(Default)]
struct CallCounter(AtomicUsize);

impl Plugin for CallCounter {
    fn name(&self) -> &str {
        "call_counter"
    }

    fn before_model(
        &self,
        _ctx: CallbackContext,
        request: adkit::model::LlmRequest,
    ) -> BoxFuture<'_, Result<BeforeModel>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(BeforeModel::Continue(request)) })
    }
}
```

**Guides:** [Plugins](../../runtime/plugins.md)

**Uses types from:** [`agent`](agent.md), [`session`](session.md), [`types`](types.md), [`model`](model.md), [`error`](error.md)

**Used by:** [`runner`](runner.md)

| Traits | |
|---|---|
| [`Plugin`](#Plugin) | Runner-wide hooks. See the [module documentation](plugin.md). |

## `Plugin` { #Plugin }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Plugin: Send + Sync + 'static</code></pre>

Runner-wide hooks. See the [module documentation](plugin.md).

**Required methods**{ .api-part }

### `name` { #Plugin.name }

<pre class="api-sig" tabindex="0"><code><b>fn</b> name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

A unique name for the plugin.

**Provided methods**{ .api-part }

### `on_user_message` { #Plugin.on_user_message }

<pre class="api-sig" tabindex="0"><code><b>fn</b> on_user_message(
    &amp;<b>self</b>,
    ctx: <a href="../agent/#InvocationContext">InvocationContext</a>,
    message: <a href="../types/#Content">Content</a>,
) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt;</code></pre>

Called with the user's message before it is stored. Returning content
replaces the message.

### `before_run` { #Plugin.before_run }

<pre class="api-sig" tabindex="0"><code><b>fn</b> before_run(&amp;<b>self</b>, ctx: <a href="../agent/#InvocationContext">InvocationContext</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt;</code></pre>

Called before any agent runs. Returning content skips the agents: the
content is stored as an event authored by `"model"` and the turn ends.

### `on_event` { #Plugin.on_event }

<pre class="api-sig" tabindex="0"><code><b>fn</b> on_event(&amp;<b>self</b>, ctx: <a href="../agent/#InvocationContext">InvocationContext</a>, event: <a href="../session/#Event">Event</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../session/#Event">Event</a>&gt;&gt;&gt;</code></pre>

Called for every event an agent produces, before it is stored and
yielded (partial events included). Returning an event replaces it.

### `after_run` { #Plugin.after_run }

<pre class="api-sig" tabindex="0"><code><b>fn</b> after_run(&amp;<b>self</b>, ctx: <a href="../agent/#InvocationContext">InvocationContext</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;()&gt;&gt;</code></pre>

Called after the agents finish, when the turn completes without an
error. Not called when the event stream is dropped early.

### `before_agent` { #Plugin.before_agent }

<pre class="api-sig" tabindex="0"><code><b>fn</b> before_agent(&amp;<b>self</b>, ctx: <a href="../agent/#CallbackContext">CallbackContext</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt;</code></pre>

Called before each agent; same meaning as
[`LlmAgentBuilder::before_agent`](agent.md#LlmAgentBuilder.before_agent).

### `after_agent` { #Plugin.after_agent }

<pre class="api-sig" tabindex="0"><code><b>fn</b> after_agent(&amp;<b>self</b>, ctx: <a href="../agent/#CallbackContext">CallbackContext</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../types/#Content">Content</a>&gt;&gt;&gt;</code></pre>

Called after each agent; same meaning as
[`LlmAgentBuilder::after_agent`](agent.md#LlmAgentBuilder.after_agent).

### `before_model` { #Plugin.before_model }

<pre class="api-sig" tabindex="0"><code><b>fn</b> before_model(&amp;<b>self</b>, ctx: <a href="../agent/#CallbackContext">CallbackContext</a>, request: <a href="../model/#LlmRequest">LlmRequest</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;<a href="../agent/#BeforeModel">BeforeModel</a>&gt;&gt;</code></pre>

Called before each model call; may modify the request or answer in the
model's place.

### `after_model` { #Plugin.after_model }

<pre class="api-sig" tabindex="0"><code><b>fn</b> after_model(&amp;<b>self</b>, ctx: <a href="../agent/#CallbackContext">CallbackContext</a>, response: <a href="../model/#LlmResponse">LlmResponse</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../model/#LlmResponse">LlmResponse</a>&gt;&gt;&gt;</code></pre>

Called on each complete model response. Returning a response replaces
it and skips the agent's after-model callbacks.

### `on_model_error` { #Plugin.on_model_error }

<pre class="api-sig" tabindex="0"><code><b>fn</b> on_model_error&lt;'a&gt;(
    &amp;'a <b>self</b>,
    ctx: <a href="../agent/#CallbackContext">CallbackContext</a>,
    error: &amp;'a <a href="../error/#Error">Error</a>,
) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="../model/#LlmResponse">LlmResponse</a>&gt;&gt;&gt;</code></pre>

Called when a model call fails (transport or protocol error).
Returning a response uses it instead of failing the run.

### `before_tool` { #Plugin.before_tool }

<pre class="api-sig" tabindex="0"><code><b>fn</b> before_tool(&amp;<b>self</b>, ctx: <a href="../agent/#ToolContext">ToolContext</a>, call: <a href="../agent/#ToolCall">ToolCall</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;<a href="../agent/#BeforeTool">BeforeTool</a>&gt;&gt;</code></pre>

Called before each tool call; may change the arguments or answer in the
tool's place.

### `after_tool` { #Plugin.after_tool }

<pre class="api-sig" tabindex="0"><code><b>fn</b> after_tool(
    &amp;<b>self</b>,
    ctx: <a href="../agent/#ToolContext">ToolContext</a>,
    call: <a href="../agent/#ToolCall">ToolCall</a>,
    result: Value,
) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;Value&gt;&gt;&gt;</code></pre>

Called after each tool call with its result (for a failed call, the
`{"error": ...}` value). Returning a value replaces the result and
skips the agent's after-tool callbacks.

### `on_tool_error` { #Plugin.on_tool_error }

<pre class="api-sig" tabindex="0"><code><b>fn</b> on_tool_error&lt;'a&gt;(
    &amp;'a <b>self</b>,
    ctx: <a href="../agent/#ToolContext">ToolContext</a>,
    call: <a href="../agent/#ToolCall">ToolCall</a>,
    error: &amp;'a <a href="../error/#Error">Error</a>,
) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;Option&lt;Value&gt;&gt;&gt;</code></pre>

Called when a tool returns an error. Returning a value uses it as the
result; otherwise the model receives `{"error": "..."}`.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/plugin/trait.Plugin.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/plugin.rs){ .api-meta }
