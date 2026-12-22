---
title: adkit::model::gemini
description: "A Model for Gemini, through the Gemini Developer API (API key) or Vertex AI (OAuth access tokens)."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::model::gemini`

<div class="requires" markdown><span>Feature `gemini`</span></div>

A [`Model`](model.md#Model) for Gemini, through the Gemini Developer API (API key) or
Vertex AI (OAuth access tokens).

Uses `…/models/{model}:generateContent` and, for streaming,
`…/models/{model}:streamGenerateContent?alt=sse`. The API key is sent in
the `x-goog-api-key` header, never in the URL; Vertex AI requests send
`Authorization: Bearer <token>` from an [`AccessTokenSource`](#AccessTokenSource).

Requests that fail in passing are retried ([`GeminiBuilder::retry`](#GeminiBuilder.retry)).

Not yet supported: context caching and streamed function-call arguments.

**Guides:** [Gemini and Vertex AI](../../models/gemini.md)

**Uses types from:** [`model`](model.md), [`error`](error.md)

| Traits | |
|---|---|
| [`AccessTokenSource`](#AccessTokenSource) | Supplies OAuth access tokens for Vertex AI requests. |

| Structs | |
|---|---|
| [`Gemini`](#Gemini) | A Gemini model reached through the Gemini Developer API or Vertex AI. |
| [`GeminiBuilder`](#GeminiBuilder) | Builds a [`Gemini`](#Gemini) client. |
| [`StaticToken`](#StaticToken) | A fixed access token, e.g. from `gcloud auth print-access-token`. It is not refreshed. |

## `AccessTokenSource` { #AccessTokenSource }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> AccessTokenSource: Send + Sync + Debug + 'static</code></pre>

Supplies OAuth access tokens for Vertex AI requests.

It is called before every request, so it should cache tokens until they
expire. With the `vertex` feature, [`Gemini::vertex_from_env`](#Gemini.vertex_from_env) uses
Google's Application Default Credentials.

**Required methods**{ .api-part }

### `access_token` { #AccessTokenSource.access_token }

<pre class="api-sig" tabindex="0"><code><b>fn</b> access_token(&amp;<b>self</b>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;String&gt;&gt;</code></pre>

A valid access token.

**Implemented by:** [`StaticToken`](#StaticToken)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/gemini/trait.AccessTokenSource.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/gemini.rs){ .api-meta }

## `Gemini` { #Gemini }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> Gemini { /* private fields */ }</code></pre>

A Gemini model reached through the Gemini Developer API or Vertex AI.

```rust
use adkit::model::{Gemini, LlmRequest, Model};
use adkit::types::Content;
use futures::StreamExt;

let model = Gemini::from_env("gemini-3.8-flash")?;
let mut responses = model.generate(LlmRequest::new([Content::user("Hi!")]));
while let Some(response) = responses.next().await {
    println!("{}", response?.text_content());
}
```

Cloning is cheap and shares the HTTP connection pool.

**Methods**{ .api-part }

### `new` { #Gemini.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(model: <b>impl</b> Into&lt;String&gt;, api_key: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A client for `model` (e.g. `"gemini-3.8-flash"`) using `api_key`.

### `from_env` { #Gemini.from_env }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_env(model: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A client for `model` reading the key from `GOOGLE_API_KEY` or, if that
is unset or empty, `GEMINI_API_KEY`.

### `builder` { #Gemini.builder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> builder(model: <b>impl</b> Into&lt;String&gt;) -&gt; <a href="#GeminiBuilder">GeminiBuilder</a></code></pre>

A builder for more options (base URL, timeout, HTTP client).

### `vertex_from_env` { #Gemini.vertex_from_env }

<div class="requires" markdown><span>Feature `vertex`</span></div>

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> vertex_from_env(
    model: <b>impl</b> Into&lt;String&gt;,
    project: <b>impl</b> Into&lt;String&gt;,
    location: <b>impl</b> Into&lt;String&gt;,
) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

A Vertex AI client for `model` in `project` and `location` (e.g.
`"global"` or `"us-central1"`), signed in with Google's Application
Default Credentials (`gcloud auth application-default login`, a
service account key in `GOOGLE_APPLICATION_CREDENTIALS`, or the
metadata server on Google Cloud).

**Implements:** [`Model`](model.md#Model), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/gemini/struct.Gemini.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/gemini.rs){ .api-meta }

## `GeminiBuilder` { #GeminiBuilder }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> GeminiBuilder { /* private fields */ }</code></pre>

Builds a [`Gemini`](#Gemini) client.

**Methods**{ .api-part }

### `api_key` { #GeminiBuilder.api_key }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> api_key(<b>self</b>, key: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the API key (Gemini Developer API).

### `vertex` { #GeminiBuilder.vertex }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> vertex(<b>self</b>, project: <b>impl</b> Into&lt;String&gt;, location: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Uses Vertex AI: the model in `project` and `location` (e.g.
`"global"` or `"us-central1"`). Requires an
[`access_token_source`](#GeminiBuilder.access_token_source).

### `access_token_source` { #GeminiBuilder.access_token_source }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> access_token_source(<b>self</b>, source: <b>impl</b> <a href="#AccessTokenSource">AccessTokenSource</a>) -&gt; <b>Self</b></code></pre>

Sends `Authorization: Bearer <token>` with tokens from `source`
instead of an API key.

### `base_url` { #GeminiBuilder.base_url }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> base_url(<b>self</b>, url: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Overrides the API host (default
`https://generativelanguage.googleapis.com`, or the Vertex AI host
for the location), e.g. for a proxy or a test server.

### `api_version` { #GeminiBuilder.api_version }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> api_version(<b>self</b>, version: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Overrides the API version path segment (default `v1beta`, or `v1`
for Vertex AI).

### `timeout` { #GeminiBuilder.timeout }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> timeout(<b>self</b>, timeout: Duration) -&gt; <b>Self</b></code></pre>

Sets a timeout for each whole request, including reading a stream.
Ignored when [`http_client`](#GeminiBuilder.http_client) is given.

### `retry` { #GeminiBuilder.retry }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> retry(<b>self</b>, policy: <a href="../model/#RetryPolicy">RetryPolicy</a>) -&gt; <b>Self</b></code></pre>

When to send a failed request again. By default up to two retries,
after about 0.5 s and 1 s, of errors that
[may pass](error.md#Error.is_transient). A wait the server asks for
(`retry-after`) is used instead, unless it is longer than the
policy's [`max_delay`](model.md#RetryPolicy.max_delay). A response that has
begun to arrive is never requested again.

[`RetryPolicy::none`](model.md#RetryPolicy.none) turns retries off.

### `http_client` { #GeminiBuilder.http_client }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> http_client(<b>self</b>, client: Client) -&gt; <b>Self</b></code></pre>

Uses a preconfigured HTTP client (proxies, custom TLS, timeouts).

### `build` { #GeminiBuilder.build }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> build(<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#Gemini">Gemini</a>&gt;</code></pre>

Builds the client. Fails if the credentials are missing or
conflicting, or the model, project or location name is invalid.

**Implements:** `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/gemini/struct.GeminiBuilder.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/gemini.rs){ .api-meta }

## `StaticToken` { #StaticToken }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> StaticToken(/* private */);</code></pre>

A fixed access token, e.g. from `gcloud auth print-access-token`. It is
not refreshed.

**Methods**{ .api-part }

### `new` { #StaticToken.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(token: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Wraps `token`.

**Implements:** [`AccessTokenSource`](#AccessTokenSource), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/gemini/struct.StaticToken.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/gemini.rs){ .api-meta }
