# Sessions and events

A **session** is one conversation between a user and an application: the
ordered events of every turn, and a state map. A `SessionService` stores
sessions; the runner reads and appends to it on every turn.

A session is identified by three strings, its `SessionKey`: the application
name, the user id and the session id.

## Events

Everything that happens in a session is an [`Event`](https://obstinix.github.io/adk-rust/api/adkit/session/struct.Event.html):

| Field | Meaning |
|---|---|
| `author` | `"user"` or the name of the agent that produced it |
| `invocation_id` | the turn it belongs to |
| `branch` | the [branch](../get-started/concepts.md#branch) it ran on, for concurrent agents |
| `content` | text, function calls, function responses, files |
| `partial` | a streaming fragment; passed to the caller, never stored |
| `actions` | state changes, artifact versions, transfer, escalation, compaction |
| `error_code`, `error_message` | the model answered with an error |
| `long_running_tool_ids` | calls waiting for an answer, such as a [graph's request for input](../graphs/human-input.md) |
| `output`, `routes`, `node_info` | a graph node's output and route choice |

Helpers make the common questions short: `event.text()`,
`event.function_calls()`, `event.function_responses()` and
`event.is_final_response()`, which tells whether the event is an agent's
answer to show the user.

## Working with a session service

The runner uses the service for you; call it directly to create sessions with
initial state, list a user's sessions, or read a conversation back:

```rust
--8<-- "tests/snippets/sessions.rs:session-service"
```

| Method | Purpose |
|---|---|
| `create_session(req)` | A new session, with an optional id and initial state. |
| `get_session(req)` | A session, optionally only its last `n` events or those after a time. |
| `list_sessions(req)` | An application's sessions, optionally one user's, without their events. |
| `delete_session(key)` | Deletes a session and its events. |
| `append_event(session, event)` | Stores an event and applies its state changes. |

Use `Runner::builder(...).auto_create_session(false)` to make the runner fail
with `Error::SessionNotFound` instead of creating sessions on first use.

## Services

| Service | Feature | Keeps sessions |
|---|---|---|
| `InMemorySessionService` | none | in process memory; lost on exit |
| `SqlSessionService` | `sqlite`, `postgres` | in SQLite or PostgreSQL; see [Persistent sessions](persistence.md) |

Both pass the same conformance test suite, so code written against one works
with the other.

## JSON format

Events and sessions serialize to ADK's JSON: camelCase fields and
float-seconds timestamps, as ADK Python writes them. Event files written by
ADK Python are read by adkit, and sessions written by adkit are loaded by ADK
Python's own models; both directions are tested in CI.
