---
title: adkit::error
description: "The crate-wide error type."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::error`

The crate-wide error type.

Every fallible operation returns [`Result`](#Result). Whether an error is worth
another try is answered by [`Error::is_transient`](#Error.is_transient). Two kinds of failure
do not surface here: a tool's error goes back to the model, and a model's
refusal arrives as an event with
[`error_code`](session.md#Event.error_code) set
([`Runner::ask`](runner.md#Runner.ask) turns it into
[`Error::ModelError`](#Error.ModelError)).

**Guides:** [Errors](../../reference/errors.md)

**Used by:** [`agent`](agent.md), [`runner`](runner.md), [`session`](session.md), [`tool`](tool.md), [`model`](model.md), [`model::gemini`](model-gemini.md), [`model::openai`](model-openai.md), [`model::anthropic`](model-anthropic.md), [`graph`](graph.md), [`artifact`](artifact.md), [`memory`](memory.md), [`compaction`](compaction.md), [`plugin`](plugin.md), [`mcp`](mcp.md), [`a2a`](a2a.md), [`evaluation`](evaluation.md), [`testing`](testing.md), [`telemetry::otel`](telemetry-otel.md)

| Enums | |
|---|---|
| [`Error`](#Error) | Errors returned by `adkit`. |

| Type aliases | |
|---|---|
| [`Result`](#Result) | A specialized [`Result`](https://doc.rust-lang.org/stable/core/result/enum.Result.html) for `adkit` operations. |

## `Error` { #Error }

<pre class="api-sig" tabindex="0"><code>#[non_exhaustive]
<b>pub</b> <b>enum</b> Error {
    SessionNotFound { app_name: String, user_id: String, session_id: String },
    SessionAlreadyExists { app_name: String, user_id: String, session_id: String },
    SessionBusy { session_id: String },
    InputRequired { agent: String, requests: Vec&lt;String&gt; },
    InvalidArgument(String),
    Serialization(Error),
    Configuration(String),
    Api { provider: &amp;'static str, status: u16, code: Option&lt;String&gt;, message: String },
    Transport(Box&lt;<b>dyn</b> Error + Send + Sync&gt;),
    InvalidResponse(String),
    ModelError { code: String, message: Option&lt;String&gt; },
    Storage(Box&lt;<b>dyn</b> Error + Send + Sync&gt;),
    Node { node: String, source: Box&lt;<a href="#Error">Error</a>&gt; },
    Workflow(String),
    Timeout(Duration),
    LimitExceeded(String),
    Other(Box&lt;<b>dyn</b> Error + Send + Sync&gt;),
}</code></pre>

Errors returned by `adkit`.

The enum is `#[non_exhaustive]`: new variants are added as new subsystems
(models, tools, runners) land, so match it with a wildcard arm.

```rust
use adkit::Error;

fn message(error: &Error) -> &'static str {
    match error {
        Error::SessionBusy { .. } => "Still answering your last message.",
        Error::ModelError { .. } => "The model declined to answer.",
        e if e.is_transient() => "Please try again.",
        _ => "Something went wrong.",
    }
}
assert_eq!(message(&Error::other("disk full")), "Something went wrong.");
```

**Variants**{ .api-part }

<span id="Error.SessionNotFound"></span>`SessionNotFound { app_name: String, user_id: String, session_id: String }`
:   The addressed session does not exist.
    
    - `app_name`: Application name of the missing session.
    - `user_id`: User id of the missing session.
    - `session_id`: Id of the missing session.

<span id="Error.SessionAlreadyExists"></span>`SessionAlreadyExists { app_name: String, user_id: String, session_id: String }`
:   A session with the requested id already exists.
    
    - `app_name`: Application name of the existing session.
    - `user_id`: User id of the existing session.
    - `session_id`: Id of the existing session.

