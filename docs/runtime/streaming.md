# Streaming and cancellation

## Event streams

Every turn is a stream of events. `Runner::run` returns it as soon as it is
called; nothing runs until you poll it, and every event is stored before the
next one is produced.

## Streaming model output

With `StreamingMode::Sse`, model clients yield the response in fragments as
it is generated. Fragments arrive as events with `partial == true`; they are
passed to you but never stored. The complete response follows as one normal
event.

```rust
--8<-- "tests/snippets/runtime.rs:streaming"
```

`after_model` callbacks see only complete responses; a plugin's `on_event`
sees the fragments too.

## Cancellation

Dropping the stream cancels the turn: the running model request, tools,
sub-agents and graph nodes are dropped with it, and nothing keeps running in
the background. Events already yielded stay stored.

```rust
--8<-- "tests/snippets/runtime.rs:cancel"
```

adkit spawns no tasks of its own, which is what makes this work: everything
a turn does is part of the stream you hold. Agents that start their own
background work can watch `ctx.done()` to stop with the turn.

```rust
--8<-- "tests/snippets/runtime.rs:done"
```

### What stays after a cancelled turn

The session keeps every event that was yielded, and nothing of the rest. If the
turn stopped between a tool call and its result, the next turn still works:
adkit does not send the model a call without an answer. Work a tool finished
outside your process, such as a payment, is not undone.

## Runtimes

The core runs on any async executor. Timers for graph retries and timeouts
use one shared timer thread rather than a runtime's timer. The HTTP-based
model clients use `reqwest`, which needs tokio; the `a2a` server uses axum on
tokio.
