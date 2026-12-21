---
title: adkit::session
description: "Sessions: the event log and state of one conversation."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::session`

Sessions: the event log and state of one conversation.

A [`Session`](#Session) is identified by `(app_name, user_id, session_id)` and holds
the ordered [`Event`](#Event)s of a conversation plus a key/value state map.
Agents never modify state directly: they put changes in an event's
[`EventActions::state_delta`](#EventActions.state_delta), and [`SessionService::append_event`](#SessionService.append_event) applies
them. Keys are scoped by prefix (see [`StateScope`](#StateScope)):

| Prefix  | Scope | Shared with | Persisted |
|---------|-------|-------------|-----------|
| `app:`  | [`StateScope::App`](#StateScope.App) | every user and session of the app | yes |
| `user:` | [`StateScope::User`](#StateScope.User) | every session of the same user | yes |
| none    | [`StateScope::Session`](#StateScope.Session) | this session only | yes |
| `temp:` | [`StateScope::Temp`](#StateScope.Temp) | this in-memory session object only | **no** |

`app:` state is visible to *all users* of an application. Do not store
per-user data under it.

**Guides:** [Sessions](../../sessions/index.md), [Events](../../sessions/events.md), [State](../../sessions/state.md), [Persistent sessions](../../sessions/persistence.md)

**Uses types from:** [`types`](types.md), [`tool`](tool.md), [`model`](model.md), [`platform`](platform.md), [`error`](error.md)

**Used by:** [`agent`](agent.md), [`runner`](runner.md), [`graph`](graph.md), [`memory`](memory.md), [`compaction`](compaction.md), [`plugin`](plugin.md)

| Traits | |
|---|---|
| [`SessionService`](#SessionService) | Storage for sessions. |

| Structs | |
|---|---|
| [`CreateSessionRequest`](#CreateSessionRequest) | Arguments for [`SessionService::create_session`](#SessionService.create_session). |
| [`Event`](#Event) | One entry in a session's history: a message from the user, a model response, a tool result, or a control signal. |
| [`EventActions`](#EventActions) | Side effects and control signals carried by an [`Event`](#Event). |
| [`EventCompaction`](#EventCompaction) | A summary that stands in for the events between two timestamps when the model's history is built. |
| [`GetSessionRequest`](#GetSessionRequest) | Arguments for [`SessionService::get_session`](#SessionService.get_session). |
| [`InMemorySessionService`](#InMemorySessionService) | Keeps sessions in memory. Data is lost when the value is dropped. |
| [`ListSessionsRequest`](#ListSessionsRequest) | Arguments for [`SessionService::list_sessions`](#SessionService.list_sessions). |
| [`NodeInfo`](#NodeInfo) | Identifies the graph workflow node that produced an [`Event`](#Event). |
| [`Session`](#Session) | One conversation: its events and its state. |
| [`SessionKey`](#SessionKey) | The address of a session. |
| [`SqlSessionService`](#SqlSessionService) | Keeps sessions in a SQL database: SQLite (feature `sqlite`) or PostgreSQL (feature `postgres`). |

| Enums | |
|---|---|
| [`StateScope`](#StateScope) | The scope of a state key, decided by its prefix. |

| Functions | |
|---|---|
| [`apply_event`](#apply_event) | Applies `event` to an in-memory `session` the way every [`SessionService`](#SessionService) must, and returns the event as it should be stored. |

| Type aliases | |
|---|---|
| [`StateDelta`](#StateDelta) | Pending changes to session state, keyed by (possibly scope-prefixed) key. |

| Constants | |
|---|---|
| [`APP_PREFIX`](#APP_PREFIX) | Prefix of application-scoped state keys. |
| [`TEMP_PREFIX`](#TEMP_PREFIX) | Prefix of temporary (never persisted) state keys. |
| [`USER_PREFIX`](#USER_PREFIX) | Prefix of user-scoped state keys. |

## `SessionService` { #SessionService }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>trait</b> SessionService: Send + Sync + 'static</code></pre>

Storage for sessions.

Methods return boxed futures so the trait can be used as
`Arc<dyn SessionService>`.

**Required methods**{ .api-part }

### `create_session` { #SessionService.create_session }

<pre class="api-sig" tabindex="0"><code><b>fn</b> create_session(&amp;<b>self</b>, req: <a href="#CreateSessionRequest">CreateSessionRequest</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;<a href="#Session">Session</a>&gt;&gt;</code></pre>

Creates a session.

Fails with [`Error::SessionAlreadyExists`](error.md#Error.SessionAlreadyExists)
if the id is taken, or [`Error::InvalidArgument`](error.md#Error.InvalidArgument)
if `app_name` or `user_id` is empty.

### `get_session` { #SessionService.get_session }

<pre class="api-sig" tabindex="0"><code><b>fn</b> get_session(&amp;<b>self</b>, req: <a href="#GetSessionRequest">GetSessionRequest</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Option&lt;<a href="#Session">Session</a>&gt;&gt;&gt;</code></pre>

Reads a session, or `Ok(None)` if it does not exist.

### `list_sessions` { #SessionService.list_sessions }

<pre class="api-sig" tabindex="0"><code><b>fn</b> list_sessions(&amp;<b>self</b>, req: <a href="#ListSessionsRequest">ListSessionsRequest</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;Vec&lt;<a href="#Session">Session</a>&gt;&gt;&gt;</code></pre>

Lists sessions with their state but **without events**.

### `delete_session` { #SessionService.delete_session }

<pre class="api-sig" tabindex="0"><code><b>fn</b> delete_session(&amp;<b>self</b>, key: <a href="#SessionKey">SessionKey</a>) -&gt; BoxFuture&lt;'_, <a href="../error/#Result">Result</a>&lt;()&gt;&gt;</code></pre>

Deletes a session. Deleting a missing session is not an error.

### `append_event` { #SessionService.append_event }

<pre class="api-sig" tabindex="0"><code><b>fn</b> append_event&lt;'a&gt;(&amp;'a <b>self</b>, session: &amp;'a <b>mut</b> <a href="#Session">Session</a>, event: <a href="#Event">Event</a>) -&gt; BoxFuture&lt;'a, <a href="../error/#Result">Result</a>&lt;<a href="#Event">Event</a>&gt;&gt;</code></pre>

Appends `event` to `session`, applying its state delta per
[`apply_event`](#apply_event), persists it, and returns the stored event.

Partial events are returned without being stored. Appending an event
equal to one already stored (same id and fields) does nothing, so a
retried call does not apply a delta twice. Fails with
[`Error::SessionNotFound`](error.md#Error.SessionNotFound) if the
session does not exist in the store.

**Implemented by:** [`InMemorySessionService`](#InMemorySessionService), [`SqlSessionService`](#SqlSessionService)

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/trait.SessionService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `CreateSessionRequest` { #CreateSessionRequest }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> CreateSessionRequest {
    <b>pub</b> app_name: String,
    <b>pub</b> user_id: String,
    <b>pub</b> session_id: Option&lt;String&gt;,
    <b>pub</b> state: BTreeMap&lt;String, Value&gt;,
}</code></pre>

Arguments for [`SessionService::create_session`](#SessionService.create_session).

**Fields**{ .api-part }

<span id="CreateSessionRequest.app_name"></span>`app_name: String`
:   Application name. Must not be empty.

<span id="CreateSessionRequest.user_id"></span>`user_id: String`
:   User id. Must not be empty.

<span id="CreateSessionRequest.session_id"></span>`session_id: Option<String>`
:   Session id. Generated when `None` or blank; surrounding whitespace is
    trimmed.

<span id="CreateSessionRequest.state"></span>`state: BTreeMap<String, Value>`
:   Initial state. `app:`/`user:` keys update the shared scopes; `temp:`
    keys are dropped.

**Methods**{ .api-part }

### `new` { #CreateSessionRequest.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(app_name: <b>impl</b> Into&lt;String&gt;, user_id: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A request for a new session with a generated id and empty state.

### `with_session_id` { #CreateSessionRequest.with_session_id }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_session_id(<b>self</b>, session_id: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Uses `session_id` instead of a generated id.

### `with_state` { #CreateSessionRequest.with_state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_state(<b>self</b>, key: <b>impl</b> Into&lt;String&gt;, value: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

Adds an initial state entry.

**Implements:** `Clone`, `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.CreateSessionRequest.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `Event` { #Event }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> Event {
    <b>pub</b> id: String,
    <b>pub</b> invocation_id: String,
    <b>pub</b> author: String,
    <b>pub</b> branch: Option&lt;String&gt;,
    <b>pub</b> timestamp: <a href="../platform/#Timestamp">Timestamp</a>,
    <b>pub</b> content: Option&lt;<a href="../types/#Content">Content</a>&gt;,
    <b>pub</b> partial: bool,
    <b>pub</b> turn_complete: bool,
    <b>pub</b> interrupted: bool,
    <b>pub</b> finish_reason: Option&lt;<a href="../model/#FinishReason">FinishReason</a>&gt;,
    <b>pub</b> usage_metadata: Option&lt;<a href="../model/#UsageMetadata">UsageMetadata</a>&gt;,
    <b>pub</b> model_version: Option&lt;String&gt;,
    <b>pub</b> error_code: Option&lt;String&gt;,
    <b>pub</b> error_message: Option&lt;String&gt;,
    <b>pub</b> custom_metadata: Option&lt;<a href="../types/#JsonObject">JsonObject</a>&gt;,
    <b>pub</b> actions: <a href="#EventActions">EventActions</a>,
    <b>pub</b> long_running_tool_ids: BTreeSet&lt;String&gt;,
    <b>pub</b> output: Option&lt;Value&gt;,
    <b>pub</b> routes: Vec&lt;String&gt;,
    <b>pub</b> node_info: Option&lt;<a href="#NodeInfo">NodeInfo</a>&gt;,
}</code></pre>

