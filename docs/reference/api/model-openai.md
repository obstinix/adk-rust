---
title: adkit::model::openai
description: "Models behind OpenAI's APIs (feature openai)."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::model::openai`

<div class="requires" markdown><span>Feature `openai`</span></div>

Models behind OpenAI's APIs (feature `openai`).

- [`OpenAiResponses`](#OpenAiResponses) calls OpenAI's own models through the Responses API.
- [`OpenAi`](#OpenAi) calls the chat completions API that OpenAI shares with many
  other servers.

**Chat completions**

[`OpenAi`](#OpenAi) covers OpenAI and the many servers that copy its
`POST /chat/completions` API: Ollama, vLLM, LM Studio, llama.cpp,
OpenRouter, Groq, Together and others. Point [`OpenAiBuilder::base_url`](#OpenAiBuilder.base_url) at
the server's `/v1` URL.

Mapping from `adkit` requests:

- The system instruction becomes a `system` message; function calls become
  `tool_calls`, and function responses become `tool` messages.
- Images, PDFs and WAV/MP3 audio in inline data are sent as data URLs or
  `input_audio`; other inline data is rejected.
- `temperature`, `top_p`, `max_output_tokens` (`max_completion_tokens`
  for OpenAI itself, `max_tokens` for other servers), `stop_sequences`, `seed` and the JSON response settings
  (`response_format`) map directly. `top_k` is sent as `top_k`, which
  OpenAI itself rejects but several local servers accept.
- `thinking_level` is sent as `reasoning_effort`. The other thinking
  settings have no common field and are rejected: set the server's own
  field in `extra_body`.
- Streaming asks for usage with `stream_options.include_usage`.
- `reasoning_content` in responses (DeepSeek, vLLM, Ollama) becomes thought
  parts.

Requests that fail in passing are retried ([`OpenAiBuilder::retry`](#OpenAiBuilder.retry)).

Not supported yet: audio output.

**Guides:** [OpenAI and compatible APIs](../../models/openai.md)

**Uses types from:** [`model`](model.md), [`error`](error.md)

| Structs | |
|---|---|
| [`OpenAi`](#OpenAi) | A model reached through an OpenAI-compatible chat completions API. |
| [`OpenAiBuilder`](#OpenAiBuilder) | Builds an [`OpenAi`](#OpenAi) or [`OpenAiResponses`](#OpenAiResponses) client. |
| [`OpenAiResponses`](#OpenAiResponses) | An OpenAI model reached through the Responses API (`POST /responses`). |

## `OpenAi` { #OpenAi }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> OpenAi { /* private fields */ }</code></pre>

A model reached through an OpenAI-compatible chat completions API.

```rust
use adkit::model::openai::OpenAi;

// OpenAI, with OPENAI_API_KEY set:
let gpt = OpenAi::from_env("gpt-6-luna")?;
// A local Ollama server, which needs no key:
let local = OpenAi::builder("llama3.2")
    .base_url("http://localhost:11434/v1")
    .build()?;
```

Cloning is cheap and shares the HTTP connection pool.

**Methods**{ .api-part }

### `from_env` { #OpenAi.from_env }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_env(model: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A client for `model` that reads the key from `OPENAI_API_KEY` and, if
set, the base URL from `OPENAI_BASE_URL`.

### `builder` { #OpenAi.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(model: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#OpenAiBuilder">OpenAiBuilder</a></code></pre>

A builder for a client for `model`.

**Implements:** [`Model`](model.md#Model), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/openai/struct.OpenAi.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/openai.rs){ .api-meta }

## `OpenAiBuilder` { #OpenAiBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> OpenAiBuilder { /* private fields */ }</code></pre>

Builds an [`OpenAi`](#OpenAi) or [`OpenAiResponses`](#OpenAiResponses) client.

**Methods**{ .api-part }

### `api_key` { #OpenAiBuilder.api_key }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> api_key(<b>self</b>, key: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the API key, sent as `Authorization: Bearer <key>`. Local
servers often need none.

### `base_url` { #OpenAiBuilder.base_url }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> base_url(<b>self</b>, url: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the API's base URL (default `https://api.openai.com/v1`).

