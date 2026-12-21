---
title: adkit::evaluation
description: "Agent evaluation against ADK eval sets (feature eval)."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::evaluation`

<div class="requires" markdown><span>Feature `eval`</span></div>

Agent evaluation against ADK eval sets (feature `eval`).

An [`EvalSet`](#EvalSet) holds eval cases: scripted conversations of user messages,
each with the tool calls and final response expected from the agent. An
[`AgentEvaluator`](#AgentEvaluator) replays every case against an agent, in a fresh session
per case, and scores what the agent did with the metrics of an
[`EvalConfig`](#EvalConfig):

- `tool_trajectory_avg_score`: per user message, 1 if the agent's tool
  calls match the expected ones ([`MatchType`](#MatchType)), else 0; averaged.
- `response_match_score`: per user message, ROUGE-1 F-measure of the final
  response against the expected one ([`rouge1`](#rouge1)); averaged.

A metric passes when its score reaches its threshold, and a case passes
when all its metrics pass. The file formats (`*.evalset.json`,
`eval_config.json`) and the defaults (thresholds 1.0 and 0.8) are ADK
Python's, so eval sets recorded with `adk web` can be reused. ADK's other
metrics (LLM-as-judge, rubrics, hallucinations, safety), user simulation
and repeated runs are not supported.

```rust
use adkit::agent::LlmAgent;
use adkit::evaluation::{AgentEvaluator, EvalSet};
use adkit::testing::MockModel;

let set = EvalSet::from_json(r#"{
  "eval_set_id": "greetings",
  "eval_cases": [{
    "eval_id": "hello",
    "conversation": [{
      "user_content": {"role": "user", "parts": [{"text": "Hi!"}]},
      "final_response": {"role": "model", "parts": [{"text": "Hello! How can I help?"}]}
    }]
  }]
}"#)?;
let agent = LlmAgent::builder("greeter")
    .model(MockModel::new("mock").reply_text("Hello! How can I help you?"))
    .build()?;
