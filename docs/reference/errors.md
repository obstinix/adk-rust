# Errors

Every fallible operation returns `adkit::Result<T>`, an alias for
`Result<T, adkit::Error>`. The enum is `#[non_exhaustive]`: match it with a
wildcard arm.

## Handling them

What the application shows depends on who can do something about the error: the
user, time, or you.

```rust
--8<-- "tests/snippets/errors.rs:handle"
```

When you read the event stream yourself, `Err` is always its last item. Events
before it are stored; the user's message among them, so sending the same text
again adds it to the history a second time.

## Variants

| Variant | Meaning | Typical cause |
|---|---|---|
| `SessionNotFound` | The addressed session does not exist. | `auto_create_session(false)` and a new session id |
| `SessionAlreadyExists` | `create_session` with an id already in use. | |
| `InvalidArgument` | A value the API does not accept. | an answer to a call that is not in the session; an invalid agent, tool or node name; a broken graph; a setting the model provider refuses |
| `Serialization` | JSON could not be read or written. | a malformed eval file |
| `Configuration` | Missing or unusable configuration. | no API key; no artifact service; a missing `{key}` in an instruction |
| `Api { provider, status, code, message }` | A provider answered with an HTTP error. | a wrong model name, an expired key, rate limits |
| `Transport` | A request could not be sent or a response read. | network failures, timeouts |
| `InvalidResponse` | A provider returned data adkit could not interpret. | |
| `ModelError { code, message }` | The model answered with an error instead of content. | a safety block; returned by `Runner::ask` |
| `Storage` | A database or the file system failed. | |
| `Node { node, source }` | A graph node failed after any retries. | |
| `Workflow` | A graph rule was broken, or a reply answers no open request. | two outputs from one node |
| `Timeout` | An operation took longer than allowed. | the `timeout` of a graph node |
| `SessionBusy { session_id }` | Another turn is running in the session. | a double click; see [one turn at a time](../runtime/index.md#one-turn-per-session-at-a-time) |
| `InputRequired { agent, requests }` | The agent waits for the user instead of replying. | `Runner::ask` with a tool that [needs approval](../tools/confirmation.md) |
| `LimitExceeded` | A configured limit was reached. | `max_llm_calls` |
| `Other` | An error from your code: a tool, callback or custom agent. | `Error::other(e)` |

`Error::is_transient()` is `true` for errors that may pass: a broken
connection, a timeout, or a provider that is overloaded. Model clients have
[already retried](../models/index.md#retries) by then.

## Your own errors

`Error::other` wraps any error type, or a message. The original stays
reachable:

```rust
--8<-- "tests/snippets/errors.rs:own"
```

`?` does not convert foreign errors on its own; write
`.map_err(adkit::Error::other)?`.

## Errors that do not fail the turn

- A **tool's** error is sent to the model as `{"error": "..."}` and the turn
  continues; see [tool errors](../tools/index.md#errors).
- A **model's** refusal arrives as an event with `error_code` set; the event
  stream continues and `Runner::ask` turns it into `Error::ModelError`.
- A **compaction** failure is logged and the turn is unaffected.

Everything else (a callback, plugin or node error, a failed model request)
ends the turn's stream with the error.

## Answering in place of a failed model

A plugin can turn a failed model call into a reply, for every agent of a runner:

```rust
--8<-- "tests/snippets/errors.rs:fallback"
```

`on_tool_error` does the same for tools. Inside a graph, a [retry
policy](../graphs/retries-and-timeouts.md) runs a failed node again.

## Related

- [Testing](../testing/index.md): `MockModel::reply_error` scripts a failure.
- [Troubleshooting](troubleshooting.md): messages and their causes.
