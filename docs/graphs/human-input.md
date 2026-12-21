# Human input

A node can stop the workflow to ask the user something. The turn ends, the
workflow's progress is saved in the session, and the user's next message
resumes it where it stopped.

## Asking

```rust
--8<-- "tests/snippets/graphs.rs:human"
```

`NodeOutput::request_input` (or `NodeContext::request_input` for nodes that
build their own events) yields an `adk_request_input` function call marked
long-running, ADK's convention. Its arguments are `interruptId`, `message`
and `payload`, so a client can render the question and its data.

## Answering

The user answers with a function response whose id is the interrupt id. When
exactly one request is open, a plain text reply answers it too:

```rust
--8<-- "tests/snippets/graphs.rs:human-run"
```

A reply that answers no open request fails and leaves the workflow paused, so
the user can try again.

An agent in a node can also stop to [ask about a tool
call](../tools/confirmation.md). The graph pauses in the same way, and the
user answers with `approve()` or `reject()`.

## What happens on resume

| Node setting | On resume |
|---|---|
| default | The answer becomes the node's output and goes to the next nodes (plain and default edges). The node does not run again. |
| `rerun_on_resume` (always on for agent nodes) | The node runs again with the same input; `ctx.resumed_input(id)` returns the answer. |

A node with several open requests resumes once all of them are answered.

## Persistence

The paused run is stored in session state under a key reserved for the
workflow, so it survives a restart with a [persistent session
service](../sessions/persistence.md): a new process with the same session
resumes the workflow. ADK Python and Go rebuild a paused run from the event
history instead; a run paused by adkit can be resumed only by adkit.
