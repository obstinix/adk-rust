---
title: adkit::model
description: "The model layer: the Model trait and its request and response types."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::model`

The model layer: the [`Model`](#Model) trait and its request and response types.

A [`Model`](#Model) turns an [`LlmRequest`](#LlmRequest) into a stream of [`LlmResponse`](#LlmResponse)s:

- With `stream: false` the stream yields exactly one response, with
  `partial == false`.
- With `stream: true` it yields zero or more `partial` fragments as they
  arrive, then exactly one final response (`partial == false`) holding the
  whole aggregated message. Only the final response belongs in history.

Dropping the stream cancels the request.

**Guides:** [Models](../../models/index.md), [Custom models](../../models/custom.md)

**Uses types from:** [`types`](types.md), [`error`](error.md)

**Used by:** [`agent`](agent.md), [`session`](session.md), [`tool`](tool.md), [`model::gemini`](model-gemini.md), [`model::openai`](model-openai.md), [`model::anthropic`](model-anthropic.md), [`graph`](graph.md), [`compaction`](compaction.md), [`plugin`](plugin.md), [`testing`](testing.md)

| Traits | |
|---|---|
| [`Model`](#Model) | A large language model. |

| Structs | |
|---|---|
| [`FinishReason`](#FinishReason) | Why the model stopped. Wraps the provider's string so new values are not an error; compare with the associated constants. |
| [`FunctionDeclaration`](#FunctionDeclaration) | A function the model may call. |
| [`GenerateConfig`](#GenerateConfig) | Sampling and output settings. Unset fields use the provider's defaults. |
| [`LlmRequest`](#LlmRequest) | A request to a [`Model`](#Model). |
| [`LlmResponse`](#LlmResponse) | One response, or one streaming fragment, from a [`Model`](#Model). |
| [`RetryPolicy`](#RetryPolicy) | How often, and how long apart, something that failed is tried again: a [graph node](graph.md#WorkflowBuilder.retry), or a request to a model provider (`GeminiBuilder::retry`, `OpenAiBuilder::retry`). |
| [`StreamAggregator`](#StreamAggregator) | Builds the final response of a streamed generation from its fragments. |
| [`ThinkingConfig`](#ThinkingConfig) | Reasoning settings. |
| [`UsageMetadata`](#UsageMetadata) | Token counts reported by the provider. |

| Type aliases | |
|---|---|
| [`LlmResponseStream`](#LlmResponseStream) | The stream returned by [`Model::generate`](#Model.generate). |

| Re-exports | |
|---|---|
| [`AccessTokenSource`](model-gemini.md#AccessTokenSource) | Supplies OAuth access tokens for Vertex AI requests. |
| [`Gemini`](model-gemini.md#Gemini) | A Gemini model reached through the Gemini Developer API or Vertex AI. |
| [`StaticToken`](model-gemini.md#StaticToken) | A fixed access token, e.g. from `gcloud auth print-access-token`. It is not refreshed. |

## `Model` { #Model }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> Model: Send + Sync + 'static</code></pre>

A large language model.

Implementations must follow the streaming contract described in the
[module documentation](model.md). The trait is object safe, so agents hold
models as `Arc<dyn Model>`.

**Required methods**{ .api-part }

### `name` { #Model.name }

<pre class="api-sig" tabindex="0"><code><b>fn</b> name(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The model's default name, e.g. `"gemini-3.8-flash"`.

### `generate` { #Model.generate }

<pre class="api-sig" tabindex="0"><code><b>fn</b> generate(&amp;<b>self</b>, req: <a href="#LlmRequest">LlmRequest</a>) -&gt; <a href="#LlmResponseStream">LlmResponseStream</a></code></pre>

Sends `req` and returns the response stream. No work happens until the
stream is polled.

**Implemented by:** [`Claude`](model-anthropic.md#Claude), [`Gemini`](model-gemini.md#Gemini), [`MockModel`](testing.md#MockModel), [`OpenAiResponses`](model-openai.md#OpenAiResponses), [`OpenAi`](model-openai.md#OpenAi)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/trait.Model.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `FinishReason` { #FinishReason }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> FinishReason(/* private */);</code></pre>

Why the model stopped. Wraps the provider's string so new values are not
an error; compare with the associated constants.

**Methods**{ .api-part }

### `STOP` { #FinishReason.STOP }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> STOP: &amp;'static str</code></pre>

Natural end of the message or a stop sequence.

### `MAX_TOKENS` { #FinishReason.MAX_TOKENS }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> MAX_TOKENS: &amp;'static str</code></pre>

The token limit was reached.

### `SAFETY` { #FinishReason.SAFETY }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> SAFETY: &amp;'static str</code></pre>

Blocked for safety reasons.

### `MALFORMED_FUNCTION_CALL` { #FinishReason.MALFORMED_FUNCTION_CALL }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> MALFORMED_FUNCTION_CALL: &amp;'static str</code></pre>

The model produced an invalid function call.

### `new` { #FinishReason.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(reason: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Wraps a provider value.

### `as_str` { #FinishReason.as_str }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> as_str(&amp;<b>self</b>) -&gt; &amp;str</code></pre>

The provider value.

### `is_stop` { #FinishReason.is_stop }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_stop(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether this is [`FinishReason::STOP`](#FinishReason.STOP).

**Implements:** `Clone`, `Debug`, `Deserialize<'de>`, `Display`, `Eq`, `Hash`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.FinishReason.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `FunctionDeclaration` { #FunctionDeclaration }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> FunctionDeclaration {
    <b>pub</b> name: String,
    <b>pub</b> description: String,
    <b>pub</b> parameters_json_schema: Option&lt;Value&gt;,
}</code></pre>