<span id="Error.SessionBusy"></span>`SessionBusy { session_id: String }`
:   Another turn is running in this session. See
    [`BusySession`](runner.md#BusySession).
    
    - `session_id`: Id of the busy session.

<span id="Error.InputRequired"></span>`InputRequired { agent: String, requests: Vec<String> }`
:   The agent stopped to wait for the user, so there is no reply yet.
    Returned by [`Runner::ask`](runner.md#Runner.ask); use
    [`Runner::run`](runner.md#Runner.run) to see what it asks.
    
    - `agent`: The agent that waits.
    - `requests`: Ids of the function calls to answer.

<span id="Error.InvalidArgument"></span>`InvalidArgument(String)`
:   An argument failed validation (for example, an empty application name).

<span id="Error.Serialization"></span>`Serialization(Error)`
:   A value could not be serialized to or deserialized from JSON.

<span id="Error.Configuration"></span>`Configuration(String)`
:   Required configuration is missing or invalid (for example, no API key).

<span id="Error.Api"></span>`Api { provider: &'static str, status: u16, code: Option<String>, message: String }`
:   A model provider answered with an error status.
    
    - `provider`: Provider name, e.g. `"gemini"`.
    - `status`: HTTP status code.
    - `code`: Provider-specific status, e.g. `"INVALID_ARGUMENT"`, if given.
    - `message`: Error message from the provider.

<span id="Error.Transport"></span>`Transport(Box<dyn Error + Send + Sync>)`
:   The request could not be sent or the response could not be read
    (connection, TLS, timeout).

<span id="Error.InvalidResponse"></span>`InvalidResponse(String)`
:   A provider returned data `adkit` could not interpret.

<span id="Error.ModelError"></span>`ModelError { code: String, message: Option<String> }`
:   The model answered with an error instead of content (for example, a
    safety block). Returned by convenience APIs such as
    [`Runner::ask`](runner.md#Runner.ask); the event stream reports
    these as events with `error_code` set.
    
    - `code`: Provider error code, e.g. `"SAFETY"`.
    - `message`: Provider error message, if any.

<span id="Error.Storage"></span>`Storage(Box<dyn Error + Send + Sync>)`
:   A storage backend (a database or the file system) failed.

<span id="Error.Node"></span>`Node { node: String, source: Box<Error> }`
:   A graph workflow node failed, after any retries.
    
    - `node`: Name of the node.
    - `source`: Why it failed.

<span id="Error.Workflow"></span>`Workflow(String)`
:   A graph workflow could not continue: a node broke a rule of the graph
    (for example, produced two outputs), or a paused workflow got a reply
    that answers none of its open requests.

<span id="Error.Timeout"></span>`Timeout(Duration)`
:   An operation took longer than allowed.

<span id="Error.LimitExceeded"></span>`LimitExceeded(String)`
:   A configured limit was reached (for example, the number of model calls
    in one invocation).

<span id="Error.Other"></span>`Other(Box<dyn Error + Send + Sync>)`
:   An error raised by application code: a tool, callback or custom agent.

**Methods**{ .api-part }

### `other` { #Error.other }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> other(error: <b>impl</b> Into&lt;Box&lt;<b>dyn</b> Error + Send + Sync&gt;&gt;) -&gt; <b>Self</b></code></pre>

Wraps an application error. Accepts any error type, or a message:
`Error::other("quota reached")`.

### `is_transient` { #Error.is_transient }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> is_transient(&amp;<b>self</b>) -&gt; bool</code></pre>

Whether the same request may succeed later: the provider was
overloaded or failed (HTTP 408, 429, 500, 502, 503, 504 or 529), the
connection broke, or time ran out. A [`Node`](#Error.Node) error is
transient when its cause is. An OpenAI account that is out of credit
or over a spend limit also answers 429, which is not transient.

```rust
use adkit::Error;
use std::time::Duration;

assert!(Error::Timeout(Duration::from_secs(5)).is_transient());
assert!(!Error::InvalidArgument("empty name".into()).is_transient());
```

**Implements:** `Debug`, `Display`, `Error`, `From<Error>`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/error/enum.Error.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/error.rs){ .api-meta }

## `Result` { #Result }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>type</b> Result&lt;T, E = <a href="#Error">Error</a>&gt; = Result&lt;T, E&gt;;</code></pre>

A specialized [`Result`](https://doc.rust-lang.org/stable/core/result/enum.Result.html) for `adkit` operations.

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/error/type.Result.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/error.rs){ .api-meta }