### `header` { #OpenAiBuilder.header }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> header(<b>self</b>, name: <b>impl</b> Into&lt;String&gt;, value: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Adds a header to every request (e.g. `OpenAI-Organization`). Values
are redacted in `Debug` output.

### `timeout` { #OpenAiBuilder.timeout }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> timeout(<b>self</b>, timeout: Duration) -&gt; <b>Self</b></code></pre>

Sets a timeout for each whole request, including reading a stream.
Ignored when [`http_client`](#OpenAiBuilder.http_client) is given.

### `retry` { #OpenAiBuilder.retry }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> retry(<b>self</b>, policy: <a href="../model/#RetryPolicy">RetryPolicy</a>) -&gt; <b>Self</b></code></pre>

When to send a failed request again. By default up to two retries,
after about 0.5 s and 1 s, of errors that
[may pass](error.md#Error.is_transient). A wait the server asks for
(`retry-after`) is used instead, unless it is longer than the
policy's [`max_delay`](model.md#RetryPolicy.max_delay). A response that has
begun to arrive is never requested again.

[`RetryPolicy::none`](model.md#RetryPolicy.none) turns retries off.

### `http_client` { #OpenAiBuilder.http_client }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> http_client(<b>self</b>, client: Client) -&gt; <b>Self</b></code></pre>

Uses a preconfigured HTTP client.

### `build` { #OpenAiBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#OpenAi">OpenAi</a>&gt;</code></pre>

Builds a client for the chat completions API. Fails if the model name
is empty.

### `build_responses` { #OpenAiBuilder.build_responses }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build_responses(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#OpenAiResponses">OpenAiResponses</a>&gt;</code></pre>

Builds a client for the Responses API. Fails if the model name is
empty.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/openai/struct.OpenAiBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/openai.rs){ .api-meta }

## `OpenAiResponses` { #OpenAiResponses }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> OpenAiResponses { /* private fields */ }</code></pre>

An OpenAI model reached through the Responses API
(`POST /responses`).

OpenAI's newer reasoning models call tools only through this API, and
keep their reasoning between tool calls and turns. Use
[`OpenAi`](#OpenAi) for servers that offer only chat completions.

```rust
use adkit::model::openai::{OpenAi, OpenAiResponses};

// With OPENAI_API_KEY set:
let gpt = OpenAiResponses::from_env("gpt-6.1-sol")?;
// With the builder's options:
let gpt = OpenAi::builder("gpt-6.1-sol")
    .api_key("sk-...")
    .build_responses()?;
```

**Conversation state**

Requests are sent with `store: false`, so OpenAI keeps no conversation:
the session does. Each reply's output items (encrypted reasoning, message
ids and phases, tool calls) are kept in the `thought_signature` of the
parts they become, and are sent back in order on the next request, as the
API asks. Other model clients leave them out, so a session can change
provider.

**Mapping**

- The system instruction becomes `instructions`; function calls and
  responses become `function_call` and `function_call_output` items,
  matched by `call_id`.
- `thinking_level` sets `reasoning.effort`, and `include_thoughts` asks
  for reasoning summaries, which arrive as thought parts. A thinking
  budget is rejected.
- Messages the model marks as `commentary` (progress notes before the
  answer) arrive as thought parts too, so the reply's text is the answer.
- A JSON response schema becomes `text.format`. It and tool schemas are
  enforced (`strict`) when OpenAI's schema subset can express them
  without changing their meaning, and are guidance otherwise.
- Images and files are sent inline or by URL. Audio is rejected.
- `top_k`, `seed` and `stop_sequences` are rejected: the API has no such
  settings. Its other fields go in `extra_body`.

An answer cut off by the token limit keeps its text and has the finish
reason `MAX_TOKENS`; a refusal is reported with the error code `SAFETY`.

Cloning is cheap and shares the HTTP connection pool.

**Methods**{ .api-part }

### `from_env` { #OpenAiResponses.from_env }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_env(model: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A client for `model` that reads the key from `OPENAI_API_KEY` and, if
set, the base URL from `OPENAI_BASE_URL`.

**Implements:** [`Model`](model.md#Model), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/openai/struct.OpenAiResponses.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/openai/responses.rs){ .api-meta }