A function the model may call.

**Fields**{ .api-part }

<span id="FunctionDeclaration.name"></span>`name: String`
:   Function name: letters, digits, `_` and `-`, at most 64 characters.

<span id="FunctionDeclaration.description"></span>`description: String`
:   What the function does and when to call it.

<span id="FunctionDeclaration.parameters_json_schema"></span>`parameters_json_schema: Option<Value>`
:   JSON Schema of the arguments object. `None` means no arguments.

**Methods**{ .api-part }

### `new` { #FunctionDeclaration.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(name: <b>impl</b> Into&lt;String&gt;, description: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A declaration with no parameters.

### `with_parameters` { #FunctionDeclaration.with_parameters }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_parameters(<b>self</b>, schema: Value) -&gt; <b>Self</b></code></pre>

Sets the JSON Schema of the arguments object.

**Implements:** `Clone`, `Debug`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.FunctionDeclaration.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `GenerateConfig` { #GenerateConfig }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> GenerateConfig {
    <b>pub</b> temperature: Option&lt;f64&gt;,
    <b>pub</b> top_p: Option&lt;f64&gt;,
    <b>pub</b> top_k: Option&lt;u32&gt;,
    <b>pub</b> max_output_tokens: Option&lt;u32&gt;,
    <b>pub</b> stop_sequences: Vec&lt;String&gt;,
    <b>pub</b> seed: Option&lt;i64&gt;,
    <b>pub</b> response_mime_type: Option&lt;String&gt;,
    <b>pub</b> response_json_schema: Option&lt;Value&gt;,
    <b>pub</b> thinking_config: Option&lt;<a href="#ThinkingConfig">ThinkingConfig</a>&gt;,
}</code></pre>

Sampling and output settings. Unset fields use the provider's defaults.

```rust
use adkit::model::GenerateConfig;

let mut config = GenerateConfig::default().temperature(0.2).max_output_tokens(400);
config.stop_sequences = vec!["END".into()];
```

**Fields**{ .api-part }

<span id="GenerateConfig.temperature-field"></span>`temperature: Option<f64>`
:   Randomness, usually 0.0–2.0.

<span id="GenerateConfig.top_p"></span>`top_p: Option<f64>`
:   Nucleus sampling probability mass.

<span id="GenerateConfig.top_k"></span>`top_k: Option<u32>`
:   Sample from the `top_k` most likely tokens.

<span id="GenerateConfig.max_output_tokens-field"></span>`max_output_tokens: Option<u32>`
:   Maximum tokens to generate.

<span id="GenerateConfig.stop_sequences"></span>`stop_sequences: Vec<String>`
:   Stop when any of these strings is generated.

<span id="GenerateConfig.seed"></span>`seed: Option<i64>`
:   Seed for reproducible sampling, where supported.

<span id="GenerateConfig.response_mime_type"></span>`response_mime_type: Option<String>`
:   Output media type, e.g. `"application/json"`.

<span id="GenerateConfig.response_json_schema"></span>`response_json_schema: Option<Value>`
:   JSON Schema the output must follow (with `response_mime_type =
    "application/json"`).

