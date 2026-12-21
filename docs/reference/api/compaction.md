---
title: adkit::compaction
description: "Event compaction: summarizing old events so long sessions stay within the model's context, as ADK's sliding-window compaction does."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::compaction`

Event compaction: summarizing old events so long sessions stay within the
model's context, as ADK's sliding-window compaction does.

With a [`CompactionConfig`](#CompactionConfig) on the [`Runner`](runner.md#Runner),
after each invocation the runner checks whether `interval` new
invocations have completed since the last summary. If so, it asks the
[`EventsSummarizer`](#EventsSummarizer) to summarize those invocations, plus the `overlap`
invocations before them, and appends a summary event (author `user`, no
content, the summary in
[`EventActions::compaction`](session.md#EventActions.compaction)).

The raw events stay in the session. When an LLM agent builds its
history, each summary replaces the events it covers and appears as the
agent's own earlier message; a summary contained in a later one is
ignored.

With `interval = 2` and `overlap = 1`, invocations 1–2 are summarized
together; invocation 3 alone triggers nothing; after invocation 4 the
next summary covers invocations 2–4.

A window never ends between a function call and its response: it is cut
back to the longest prefix with no call left unanswered. Compaction is
best effort: if summarizing fails, the failure is logged with `tracing`
and the turn's events are unaffected.

Not yet supported: ADK's token-threshold trigger, its check that a new
summary would actually be shorter than what it replaces, and recovery of
long-running tool calls whose response arrives after compaction.

**Guides:** [Compaction](../../sessions/compaction.md)

**Uses types from:** [`session`](session.md), [`types`](types.md), [`model`](model.md), [`error`](error.md)

**Used by:** [`runner`](runner.md)

| Traits | |
|---|---|
| [`EventsSummarizer`](#EventsSummarizer) | Turns a run of events into a summary. |

| Structs | |
|---|---|
| [`CompactionConfig`](#CompactionConfig) | When and how the runner compacts a session. |
| [`LlmEventSummarizer`](#LlmEventSummarizer) | Summarizes events with a language model, using ADK's summarization prompt by default. |
| [`Summary`](#Summary) | A summary returned by an [`EventsSummarizer`](#EventsSummarizer). |

## `EventsSummarizer` { #EventsSummarizer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> EventsSummarizer: Send + Sync + 'static</code></pre>

Turns a run of events into a summary.

**Required methods**{ .api-part }

### `summarize` { #EventsSummarizer.summarize }

<pre class="api-sig" tabindex="0"><code><b>fn</b> summarize&lt;'a&gt;(&amp;'a <b>self</b>, events: &amp;'a [<a href="../session/#Event">Event</a>]) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="#Summary">Summary</a>&gt;&gt;&gt;</code></pre>

Summarizes `events`, or returns `Ok(None)` to skip this compaction.

**Implemented by:** [`LlmEventSummarizer`](#LlmEventSummarizer)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/compaction/trait.EventsSummarizer.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/compaction.rs){ .api-meta }

## `CompactionConfig` { #CompactionConfig }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> CompactionConfig { /* private fields */ }</code></pre>

When and how the runner compacts a session.

```rust
use adkit::agent::LlmAgent;
use adkit::compaction::{CompactionConfig, LlmEventSummarizer};
use adkit::runner::Runner;

// Every 10 turns, summarize them together with the 2 turns before.
let compaction = CompactionConfig::new(10, 2, LlmEventSummarizer::new(small_model))?;
let agent = LlmAgent::builder("assistant").model(model).build()?;
let runner = Runner::builder("app", agent).compaction(compaction).build()?;
```

**Methods**{ .api-part }

### `new` { #CompactionConfig.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(
    interval: usize,
    overlap: usize,
    summarizer: <b>impl</b> <a href="#EventsSummarizer">EventsSummarizer</a>,
) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

Summarize after every `interval` new invocations, including the
`overlap` invocations before them for continuity. Fails if
`interval` is 0.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/compaction/struct.CompactionConfig.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/compaction.rs){ .api-meta }

## `LlmEventSummarizer` { #LlmEventSummarizer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> LlmEventSummarizer { /* private fields */ }</code></pre>

Summarizes events with a language model, using ADK's summarization
prompt by default.

**Methods**{ .api-part }

### `new` { #LlmEventSummarizer.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(model: <b>impl</b> <a href="../model/#Model">Model</a>) -&gt; <b>Self</b></code></pre>

A summarizer using `model`.

### `shared` { #LlmEventSummarizer.shared }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared(model: Arc&lt;<b>dyn</b> <a href="../model/#Model">Model</a>&gt;) -&gt; <b>Self</b></code></pre>

A summarizer using a shared model.

### `with_prompt_template` { #LlmEventSummarizer.with_prompt_template }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_prompt_template(<b>self</b>, template: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

Replaces the prompt. `{conversation_history}` is replaced with the
formatted events; fails if the template does not contain it.

**Implements:** [`EventsSummarizer`](#EventsSummarizer), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/compaction/struct.LlmEventSummarizer.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/compaction.rs){ .api-meta }

## `Summary` { #Summary }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> Summary {
    <b>pub</b> content: <a href="../types/#Content">Content</a>,
    <b>pub</b> usage_metadata: Option&lt;<a href="../model/#UsageMetadata">UsageMetadata</a>&gt;,
}</code></pre>

A summary returned by an [`EventsSummarizer`](#EventsSummarizer).

**Fields**{ .api-part }

<span id="Summary.content"></span>`content: Content`
:   The summary text (or other content).

<span id="Summary.usage_metadata"></span>`usage_metadata: Option<UsageMetadata>`
:   Tokens spent producing it, if known.

**Methods**{ .api-part }

### `new` { #Summary.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(content: <a href="../types/#Content">Content</a>) -&gt; <b>Self</b></code></pre>

A summary with the given content.

**Implements:** `Clone`, `Debug`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/compaction/struct.Summary.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/compaction.rs){ .api-meta }