let result = AgentEvaluator::new(agent).evaluate(&set).await?;
assert!(result.passed(), "{}", result.summary());
```

**Guides:** [Evaluation](../../testing/evaluation.md)

**Uses types from:** [`agent`](agent.md), [`types`](types.md), [`error`](error.md)

| Structs | |
|---|---|
| [`AgentEvaluator`](#AgentEvaluator) | Replays eval cases against an agent and scores them. |
| [`EvalCase`](#EvalCase) | One scripted conversation to replay. |
| [`EvalCaseResult`](#EvalCaseResult) | The result of one eval case. |
| [`EvalConfig`](#EvalConfig) | The metrics to compute and their thresholds (ADK's `eval_config.json`). |
| [`EvalSet`](#EvalSet) | A named collection of eval cases (an ADK `*.evalset.json` file). |
| [`EvalSetResult`](#EvalSetResult) | The results of an eval set. |
| [`IntermediateData`](#IntermediateData) | What happened between a user message and the final response. ADK writes either the tool lists or `invocation_events`; both are read. |
| [`Invocation`](#Invocation) | One user message and what the agent did (or should do) in reply. |
| [`InvocationEvent`](#InvocationEvent) | An event in [`IntermediateData::invocation_events`](#IntermediateData.invocation_events). |
| [`MetricResult`](#MetricResult) | One metric's result for one case. |
| [`RougeScore`](#RougeScore) | Precision, recall and F-measure of ROUGE-1. |
| [`SessionInput`](#SessionInput) | The session a case runs in. |

| Enums | |
|---|---|
| [`Criterion`](#Criterion) | A metric's settings. |
| [`EvalStatus`](#EvalStatus) | Whether an evaluation passed. |
| [`MatchType`](#MatchType) | How actual tool calls are compared with expected ones. |

| Functions | |
|---|---|
| [`rouge1`](#rouge1) | ROUGE-1 of `candidate` against `reference`, tokenized and stemmed as ADK does. |
| [`tool_calls_match`](#tool_calls_match) | Whether the tool calls match, ADK's `TrajectoryEvaluator`. |

| Constants | |
|---|---|
| [`RESPONSE_MATCH_SCORE`](#RESPONSE_MATCH_SCORE) | Name of the response metric. |
| [`TOOL_TRAJECTORY_AVG_SCORE`](#TOOL_TRAJECTORY_AVG_SCORE) | Name of the trajectory metric. |

## `AgentEvaluator` { #AgentEvaluator }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> AgentEvaluator { /* private fields */ }</code></pre>

Replays eval cases against an agent and scores them.

**Methods**{ .api-part }

### `new` { #AgentEvaluator.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(agent: <b>impl</b> <a href="../agent/#Agent">Agent</a>) -&gt; <b>Self</b></code></pre>

An evaluator for `agent` with the default
criteria.

### `shared` { #AgentEvaluator.shared }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> shared(agent: Arc&lt;<b>dyn</b> <a href="../agent/#Agent">Agent</a>&gt;) -&gt; <b>Self</b></code></pre>

An evaluator for an agent that is already shared.

### `config` { #AgentEvaluator.config }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> config(<b>self</b>, config: <a href="#EvalConfig">EvalConfig</a>) -&gt; <b>Self</b></code></pre>

Uses these criteria.

### `evaluate` { #AgentEvaluator.evaluate }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> evaluate(&amp;<b>self</b>, set: &amp;<a href="#EvalSet">EvalSet</a>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#EvalSetResult">EvalSetResult</a>&gt;</code></pre>

Runs and scores every case of `set`, one after another, each in a new
in-memory session.

A case whose run fails is reported as failed with its error; the other
cases still run. Fails only if the agent cannot be run at all.

### `evaluate_case` { #AgentEvaluator.evaluate_case }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> evaluate_case(&amp;<b>self</b>, case: &amp;<a href="#EvalCase">EvalCase</a>) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#EvalCaseResult">EvalCaseResult</a>&gt;</code></pre>

Runs and scores one case.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.AgentEvaluator.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `EvalCase` { #EvalCase }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> EvalCase {
    <b>pub</b> eval_id: String,
    <b>pub</b> conversation: Option&lt;Vec&lt;<a href="#Invocation">Invocation</a>&gt;&gt;,
    <b>pub</b> conversation_scenario: Option&lt;Value&gt;,
    <b>pub</b> session_input: Option&lt;<a href="#SessionInput">SessionInput</a>&gt;,
    <b>pub</b> creation_timestamp: f64,
}</code></pre>

One scripted conversation to replay.

**Fields**{ .api-part }

<span id="EvalCase.eval_id"></span>`eval_id: String`
:   Identifier of the case.

<span id="EvalCase.conversation"></span>`conversation: Option<Vec<Invocation>>`
:   The user messages to send, each with the expected behavior.

<span id="EvalCase.conversation_scenario"></span>`conversation_scenario: Option<Value>`
:   ADK's user-simulation scenario. Not supported: such cases are reported
    as not evaluated.

<span id="EvalCase.session_input"></span>`session_input: Option<SessionInput>`
:   App, user and initial state of the case's session.

<span id="EvalCase.creation_timestamp"></span>`creation_timestamp: f64`
:   When the case was created.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.EvalCase.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `EvalCaseResult` { #EvalCaseResult }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> EvalCaseResult {
    <b>pub</b> eval_id: String,
    <b>pub</b> status: <a href="#EvalStatus">EvalStatus</a>,
    <b>pub</b> metrics: Vec&lt;<a href="#MetricResult">MetricResult</a>&gt;,
    <b>pub</b> actual: Vec&lt;<a href="#Invocation">Invocation</a>&gt;,
    <b>pub</b> error: Option&lt;String&gt;,
}</code></pre>

The result of one eval case.

**Fields**{ .api-part }

<span id="EvalCaseResult.eval_id"></span>`eval_id: String`
:   The case's id.

<span id="EvalCaseResult.status"></span>`status: EvalStatus`
:   Passed when every metric passed.

<span id="EvalCaseResult.metrics"></span>`metrics: Vec<MetricResult>`
:   Each metric's result.

<span id="EvalCaseResult.actual"></span>`actual: Vec<Invocation>`
:   What the agent actually did, one invocation per user message.

<span id="EvalCaseResult.error"></span>`error: Option<String>`
:   Why the case could not be run, if it could not.

**Implements:** `Clone`, `Debug`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.EvalCaseResult.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `EvalConfig` { #EvalConfig }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> EvalConfig { /* private fields */ }</code></pre>

The metrics to compute and their thresholds (ADK's `eval_config.json`).

```rust
use adkit::evaluation::{EvalConfig, MatchType};

let config = EvalConfig::new()
    .tool_trajectory(1.0, MatchType::InOrder)
    .response_match(0.7);