<span id="GenerateConfig.thinking_config"></span>`thinking_config: Option<ThinkingConfig>`
:   Reasoning ("thinking") settings for models that support them.

**Methods**{ .api-part }

### `temperature` { #GenerateConfig.temperature }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> temperature(<b>self</b>, t: f64) -&gt; <b>Self</b></code></pre>

Sets the temperature.

### `max_output_tokens` { #GenerateConfig.max_output_tokens }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> max_output_tokens(<b>self</b>, n: u32) -&gt; <b>Self</b></code></pre>

Sets the maximum number of output tokens.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.GenerateConfig.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `LlmRequest` { #LlmRequest }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> LlmRequest {
    <b>pub</b> model: Option&lt;String&gt;,
    <b>pub</b> system_instruction: Option&lt;<a href="../types/#Content">Content</a>&gt;,
    <b>pub</b> contents: Vec&lt;<a href="../types/#Content">Content</a>&gt;,
    <b>pub</b> tools: Vec&lt;<a href="#FunctionDeclaration">FunctionDeclaration</a>&gt;,
    <b>pub</b> config: <a href="#GenerateConfig">GenerateConfig</a>,
    <b>pub</b> stream: bool,
    <b>pub</b> extra_body: <a href="../types/#JsonObject">JsonObject</a>,
}</code></pre>