One entry in a session's history: a message from the user, a model
response, a tool result, or a control signal.

Every change to an agent's world travels inside an event. State changes are
not written directly; they are recorded in [`EventActions::state_delta`](#EventActions.state_delta)
and applied when the event is appended to the session (see
[`SessionService::append_event`](#SessionService.append_event)).

The JSON form uses ADK's camelCase field names. Fields this version does
not model are ignored when reading.

```rust
use adkit::{Content, Event, platform::Platform};

let event = Event::new(&Platform::system(), "turn-1", "assistant")
    .with_content(Content::model("Your order has shipped."))
    .with_state("order_status", "shipped");

assert_eq!(event.text(), "Your order has shipped.");
assert_eq!(event.actions.state_delta["order_status"], "shipped");
assert!(event.is_final_response());
```

**Fields**{ .api-part }

<span id="Event.id"></span>`id: String`
:   Unique id of this event.

<span id="Event.invocation_id"></span>`invocation_id: String`
:   Id of the invocation (one user turn) that produced this event.

<span id="Event.author"></span>`author: String`
:   `"user"`, or the name of the agent that produced this event.

<span id="Event.branch"></span>`branch: Option<String>`
:   Dot-separated path of agents (e.g. `root.fanout.worker_a`) used to keep
    parallel sub-agents from seeing each other's history.

<span id="Event.timestamp"></span>`timestamp: Timestamp`
:   When the event was created.

<span id="Event.content"></span>`content: Option<Content>`
:   The message carried by the event, if any.

<span id="Event.partial"></span>`partial: bool`
:   `true` for a streaming fragment. Partial events are never persisted.

<span id="Event.turn_complete"></span>`turn_complete: bool`
:   Whether the model finished its turn (streaming responses).

<span id="Event.interrupted"></span>`interrupted: bool`
:   Whether the model's output was interrupted.

<span id="Event.finish_reason"></span>`finish_reason: Option<FinishReason>`
:   Why the model stopped generating.

<span id="Event.usage_metadata"></span>`usage_metadata: Option<UsageMetadata>`
:   Token counts reported by the model.

<span id="Event.model_version"></span>`model_version: Option<String>`
:   The exact model version that produced the content.

<span id="Event.error_code"></span>`error_code: Option<String>`
:   Provider error code, if this event reports a model error.

<span id="Event.error_message"></span>`error_message: Option<String>`
:   Provider error message, if this event reports a model error.

<span id="Event.custom_metadata"></span>`custom_metadata: Option<JsonObject>`
:   Free-form metadata attached by the application.

<span id="Event.actions"></span>`actions: EventActions`
:   Side effects and control signals.

<span id="Event.long_running_tool_ids"></span>`long_running_tool_ids: BTreeSet<String>`
:   Ids of function calls in this event whose tools run in the background.

<span id="Event.output"></span>`output: Option<Value>`
:   The value a graph workflow node produced, passed to the nodes after it.
    See [`graph`](graph.md).

<span id="Event.routes"></span>`routes: Vec<String>`
:   Route values a graph workflow node chose; outgoing edges labelled with
    one of them are followed. See [`graph`](graph.md).

<span id="Event.node_info"></span>`node_info: Option<NodeInfo>`
:   Which graph workflow node produced the event.

**Methods**{ .api-part }

### `new` { #Event.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(
    platform: &amp;<a href="../platform/#Platform">Platform</a>,
    invocation_id: <b>impl</b> Into&lt;String&gt;,
    author: <b>impl</b> Into&lt;String&gt;,
) -&gt; <b>Self</b></code></pre>

An empty event with a fresh id and the current time from `platform`.

### `with_llm_response` { #Event.with_llm_response }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_llm_response(<b>self</b>, response: <a href="../model/#LlmResponse">LlmResponse</a>) -&gt; <b>Self</b></code></pre>

Copies the model output fields of `response` (content, partial,
turn_complete, finish reason, usage, model version, error) into this
event.

### `with_content` { #Event.with_content }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_content(<b>self</b>, content: <a href="../types/#Content">Content</a>) -&gt; <b>Self</b></code></pre>

Sets the content.

### `with_branch` { #Event.with_branch }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_branch(<b>self</b>, branch: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sets the branch.

### `with_partial` { #Event.with_partial }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_partial(<b>self</b>, partial: bool) -&gt; <b>Self</b></code></pre>

Marks the event as a streaming fragment.

### `with_output` { #Event.with_output }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_output(<b>self</b>, output: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

Sets the graph node output (see [`Event::output`](#Event.output)).

### `with_route` { #Event.with_route }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_route(<b>self</b>, route: <b>impl</b> ToString) -&gt; <b>Self</b></code></pre>

Adds a graph route value (see [`Event::routes`](#Event.routes)).

### `route_values` { #Event.route_values }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> route_values(&amp;<b>self</b>) -&gt; Vec&lt;String&gt;</code></pre>

The route values the event chooses: [`Event::routes`](#Event.routes) if set,
otherwise those in [`EventActions::route`](#EventActions.route) (ADK Python's form), with
numbers and booleans as text (`7`, `true`).

### `with_state` { #Event.with_state }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_state(<b>self</b>, key: <b>impl</b> Into&lt;String&gt;, value: <b>impl</b> Into&lt;Value&gt;) -&gt; <b>Self</b></code></pre>

Records a state change to be applied when the event is appended.

### `text` { #Event.text }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> text(&amp;<b>self</b>) -&gt; String</code></pre>

The concatenated text of the content's non-thought text parts.

### `function_calls` { #Event.function_calls }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> function_calls(&amp;<b>self</b>) -&gt; <b>impl</b> Iterator&lt;Item = &amp;<a href="../types/#FunctionCall">FunctionCall</a>&gt;</code></pre>

The function calls in this event's content, in order.

### `function_responses` { #Event.function_responses }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> function_responses(&amp;<b>self</b>) -&gt; <b>impl</b> Iterator&lt;Item = &amp;<a href="../types/#FunctionResponse">FunctionResponse</a>&gt;</code></pre>

The function responses in this event's content, in order.

### `has_trailing_code_execution_result` { #Event.has_trailing_code_execution_result }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> has_trailing_code_execution_result(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the last part of the content is a code execution result,
meaning the model still has to respond to it.

### `is_final_response` { #Event.is_final_response }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_final_response(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether this event is an agent's final, user-facing response for the
turn.

True when summarization is skipped or long-running tools are pending;
when the event reports an error (and is neither partial nor carrying
function calls); or when it has no function calls, no function
responses, is not partial and does not end in a code execution result.
With several agents in one invocation, each may produce one.

### `confirmation_requests` { #Event.confirmation_requests }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> confirmation_requests(&amp;<b>self</b>) -&gt; Vec&lt;<a href="../tool/#ConfirmationRequest">ConfirmationRequest</a>&gt;</code></pre>

The tool calls this event asks the user to confirm. Answer each with
[`ConfirmationRequest::approve`](tool.md#ConfirmationRequest.approve) or
[`reject`](tool.md#ConfirmationRequest.reject) in the next user message.

**Implements:** `Clone`, `Debug`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.Event.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/event.rs){ .api-meta }

## `EventActions` { #EventActions }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> EventActions {
    <b>pub</b> state_delta: <a href="#StateDelta">StateDelta</a>,
    <b>pub</b> artifact_delta: BTreeMap&lt;String, i64&gt;,
    <b>pub</b> skip_summarization: bool,
    <b>pub</b> transfer_to_agent: Option&lt;String&gt;,
    <b>pub</b> escalate: bool,
    <b>pub</b> requested_tool_confirmations: BTreeMap&lt;String, <a href="../tool/#ToolConfirmation">ToolConfirmation</a>&gt;,
    <b>pub</b> compaction: Option&lt;<a href="#EventCompaction">EventCompaction</a>&gt;,
    <b>pub</b> route: Option&lt;Value&gt;,
}</code></pre>

Side effects and control signals carried by an [`Event`](#Event).

**Fields**{ .api-part }

<span id="EventActions.state_delta"></span>`state_delta: StateDelta`
:   State changes to apply when the event is appended.

<span id="EventActions.artifact_delta"></span>`artifact_delta: BTreeMap<String, i64>`
:   Artifacts saved by this event: file name to new version.

<span id="EventActions.skip_summarization"></span>`skip_summarization: bool`
:   If set, the model is not called again to summarize a tool result.

<span id="EventActions.transfer_to_agent"></span>`transfer_to_agent: Option<String>`
:   If set, control passes to the named agent.

<span id="EventActions.escalate"></span>`escalate: bool`
:   If set, the agent asks its parent to stop (e.g. to end a loop).

<span id="EventActions.requested_tool_confirmations"></span>`requested_tool_confirmations: BTreeMap<String, ToolConfirmation>`
:   Tool calls that wait for the user's confirmation, by function call
    id. See [`Event::confirmation_requests`](#Event.confirmation_requests).

<span id="EventActions.compaction"></span>`compaction: Option<EventCompaction>`
:   If set, this event summarizes earlier events (see
    [`compaction`](compaction.md)).

<span id="EventActions.route"></span>`route: Option<Value>`
:   A graph workflow node's route choice as ADK Python records it: a
    string, number or boolean, or a list of them. Graph workflows write
    their route choices both here and to [`Event::routes`](#Event.routes) (ADK Go's
    form), so both runtimes can read them; see [`Event::route_values`](#Event.route_values).

**Methods**{ .api-part }

### `is_empty` { #EventActions.is_empty }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_empty(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether no action is set.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.EventActions.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/event.rs){ .api-meta }

## `EventCompaction` { #EventCompaction }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> EventCompaction {
    <b>pub</b> start_timestamp: <a href="../platform/#Timestamp">Timestamp</a>,
    <b>pub</b> end_timestamp: <a href="../platform/#Timestamp">Timestamp</a>,
    <b>pub</b> compacted_content: <a href="../types/#Content">Content</a>,
}</code></pre>

A summary that stands in for the events between two timestamps when the
model's history is built.

**Fields**{ .api-part }

<span id="EventCompaction.start_timestamp"></span>`start_timestamp: Timestamp`
:   Timestamp of the first summarized event.

<span id="EventCompaction.end_timestamp"></span>`end_timestamp: Timestamp`
:   Timestamp of the last summarized event.

<span id="EventCompaction.compacted_content"></span>`compacted_content: Content`
:   The summary.

**Methods**{ .api-part }

### `new` { #EventCompaction.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(start: <a href="../platform/#Timestamp">Timestamp</a>, end: <a href="../platform/#Timestamp">Timestamp</a>, content: <a href="../types/#Content">Content</a>) -&gt; <b>Self</b></code></pre>

A summary of the events from `start` to `end`, inclusive.

**Implements:** `Clone`, `Debug`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.EventCompaction.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/event.rs){ .api-meta }

## `GetSessionRequest` { #GetSessionRequest }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> GetSessionRequest {
    <b>pub</b> key: <a href="#SessionKey">SessionKey</a>,
    <b>pub</b> num_recent_events: Option&lt;usize&gt;,
    <b>pub</b> after: Option&lt;<a href="../platform/#Timestamp">Timestamp</a>&gt;,
}</code></pre>

Arguments for [`SessionService::get_session`](#SessionService.get_session).

**Fields**{ .api-part }

<span id="GetSessionRequest.key"></span>`key: SessionKey`
:   The session to read.

<span id="GetSessionRequest.num_recent_events-field"></span>`num_recent_events: Option<usize>`
:   Keep only the last `n` events (`Some(0)` returns no events).

<span id="GetSessionRequest.after-field"></span>`after: Option<Timestamp>`
:   Keep only events with `timestamp >= after`.

**Methods**{ .api-part }

### `new` { #GetSessionRequest.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(key: <a href="#SessionKey">SessionKey</a>) -&gt; <b>Self</b></code></pre>

A request for the whole session.

### `num_recent_events` { #GetSessionRequest.num_recent_events }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> num_recent_events(<b>self</b>, n: usize) -&gt; <b>Self</b></code></pre>

Keep only the last `n` events.

### `after` { #GetSessionRequest.after }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> after(<b>self</b>, t: <a href="../platform/#Timestamp">Timestamp</a>) -&gt; <b>Self</b></code></pre>

Keep only events at or after `t`.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.GetSessionRequest.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `InMemorySessionService` { #InMemorySessionService }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> InMemorySessionService { /* private fields */ }</code></pre>

Keeps sessions in memory. Data is lost when the value is dropped.

Suitable for tests, examples and single-process applications. Stored data
is copied in and out, so changing a returned [`Session`](#Session) does not change
what is stored. Sessions are listed in session-id order.

```rust
use adkit::prelude::*;

let sessions = InMemorySessionService::new();
let mut session = sessions
    .create_session(CreateSessionRequest::new("app", "ada").with_state("topic", "tea"))
    .await?;
let event = Event::new(&Platform::system(), "turn-1", "user").with_content(Content::user("Hi"));
sessions.append_event(&mut session, event).await?;

let stored = sessions.get_session(GetSessionRequest::new(session.key())).await?;
assert_eq!(stored, Some(session));
```

**Methods**{ .api-part }

### `new` { #InMemorySessionService.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new() -&gt; <b>Self</b></code></pre>

An empty service using the wall clock and UUID session ids.

### `with_platform` { #InMemorySessionService.with_platform }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_platform(platform: <a href="../platform/#Platform">Platform</a>) -&gt; <b>Self</b></code></pre>

An empty service that takes session ids and times from `platform`.

**Implements:** [`SessionService`](#SessionService), `Debug`, `Default`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.InMemorySessionService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/in_memory.rs){ .api-meta }

## `ListSessionsRequest` { #ListSessionsRequest }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> ListSessionsRequest {
    <b>pub</b> app_name: String,
    <b>pub</b> user_id: Option&lt;String&gt;,
}</code></pre>

Arguments for [`SessionService::list_sessions`](#SessionService.list_sessions).

**Fields**{ .api-part }

<span id="ListSessionsRequest.app_name"></span>`app_name: String`
:   Application name.

<span id="ListSessionsRequest.user_id"></span>`user_id: Option<String>`
:   Restrict to one user; `None` lists every user's sessions.

**Methods**{ .api-part }

### `for_user` { #ListSessionsRequest.for_user }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> for_user(app_name: <b>impl</b> Into&lt;String&gt;, user_id: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sessions of one user of `app_name`.

### `for_app` { #ListSessionsRequest.for_app }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> for_app(app_name: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sessions of every user of `app_name`.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.ListSessionsRequest.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `NodeInfo` { #NodeInfo }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> NodeInfo {
    <b>pub</b> path: String,
}</code></pre>

Identifies the graph workflow node that produced an [`Event`](#Event).

**Fields**{ .api-part }

<span id="NodeInfo.path"></span>`path: String`
:   `"{workflow}/{node}"`.

**Methods**{ .api-part }

### `new` { #NodeInfo.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(path: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Node info with the given path.

**Implements:** `Clone`, `Debug`, `Default`, `Deserialize<'de>`, `Eq`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.NodeInfo.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/event.rs){ .api-meta }

## `Session` { #Session }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>struct</b> Session {
    <b>pub</b> id: String,
    <b>pub</b> app_name: String,
    <b>pub</b> user_id: String,
    <b>pub</b> state: BTreeMap&lt;String, Value&gt;,
    <b>pub</b> events: Vec&lt;<a href="#Event">Event</a>&gt;,
    <b>pub</b> last_update_time: <a href="../platform/#Timestamp">Timestamp</a>,
}</code></pre>

One conversation: its events and its state.

`state` as returned by a [`SessionService`](#SessionService) contains the session's own keys
plus the current `app:` and `user:` keys (with their prefixes).

**Fields**{ .api-part }

<span id="Session.id"></span>`id: String`
:   Session id.

<span id="Session.app_name"></span>`app_name: String`
:   Application name.

<span id="Session.user_id"></span>`user_id: String`
:   User id.

<span id="Session.state"></span>`state: BTreeMap<String, Value>`
:   State visible to this session.

<span id="Session.events"></span>`events: Vec<Event>`
:   Events in the order they were appended.

<span id="Session.last_update_time"></span>`last_update_time: Timestamp`
:   When the session last changed.

**Methods**{ .api-part }

### `key` { #Session.key }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> key(&amp;<b>self</b>) -&gt; <a href="#SessionKey">SessionKey</a></code></pre>

The session's address.

### `confirmation_requests` { #Session.confirmation_requests }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> confirmation_requests(&amp;<b>self</b>) -&gt; Vec&lt;<a href="../tool/#ConfirmationRequest">ConfirmationRequest</a>&gt;</code></pre>

Tool calls the user has been asked to confirm and has not answered,
oldest first. Lets an application show the question again after a
restart.

**Implements:** `Clone`, `Debug`, `Deserialize<'de>`, `PartialEq`, `Serialize`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.Session.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `SessionKey` { #SessionKey }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> SessionKey {
    <b>pub</b> app_name: String,
    <b>pub</b> user_id: String,
    <b>pub</b> session_id: String,
}</code></pre>

The address of a session.

**Fields**{ .api-part }

<span id="SessionKey.app_name"></span>`app_name: String`
:   Application name.

<span id="SessionKey.user_id"></span>`user_id: String`
:   User id.

<span id="SessionKey.session_id"></span>`session_id: String`
:   Session id.

**Methods**{ .api-part }

### `new` { #SessionKey.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(
    app_name: <b>impl</b> Into&lt;String&gt;,
    user_id: <b>impl</b> Into&lt;String&gt;,
    session_id: <b>impl</b> Into&lt;String&gt;,
) -&gt; <b>Self</b></code></pre>

A key from its three parts.

**Implements:** `Clone`, `Debug`, `Eq`, `Hash`, `Ord`, `PartialEq`, `PartialOrd`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.SessionKey.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `SqlSessionService` { #SqlSessionService }

<div class="requires" markdown><span>Feature `sqlite` or `postgres`</span></div>

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> SqlSessionService { /* private fields */ }</code></pre>

Keeps sessions in a SQL database: SQLite (feature `sqlite`) or
PostgreSQL (feature `postgres`).

```rust
use adkit::session::SqlSessionService;

// A SQLite file, created if missing:
let sessions = SqlSessionService::connect("sqlite://sessions.db?mode=rwc").await?;
// Or PostgreSQL:
let sessions = SqlSessionService::connect("postgres://user:pass@localhost/app").await?;
```

[`connect`](#SqlSessionService.connect) creates the tables if they do not exist. They
are named `adk_*`:

- `adk_sessions`: one row per session, with its creation and update
  times;
- `adk_events`: every stored event as JSON, in append order;
- `adk_session_state`, `adk_user_state`, `adk_app_state`: one row per
  state key and scope, so concurrent writers to shared `app:` and `user:`
  state never overwrite each other's other keys.

Appending an event (checking the session, storing the event, its state
delta and the new update time) runs in one transaction. Behaves like
[`InMemorySessionService`](#InMemorySessionService) otherwise;
the same conformance tests run against both.

**Methods**{ .api-part }

### `connect` { #SqlSessionService.connect }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> connect(url: &amp;str) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;</code></pre>

Connects to `url` (`sqlite:` or `postgres:`) and creates the tables
if needed.

SQLite allows one writer at a time, so a SQLite database is used
through a single connection (which also makes `sqlite::memory:`
work); PostgreSQL gets a pool of connections.

### `with_platform` { #SqlSessionService.with_platform }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> with_platform(<b>self</b>, platform: <a href="../platform/#Platform">Platform</a>) -&gt; <b>Self</b></code></pre>

Takes session ids and creation times from `platform` instead of
UUIDs and the wall clock.

### `close` { #SqlSessionService.close }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> close(&amp;<b>self</b>)</code></pre>

Closes the connection pool.

**Implements:** [`SessionService`](#SessionService), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/struct.SqlSessionService.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/sql.rs){ .api-meta }

## `StateScope` { #StateScope }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>enum</b> StateScope {
    App,
    User,
    Session,
    Temp,
}</code></pre>

The scope of a state key, decided by its prefix.

**Variants**{ .api-part }

<span id="StateScope.App"></span>`App`
:   `app:` keys, shared by every user and session of the application.

<span id="StateScope.User"></span>`User`
:   `user:` keys, shared by every session of one user.

<span id="StateScope.Session"></span>`Session`
:   Unprefixed keys, private to one session.

<span id="StateScope.Temp"></span>`Temp`
:   `temp:` keys, visible during the current invocation, never persisted.

**Methods**{ .api-part }

### `of` { #StateScope.of }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> of(key: &amp;str) -&gt; (<a href="#StateScope">StateScope</a>, &amp;str)</code></pre>

Splits `key` into its scope and the key without the prefix.

```rust
use adkit::session::StateScope;
assert_eq!(StateScope::of("user:name"), (StateScope::User, "name"));
assert_eq!(StateScope::of("topic"), (StateScope::Session, "topic"));
```

**Implements:** `Clone`, `Copy`, `Debug`, `Eq`, `Hash`, `PartialEq`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/enum.StateScope.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `apply_event` { #apply_event }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> apply_event(session: &amp;<b>mut</b> <a href="#Session">Session</a>, event: <a href="#Event">Event</a>) -&gt; <a href="#Event">Event</a></code></pre>

Applies `event` to an in-memory `session` the way every
[`SessionService`](#SessionService) must, and returns the event as it should be stored.

- A partial event is returned unchanged and not applied.
- `temp:` keys are written to `session.state` and then removed from the
  returned event's delta, so they are never persisted.
- All other keys are written to `session.state` (with their prefixes),
  the event is pushed onto `session.events`, and
  `session.last_update_time` becomes the event's timestamp.

Implementations of [`SessionService`](#SessionService) call this on the caller's session
and then persist the returned event and its delta.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/fn.apply_event.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `StateDelta` { #StateDelta }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>type</b> StateDelta = BTreeMap&lt;String, Value&gt;;</code></pre>

Pending changes to session state, keyed by (possibly scope-prefixed) key.

See [`StateScope`](#StateScope) for the meaning of the
`app:`, `user:` and `temp:` prefixes.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/type.StateDelta.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/event.rs){ .api-meta }

## `APP_PREFIX` { #APP_PREFIX }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> APP_PREFIX: &amp;str = "app:";</code></pre>

Prefix of application-scoped state keys.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/constant.APP_PREFIX.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `TEMP_PREFIX` { #TEMP_PREFIX }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> TEMP_PREFIX: &amp;str = "temp:";</code></pre>

Prefix of temporary (never persisted) state keys.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/constant.TEMP_PREFIX.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }

## `USER_PREFIX` { #USER_PREFIX }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>const</b> USER_PREFIX: &amp;str = "user:";</code></pre>

Prefix of user-scoped state keys.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/session/constant.USER_PREFIX.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/session/mod.rs){ .api-meta }