assert_eq!(config.criteria().len(), 2);
```

**Methods**{ .api-part }

### `new` { #EvalConfig.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

A configuration with no metrics.

### `tool_trajectory` { #EvalConfig.tool_trajectory }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_trajectory(<b>self</b>, threshold: f64, match_type: <a href="#MatchType">MatchType</a>) -&gt; <b>Self</b></code></pre>

Adds (or replaces) the trajectory metric.

### `response_match` { #EvalConfig.response_match }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> response_match(<b>self</b>, threshold: f64) -&gt; <b>Self</b></code></pre>

Adds (or replaces) the response metric.

### `criterion` { #EvalConfig.criterion }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> criterion(<b>self</b>, criterion: <a href="#Criterion">Criterion</a>) -&gt; <b>Self</b></code></pre>

Adds or replaces a criterion.

### `criteria` { #EvalConfig.criteria }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> criteria(&amp;<b>self</b>) -&gt; &amp;[<a href="#Criterion">Criterion</a>]</code></pre>

The configured criteria, ordered by metric name.

### `from_json` { #EvalConfig.from_json }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_json(json: &amp;str) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#EvalConfig">EvalConfig</a>&gt;</code></pre>

Parses ADK's `eval_config.json`:
`{"criteria": {"tool_trajectory_avg_score": 1.0, "response_match_score": {"threshold": 0.6}}}`.

A metric may be a bare threshold or an object with `threshold` and,
for the trajectory metric, `match_type` and `ignore_args`. Metrics this
crate does not implement are an error rather than silently skipped.

### `load` { #EvalConfig.load }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> load(path: <b>impl</b> AsRef&lt;Path&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#EvalConfig">EvalConfig</a>&gt;</code></pre>

Reads an `eval_config.json` file.

**Implements:** `Clone`, `Debug`, `Default`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.EvalConfig.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `EvalSet` { #EvalSet }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> EvalSet {
    <b>pub</b> eval_set_id: String,
    <b>pub</b> name: Option&lt;String&gt;,
    <b>pub</b> description: Option&lt;String&gt;,
    <b>pub</b> eval_cases: Vec&lt;<a href="#EvalCase">EvalCase</a>&gt;,
    <b>pub</b> creation_timestamp: f64,
}</code></pre>

A named collection of eval cases (an ADK `*.evalset.json` file).

**Fields**{ .api-part }

<span id="EvalSet.eval_set_id"></span>`eval_set_id: String`
:   Identifier of the set.

<span id="EvalSet.name"></span>`name: Option<String>`
:   Display name.

<span id="EvalSet.description"></span>`description: Option<String>`
:   Description.

<span id="EvalSet.eval_cases"></span>`eval_cases: Vec<EvalCase>`
:   The cases.

<span id="EvalSet.creation_timestamp"></span>`creation_timestamp: f64`
:   When the set was created, in seconds since the Unix epoch.

**Methods**{ .api-part }

### `from_json` { #EvalSet.from_json }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> from_json(json: &amp;str) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#EvalSet">EvalSet</a>&gt;</code></pre>

Parses an eval set from ADK's JSON format.

Both ADK's snake_case and camelCase field names are accepted, as is
content written by ADK Python with snake_case part fields
(`function_call`) and `null` for unset fields.

### `load` { #EvalSet.load }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> load(path: <b>impl</b> AsRef&lt;Path&gt;) -&gt; <a href="../error/#Result">Result</a>&lt;<a href="#EvalSet">EvalSet</a>&gt;</code></pre>

Reads an eval set file.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.EvalSet.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `EvalSetResult` { #EvalSetResult }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> EvalSetResult {
    <b>pub</b> eval_set_id: String,
    <b>pub</b> cases: Vec&lt;<a href="#EvalCaseResult">EvalCaseResult</a>&gt;,
}</code></pre>

The results of an eval set.

**Fields**{ .api-part }

<span id="EvalSetResult.eval_set_id"></span>`eval_set_id: String`
:   The set's id.

<span id="EvalSetResult.cases"></span>`cases: Vec<EvalCaseResult>`
:   One result per case, in order.

**Methods**{ .api-part }

### `passed` { #EvalSetResult.passed }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> passed(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether every case passed.

### `summary` { #EvalSetResult.summary }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> summary(&amp;<b>self</b>) -&gt; String</code></pre>

A plain-text report: one line per case and metric.

**Implements:** `Clone`, `Debug`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.EvalSetResult.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `IntermediateData` { #IntermediateData }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> IntermediateData {
    <b>pub</b> tool_uses: Vec&lt;<a href="../types/#FunctionCall">FunctionCall</a>&gt;,
    <b>pub</b> tool_responses: Vec&lt;<a href="../types/#FunctionResponse">FunctionResponse</a>&gt;,
    <b>pub</b> intermediate_responses: Vec&lt;(String, Vec&lt;<a href="../types/#Part">Part</a>&gt;)&gt;,
    <b>pub</b> invocation_events: Vec&lt;<a href="#InvocationEvent">InvocationEvent</a>&gt;,
}</code></pre>

What happened between a user message and the final response. ADK writes
either the tool lists or `invocation_events`; both are read.

**Fields**{ .api-part }

<span id="IntermediateData.tool_uses"></span>`tool_uses: Vec<FunctionCall>`
:   Tool calls, in order.

<span id="IntermediateData.tool_responses"></span>`tool_responses: Vec<FunctionResponse>`
:   Tool results, in order.

<span id="IntermediateData.intermediate_responses"></span>`intermediate_responses: Vec<(String, Vec<Part>)>`
:   `(author, parts)` of non-final agent messages.

<span id="IntermediateData.invocation_events"></span>`invocation_events: Vec<InvocationEvent>`
:   The events between the user message and the final response, the
    alternative form.

**Methods**{ .api-part }

### `tool_calls` { #IntermediateData.tool_calls }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_calls(&amp;<b>self</b>) -&gt; Vec&lt;&amp;<a href="../types/#FunctionCall">FunctionCall</a>&gt;</code></pre>

The tool calls, from whichever form is present, without framework
calls.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.IntermediateData.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `Invocation` { #Invocation }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> Invocation {
    <b>pub</b> invocation_id: String,
    <b>pub</b> user_content: <a href="../types/#Content">Content</a>,
    <b>pub</b> final_response: Option&lt;<a href="../types/#Content">Content</a>&gt;,
    <b>pub</b> intermediate_data: Option&lt;<a href="#IntermediateData">IntermediateData</a>&gt;,
    <b>pub</b> creation_timestamp: f64,
}</code></pre>

One user message and what the agent did (or should do) in reply.

**Fields**{ .api-part }

<span id="Invocation.invocation_id"></span>`invocation_id: String`
:   Identifier of the invocation.

<span id="Invocation.user_content"></span>`user_content: Content`
:   The user's message.

<span id="Invocation.final_response"></span>`final_response: Option<Content>`
:   The agent's final response.

<span id="Invocation.intermediate_data"></span>`intermediate_data: Option<IntermediateData>`
:   Tool calls and intermediate responses.

<span id="Invocation.creation_timestamp"></span>`creation_timestamp: f64`
:   When the invocation happened.

**Methods**{ .api-part }

### `tool_calls` { #Invocation.tool_calls }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_calls(&amp;<b>self</b>) -&gt; Vec&lt;&amp;<a href="../types/#FunctionCall">FunctionCall</a>&gt;</code></pre>

The tool calls made, without framework calls.

### `final_text` { #Invocation.final_text }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> final_text(&amp;<b>self</b>) -&gt; String</code></pre>

The final response's text (non-thought parts, one per line), as ADK
extracts it for scoring.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.Invocation.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `InvocationEvent` { #InvocationEvent }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> InvocationEvent {
    <b>pub</b> author: String,
    <b>pub</b> content: Option&lt;<a href="../types/#Content">Content</a>&gt;,
}</code></pre>

An event in [`IntermediateData::invocation_events`](#IntermediateData.invocation_events).

**Fields**{ .api-part }

<span id="InvocationEvent.author"></span>`author: String`
:   Who produced it.

<span id="InvocationEvent.content"></span>`content: Option<Content>`
:   Its content.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.InvocationEvent.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `MetricResult` { #MetricResult }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> MetricResult {
    <b>pub</b> metric: String,
    <b>pub</b> threshold: f64,
    <b>pub</b> score: Option&lt;f64&gt;,
    <b>pub</b> per_invocation: Vec&lt;f64&gt;,
    <b>pub</b> status: <a href="#EvalStatus">EvalStatus</a>,
}</code></pre>

One metric's result for one case.

**Fields**{ .api-part }

<span id="MetricResult.metric"></span>`metric: String`
:   The metric's name.

<span id="MetricResult.threshold"></span>`threshold: f64`
:   The threshold.

<span id="MetricResult.score"></span>`score: Option<f64>`
:   The average score, if any invocation was scored.

<span id="MetricResult.per_invocation"></span>`per_invocation: Vec<f64>`
:   The per-invocation scores.

<span id="MetricResult.status"></span>`status: EvalStatus`
:   Pass or fail.

**Implements:** `Clone`, `Debug`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.MetricResult.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `RougeScore` { #RougeScore }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> RougeScore {
    <b>pub</b> precision: f64,
    <b>pub</b> recall: f64,
    <b>pub</b> fmeasure: f64,
}</code></pre>

Precision, recall and F-measure of ROUGE-1.

**Fields**{ .api-part }

<span id="RougeScore.precision"></span>`precision: f64`
:   Share of the candidate's tokens found in the reference.

<span id="RougeScore.recall"></span>`recall: f64`
:   Share of the reference's tokens found in the candidate.

<span id="RougeScore.fmeasure"></span>`fmeasure: f64`
:   Harmonic mean of precision and recall.

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.RougeScore.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/rouge.rs){ .api-meta }

## `SessionInput` { #SessionInput }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> SessionInput {
    <b>pub</b> app_name: String,
    <b>pub</b> user_id: String,
    <b>pub</b> state: BTreeMap&lt;String, Value&gt;,
}</code></pre>

The session a case runs in.

**Fields**{ .api-part }

<span id="SessionInput.app_name"></span>`app_name: String`
:   App name.

<span id="SessionInput.user_id"></span>`user_id: String`
:   User id.

<span id="SessionInput.state"></span>`state: BTreeMap<String, Value>`
:   Initial session state.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/struct.SessionInput.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `Criterion` { #Criterion }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> Criterion {
    ToolTrajectory { threshold: f64, match_type: <a href="#MatchType">MatchType</a>, ignore_args: bool },
    ResponseMatch { threshold: f64 },
}</code></pre>

A metric's settings.

**Variants**{ .api-part }

<span id="Criterion.ToolTrajectory"></span>`ToolTrajectory { threshold: f64, match_type: MatchType, ignore_args: bool }`
:   `tool_trajectory_avg_score`.
    
    - `threshold`: Lowest passing score.
    - `match_type`: How calls are compared.
    - `ignore_args`: Compare tool names only.

<span id="Criterion.ResponseMatch"></span>`ResponseMatch { threshold: f64 }`
:   `response_match_score`.
    
    - `threshold`: Lowest passing score.

**Implements:** `Clone`, `Debug`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/enum.Criterion.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `EvalStatus` { #EvalStatus }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> EvalStatus {
    Passed,
    Failed,
    NotEvaluated,
}</code></pre>

Whether an evaluation passed.

**Variants**{ .api-part }

<span id="EvalStatus.Passed"></span>`Passed`
:   The score reached the threshold.

<span id="EvalStatus.Failed"></span>`Failed`
:   The score is below the threshold, or the run failed.

<span id="EvalStatus.NotEvaluated"></span>`NotEvaluated`
:   Nothing was scored.

**Implements:** `Clone`, `Copy`, `Debug`, `Deserialize<'de>`, `Eq`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/enum.EvalStatus.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `MatchType` { #MatchType }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> MatchType {
    Exact,
    InOrder,
    AnyOrder,
}</code></pre>