A request to a [`Model`](#Model).

**Fields**{ .api-part }

<span id="LlmRequest.model"></span>`model: Option<String>`
:   Overrides the model's default name for this request.

<span id="LlmRequest.system_instruction"></span>`system_instruction: Option<Content>`
:   System instruction.

<span id="LlmRequest.contents"></span>`contents: Vec<Content>`
:   The conversation so far, oldest first.

<span id="LlmRequest.tools"></span>`tools: Vec<FunctionDeclaration>`
:   Functions the model may call.

<span id="LlmRequest.config"></span>`config: GenerateConfig`
:   Sampling and output settings.

<span id="LlmRequest.stream"></span>`stream: bool`
:   Whether to stream partial responses.

<span id="LlmRequest.extra_body"></span>`extra_body: JsonObject`
:   Provider-specific fields merged into the top level of the request body
    (for Gemini, e.g. `safetySettings` or `toolConfig`). Keys set here
    override the fields `adkit` writes.

**Methods**{ .api-part }

### `new` { #LlmRequest.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(contents: <b>impl</b> IntoIterator&lt;Item = <a href="../types/#Content">Content</a>&gt;) -&gt; <b>Self</b></code></pre>

A request with the given conversation and default settings.

### `with_system_instruction` { #LlmRequest.with_system_instruction }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_system_instruction(<b>self</b>, text: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the system instruction from text.

### `with_tool` { #LlmRequest.with_tool }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_tool(<b>self</b>, tool: <a href="#FunctionDeclaration">FunctionDeclaration</a>) -&gt; <b>Self</b></code></pre>

Adds a function the model may call.

### `with_config` { #LlmRequest.with_config }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_config(<b>self</b>, config: <a href="#GenerateConfig">GenerateConfig</a>) -&gt; <b>Self</b></code></pre>

Sets the generation settings.

### `with_stream` { #LlmRequest.with_stream }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_stream(<b>self</b>, stream: bool) -&gt; <b>Self</b></code></pre>

Enables or disables streaming.

**Implements:** `Clone`, `Debug`, `Default`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.LlmRequest.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `LlmResponse` { #LlmResponse }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> LlmResponse {
    <b>pub</b> content: Option&lt;<a href="../types/#Content">Content</a>&gt;,
    <b>pub</b> partial: bool,
    <b>pub</b> turn_complete: bool,
    <b>pub</b> finish_reason: Option&lt;<a href="#FinishReason">FinishReason</a>&gt;,
    <b>pub</b> error_code: Option&lt;String&gt;,
    <b>pub</b> error_message: Option&lt;String&gt;,
    <b>pub</b> usage_metadata: Option&lt;<a href="#UsageMetadata">UsageMetadata</a>&gt;,
    <b>pub</b> model_version: Option&lt;String&gt;,
}</code></pre>

One response, or one streaming fragment, from a [`Model`](#Model).

A response that reports a model-side problem (safety block, token limit
without output, malformed call) is returned as `Ok` with `error_code`
set, as in ADK; `Err` is reserved for transport and protocol failures.

**Fields**{ .api-part }

<span id="LlmResponse.content"></span>`content: Option<Content>`
:   The generated message, if any.

<span id="LlmResponse.partial"></span>`partial: bool`
:   `true` for a streaming fragment.

<span id="LlmResponse.turn_complete"></span>`turn_complete: bool`
:   Whether the model finished its turn.

<span id="LlmResponse.finish_reason"></span>`finish_reason: Option<FinishReason>`
:   Why generation stopped.

<span id="LlmResponse.error_code"></span>`error_code: Option<String>`
:   Model-side error code (e.g. `"SAFETY"`), if the response is an error.

<span id="LlmResponse.error_message"></span>`error_message: Option<String>`
:   Model-side error message.

<span id="LlmResponse.usage_metadata"></span>`usage_metadata: Option<UsageMetadata>`
:   Token counts.

<span id="LlmResponse.model_version"></span>`model_version: Option<String>`
:   The exact model version that answered.

**Methods**{ .api-part }

### `text` { #LlmResponse.text }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> text(text: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A complete model response with a single text part.

### `from_content` { #LlmResponse.from_content }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_content(content: <a href="../types/#Content">Content</a>) -&gt; <b>Self</b></code></pre>

A complete model response with the given content.

### `text_content` { #LlmResponse.text_content }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> text_content(&amp;<b>self</b>) -&gt; String</code></pre>

The concatenated non-thought text of the content.

**Implements:** `Clone`, `Debug`, `Default`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.LlmResponse.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `RetryPolicy` { #RetryPolicy }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> RetryPolicy { /* private fields */ }</code></pre>

How often, and how long apart, something that failed is tried again: a
[graph node](graph.md#WorkflowBuilder.retry), or a request to a
model provider (`GeminiBuilder::retry`, `OpenAiBuilder::retry`).

The delay before retry `n` (counting from 1) is
`initial_delay * backoff_factor^(n-1)`, capped at `max_delay`, then
moved randomly by up to `jitter` times itself in either direction. The
defaults match ADK: 5 attempts in total, 1 s initial delay, 60 s cap,
factor 2, jitter 1.0.

```rust
use adkit::model::RetryPolicy;
use std::time::Duration;

let policy = RetryPolicy::new()
    .max_attempts(3)
    .initial_delay(Duration::from_millis(200))
    .jitter(0.0);
assert_eq!(policy.delay(1), Duration::from_millis(200));
assert_eq!(policy.delay(2), Duration::from_millis(400));
```

**Methods**{ .api-part }

### `new` { #RetryPolicy.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

The default policy.

### `max_attempts` { #RetryPolicy.max_attempts }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> max_attempts(<b>self</b>, n: u32) -&gt; <b>Self</b></code></pre>

Total number of attempts, including the first. 1 or less means no
retries.

### `initial_delay` { #RetryPolicy.initial_delay }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> initial_delay(<b>self</b>, delay: Duration) -&gt; <b>Self</b></code></pre>

Delay before the first retry.

### `max_delay` { #RetryPolicy.max_delay }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> max_delay(<b>self</b>, delay: Duration) -&gt; <b>Self</b></code></pre>

Longest delay between attempts, before jitter.

### `backoff_factor` { #RetryPolicy.backoff_factor }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> backoff_factor(<b>self</b>, factor: f64) -&gt; <b>Self</b></code></pre>

How much longer each delay is than the one before.

### `jitter` { #RetryPolicy.jitter }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> jitter(<b>self</b>, jitter: f64) -&gt; <b>Self</b></code></pre>

Random variation of each delay, as a fraction of it (0 for none).

### `none` { #RetryPolicy.none }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> none() -&gt; <b>Self</b></code></pre>

No retries: one attempt.

### `retry_if` { #RetryPolicy.retry_if }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> retry_if(
    <b>self</b>,
    f: <b>impl</b> Fn(&amp;<a href="../error/#Error">Error</a>) -&gt; bool + Send + Sync + 'static,
) -&gt; <b>Self</b></code></pre>

Retries only errors for which `f` returns `true`.

By default a graph node is retried after every error except
[`Error::Workflow`](error.md#Error.Workflow), which reports a broken graph rule that a rerun
would break again; a model request is retried after errors that
[may pass](error.md#Error.is_transient).

### `delay` { #RetryPolicy.delay }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> delay(&amp;<b>self</b>, failed_attempts: u32) -&gt; Duration</code></pre>

The delay before the retry that follows `failed_attempts` failures.

**Implements:** `Clone`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.RetryPolicy.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/retry.rs){ .api-meta }

## `StreamAggregator` { #StreamAggregator }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> StreamAggregator { /* private fields */ }</code></pre>

Builds the final response of a streamed generation from its fragments.

Feed each fragment to [`process`](#StreamAggregator.process), which marks it partial
and returns it for the caller to yield; then call
[`finish`](#StreamAggregator.finish) for the final response. Consecutive text parts
with the same `thought` flag are merged; function calls and other parts
are kept in order. A thought signature seen on an earlier part is
attached to the next function call that has none, as ADK does.

Model providers use this to meet the [`Model`](#Model) streaming
contract.

**Methods**{ .api-part }

### `new` { #StreamAggregator.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

An empty aggregator.

### `process` { #StreamAggregator.process }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> process(&amp;<b>mut</b> <b>self</b>, fragment: <a href="#LlmResponse">LlmResponse</a>) -&gt; <a href="#LlmResponse">LlmResponse</a></code></pre>

Records a fragment and returns it marked `partial`.

### `finish` { #StreamAggregator.finish }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> finish(<b>self</b>) -&gt; Option&lt;<a href="#LlmResponse">LlmResponse</a>&gt;</code></pre>

The final aggregated response, or `None` if no fragment was seen.

Error fields of the last fragment are kept unless the stream finished
with [`FinishReason::STOP`](#FinishReason.STOP).

**Implements:** `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.StreamAggregator.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/aggregator.rs){ .api-meta }

## `ThinkingConfig` { #ThinkingConfig }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> ThinkingConfig {
    <b>pub</b> include_thoughts: Option&lt;bool&gt;,
    <b>pub</b> thinking_budget: Option&lt;i32&gt;,
    <b>pub</b> thinking_level: Option&lt;String&gt;,
}</code></pre>

Reasoning settings.

**Fields**{ .api-part }

<span id="ThinkingConfig.include_thoughts"></span>`include_thoughts: Option<bool>`
:   Return thought summaries as `thought` parts.

<span id="ThinkingConfig.thinking_budget"></span>`thinking_budget: Option<i32>`
:   Token budget for thinking (`0` disables it where allowed).

<span id="ThinkingConfig.thinking_level"></span>`thinking_level: Option<String>`
:   How much to reason, e.g. `"LOW"`, `"MEDIUM"` or `"HIGH"`: Gemini 3 and
    later use this instead of a budget. Which levels exist depends on the
    model.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `Eq`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.ThinkingConfig.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `UsageMetadata` { #UsageMetadata }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> UsageMetadata {
    <b>pub</b> prompt_token_count: Option&lt;u32&gt;,
    <b>pub</b> candidates_token_count: Option&lt;u32&gt;,
    <b>pub</b> thoughts_token_count: Option&lt;u32&gt;,
    <b>pub</b> cached_content_token_count: Option&lt;u32&gt;,
    <b>pub</b> total_token_count: Option&lt;u32&gt;,
}</code></pre>

Token counts reported by the provider.

**Fields**{ .api-part }

<span id="UsageMetadata.prompt_token_count"></span>`prompt_token_count: Option<u32>`
:   Tokens in the prompt.

<span id="UsageMetadata.candidates_token_count"></span>`candidates_token_count: Option<u32>`
:   Tokens in the generated candidates.

<span id="UsageMetadata.thoughts_token_count"></span>`thoughts_token_count: Option<u32>`
:   Tokens spent on thinking.

<span id="UsageMetadata.cached_content_token_count"></span>`cached_content_token_count: Option<u32>`
:   Prompt tokens served from cache.

<span id="UsageMetadata.total_token_count"></span>`total_token_count: Option<u32>`
:   Total tokens billed.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `Eq`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/struct.UsageMetadata.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }

## `LlmResponseStream` { #LlmResponseStream }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>type</b> LlmResponseStream = BoxStream&lt;'static, <a href="../error/#Result">Result</a>&lt;<a href="#LlmResponse">LlmResponse</a>&gt;&gt;;</code></pre>

The stream returned by [`Model::generate`](#Model.generate).

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/model/type.LlmResponseStream.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/model/mod.rs){ .api-meta }
