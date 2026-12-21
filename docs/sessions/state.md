# State

State is a session's key-value map of JSON values. Agents read it in
instructions, tools and callbacks, and change it through events.

## Scopes

The key's prefix decides who shares it and whether it is stored:

| Prefix | Example | Shared by | Stored |
|---|---|---|---|
| `app:` | `app:discount_code` | every user and session of the application | yes |
| `user:` | `user:language` | every session of one user | yes |
| none | `cart` | this session only | yes |
| `temp:` | `temp:raw_search` | the current invocation only | no |

`app:` state is visible to **all users** of the application: never store
anything personal under it.

## Reading state

- In an instruction: `{cart}`, or `{cart?}` when the key may be missing. See
  [instructions and state](../agents/llm-agents.md#instructions-and-state).
- In a tool or callback: `ctx.state("cart")` returns `Option<Value>`.
- In a graph node: `ctx.state("cart")` on the `NodeContext`.
- From outside a turn: read `session.state` from the
  [session service](index.md#working-with-a-session-service).

The instruction and a tool, together:

```rust
--8<-- "tests/snippets/sessions.rs:state"
```

After "Tea, please" the first model call sees `Cart: `, and the second, once
the tool has run, `Cart: ["tea"]`.

## Changing state

State changes always travel inside an event's `actions.state_delta`; the
session service applies them when it stores the event. This is what keeps a
session's state consistent with its history.

| Where | How |
|---|---|
| tool, callback | `ctx.set_state(key, value)`; recorded on the next event |
| `LlmAgent` | `output_key("key")` stores the final reply's text |
| graph node | `NodeOutput::state(key, value)` |
| custom agent | `ctx.new_event().with_state(key, value)` |
| before a session starts | `CreateSessionRequest::with_state(key, value)` |

Because the runner stores each event before the agent continues, the change
is visible to the very next step.

## Concurrency

Agents running concurrently (in a `ParallelAgent` or a graph fan-out) all
apply their changes; when two write the same key, the later event wins. The
SQL session service stores state one row per key, so sessions that write
different keys of shared `app:` or `user:` state at the same time never
overwrite each other.

## Rules of thumb

- **Values are JSON.** Store ids and small facts; put files in
  [artifacts](artifacts.md).
- **Reads are not checked.** A missing key is `None`, and `{key}` in an
  instruction fails the turn; write `{key?}` for a key that may be missing.
- **Changes to a `Session` you hold are not stored.** Append an event instead.
- **`temp:` keys** last for the turn and are never written, which suits raw
  tool output that a later step of the same turn needs.
