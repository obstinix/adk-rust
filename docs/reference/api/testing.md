---
title: adkit::testing
description: "Test helpers. Enabled with the testing feature."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::testing`

<div class="requires" markdown><span>Feature `testing`</span></div>

Test helpers. Enabled with the `testing` feature.

[`MockModel`](#MockModel) plays back scripted responses and records every request, so
agents can be tested without network access or API keys.

**Guides:** [Testing agents](../../testing/index.md)

**Uses types from:** [`types`](types.md), [`model`](model.md), [`error`](error.md)

| Structs | |
|---|---|
| [`MockModel`](#MockModel) | A [`Model`](model.md#Model) that answers each request with the next scripted turn. |

## `MockModel` { #MockModel }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> MockModel { /* private fields */ }</code></pre>

A [`Model`](model.md#Model) that answers each request with the next scripted turn.

```rust
use adkit::model::{LlmRequest, Model};
use adkit::testing::MockModel;
use adkit::types::Content;
use futures::StreamExt;

let model = MockModel::new("mock").reply_text("Hello!");
let mut out = model.generate(LlmRequest::new([Content::user("Hi")]));
assert_eq!(out.next().await.unwrap()?.text_content(), "Hello!");
assert_eq!(model.requests().len(), 1);
```

Each turn is yielded as scripted, whatever the request's `stream` flag.
When the script runs out, `generate` yields
[`Error::InvalidResponse`](error.md#Error.InvalidResponse). Clones share the script and the recording.

**Methods**{ .api-part }

### `new` { #MockModel.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(name: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A model named `name` with an empty script.

### `reply_text` { #MockModel.reply_text }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reply_text(<b>self</b>, text: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Scripts a turn answering with one complete text response.

### `reply` { #MockModel.reply }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reply(<b>self</b>, response: <a href="../model/#LlmResponse">LlmResponse</a>) -&gt; <b>Self</b></code></pre>

Scripts a turn answering with one complete response.

### `reply_function_call` { #MockModel.reply_function_call }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reply_function_call(<b>self</b>, name: <b>impl</b> Into&lt;String&gt;, args: <a href="../types/#JsonObject">JsonObject</a>) -&gt; <b>Self</b></code></pre>

Scripts a turn in which the model calls one function.

### `reply_streamed_text` { #MockModel.reply_streamed_text }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reply_streamed_text&lt;I, S&gt;(<b>self</b>, chunks: I) -&gt; <b>Self</b>
<b>where</b>
    I: IntoIterator&lt;Item = S&gt;,
    S: Into&lt;String&gt;,</code></pre>

Scripts a streamed turn: one partial response per chunk, then the
aggregated final response, as a real streaming model produces.

### `reply_items` { #MockModel.reply_items }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reply_items(<b>self</b>, items: Vec&lt;<a href="../error/#Result">Result</a>&lt;<a href="../model/#LlmResponse">LlmResponse</a>&gt;&gt;) -&gt; <b>Self</b></code></pre>

Scripts a turn that yields exactly these items.

### `reply_error` { #MockModel.reply_error }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> reply_error(<b>self</b>, error: <a href="../error/#Error">Error</a>) -&gt; <b>Self</b></code></pre>

Scripts a turn that fails with `error`.

### `requests` { #MockModel.requests }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> requests(&amp;<b>self</b>) -&gt; Vec&lt;<a href="../model/#LlmRequest">LlmRequest</a>&gt;</code></pre>

Every request received so far, oldest first.

### `remaining` { #MockModel.remaining }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> remaining(&amp;<b>self</b>) -&gt; usize</code></pre>

Number of scripted turns not yet used.

**Implements:** [`Model`](model.md#Model), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/testing/struct.MockModel.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/testing.rs){ .api-meta }
