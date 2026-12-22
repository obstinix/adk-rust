---
title: adkit::model::anthropic
description: "A Model for Claude, through Anthropic's official Rust SDK (feature anthropic, which needs Rust 1.94.1)."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::model::anthropic`

<div class="requires" markdown><span>Feature `anthropic`</span></div>

A [`Model`](model.md#Model) for Claude, through Anthropic's official Rust SDK
(feature `anthropic`, which needs Rust 1.94.1).

The SDK sends the requests, retries the failures it can retry, and
assembles streamed messages. This module only maps `adkit` types to the
Messages API:

- The system instruction becomes `system`; consecutive contents with the
  same role are merged into one message.
- Function calls become `tool_use` blocks and function responses
  `tool_result` blocks (placed first in their user message, as the API
  requires).
- Thought parts that carry a signature are sent back as `thinking` blocks,
  so thinking survives tool use; thought parts without one are dropped.
  A `redacted_thinking` block becomes an empty thought part that is sent
  back the same way.
- Images (JPEG, PNG, GIF, WebP) and PDFs are sent base64 encoded, or by
  URL for file data; other types are rejected.
- `max_output_tokens` sets `max_tokens`, defaulting to 16 000 (64 000
  when streaming); `stop_sequences` maps directly; a JSON response schema
  becomes `output_config.format`, rewritten to the subset the API enforces
  (the rest moves into descriptions); `thinking_level` sets
  `output_config.effort`; `include_thoughts` asks for adaptive thinking
  with summarized thoughts.
- `temperature`, `top_p`, `top_k`, `seed`, a thinking budget, and a JSON
  MIME type without a schema are rejected: current Claude models do not
  accept them.
- Other API fields can be set through `extra_body`: `cache_control` turns
  on prompt caching for the whole request, for example.

Not supported yet: cache breakpoints on single blocks, citations and
server tools.

**Guides:** [Claude](../../models/claude.md)

**Uses types from:** [`model`](model.md), [`error`](error.md)

| Structs | |
|---|---|
| [`Claude`](#Claude) | A Claude model reached through the Claude API. |

## `Claude` { #Claude }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> Claude { /* private fields */ }</code></pre>

A Claude model reached through the Claude API.

```rust
use adkit::model::anthropic::Claude;

// Reads ANTHROPIC_API_KEY (or the other credentials the SDK supports).
let claude = Claude::from_env("claude-opus-5-5")?;
```

Cloning is cheap and shares the SDK client.

**Methods**{ .api-part }

### `from_env` { #Claude.from_env }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_env(model: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A client for `model` with the SDK's credentials from the environment
(`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, or a profile from
`ant auth login`).

### `new` { #Claude.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(model: <b>impl</b> Into&lt;String&gt;, client: Client) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A client for `model` using a configured SDK client (for a base URL,
timeouts, retries, or a cloud platform client).

**Implements:** [`Model`](model.md#Model), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/anthropic/struct.Claude.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/anthropic.rs){ .api-meta }
