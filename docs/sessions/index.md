# Sessions

A **session** is one conversation between a user and an application: the
ordered events of every turn, and a state map. A `SessionService` stores
sessions; the runner reads and appends to it on every turn.

A session is identified by three strings, its `SessionKey`: the application
name, the user id and the session id.

## Events

Everything that happens in a session is an `Event`: the user's messages, model
responses, tool calls and results, state changes and control signals. Each is
stored once, in order, and never edited. [Events and messages](events.md)
describes their fields and how to read a turn.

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

## A session of your own

Implement `SessionService` to keep sessions somewhere else. `append_event` is
the method that matters: call `apply_event(session, event)`, which updates the
caller's session and drops `temp:` state, then store the event and the state
changes it returns, in one transaction. An event that is already stored must
not be applied twice.

## JSON format

Events and sessions serialize to [ADK's JSON](events.md#json): camelCase fields
and float-seconds timestamps, as ADK Python writes them. Event files written by
ADK Python are read by adkit, and sessions written by adkit are loaded by ADK
Python's own models; both directions are tested in CI.

## In this section

- [Events and messages](events.md) and [State](state.md): what a session holds.
- [Persistent sessions](persistence.md): SQLite and PostgreSQL.
- [Artifacts](artifacts.md): files that belong to a session or user.
- [Memory](memory.md): searching a user's past sessions.
- [Compaction](compaction.md): keeping long sessions within a model's context.