How actual tool calls are compared with expected ones.

**Variants**{ .api-part }

<span id="MatchType.Exact"></span>`Exact`
:   The same calls in the same order, nothing more.

<span id="MatchType.InOrder"></span>`InOrder`
:   The expected calls in order, other calls allowed in between.

<span id="MatchType.AnyOrder"></span>`AnyOrder`
:   The expected calls in any order, other calls allowed.

**Implements:** `Clone`, `Copy`, `Debug`, `Default`, `Eq`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/enum.MatchType.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `rouge1` { #rouge1 }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> rouge1(candidate: &amp;str, reference: &amp;str) -&gt; <a href="#RougeScore">RougeScore</a></code></pre>

ROUGE-1 of `candidate` against `reference`, tokenized and stemmed as ADK
does.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/fn.rouge1.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/rouge.rs){ .api-meta }

## `tool_calls_match` { #tool_calls_match }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_calls_match(
    actual: &amp;[&amp;<a href="../types/#FunctionCall">FunctionCall</a>],
    expected: &amp;[&amp;<a href="../types/#FunctionCall">FunctionCall</a>],
    match_type: <a href="#MatchType">MatchType</a>,
    ignore_args: bool,
) -&gt; bool</code></pre>

Whether the tool calls match, ADK's `TrajectoryEvaluator`.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/fn.tool_calls_match.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `RESPONSE_MATCH_SCORE` { #RESPONSE_MATCH_SCORE }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> RESPONSE_MATCH_SCORE: &amp;str = "response_match_score";</code></pre>

Name of the response metric.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/constant.RESPONSE_MATCH_SCORE.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }

## `TOOL_TRAJECTORY_AVG_SCORE` { #TOOL_TRAJECTORY_AVG_SCORE }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> TOOL_TRAJECTORY_AVG_SCORE: &amp;str = "tool_trajectory_avg_score";</code></pre>

Name of the trajectory metric.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/evaluation/constant.TOOL_TRAJECTORY_AVG_SCORE.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/evaluation/mod.rs){ .api-meta }
