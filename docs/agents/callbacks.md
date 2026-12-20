# Callbacks

Callbacks run at fixed points of an agent's work and can observe, change or
replace what happens there. They are registered on the agent's builder.

| Callback | Runs | Can |
|---|---|---|
| `before_agent` | before the agent starts | return content to answer instead of the agent |
| `after_agent` | after the agent finishes | return content to add a final reply |
| `before_model` | before each model call | change the request, or answer in the model's place |
| `after_model` | after each complete model response | change the response |
| `before_tool` | before each tool call | change the arguments, or return a result instead |
| `after_tool` | after each tool call | change the result |

When several callbacks of one kind are registered, they run in order and the
first that answers wins, as in ADK. A callback that returns `Err` fails the
turn.

## Guard a model call

```rust
--8<-- "tests/snippets/agents.rs:before-model"
```

## Check a tool call

```rust
--8<-- "tests/snippets/agents.rs:before-tool"
```

The model receives `{"error": "amount over the limit"}` as the tool's result
and can explain it to the user.

## State in callbacks

Callbacks receive a `CallbackContext` (tool callbacks, a `ToolContext`):

- `ctx.state(key)` reads [session state](../sessions/state.md).
- `ctx.set_state(key, value)` records a change; it is applied when the next
  event is stored.
- `ctx.save_artifact`, `ctx.load_artifact` and `ctx.search_memory` reach the
  [artifact](../sessions/artifacts.md) and [memory](../sessions/memory.md)
  services.

## Callbacks or plugins

Callbacks belong to one agent. To apply the same hook to every agent a runner
runs (logging, policy, metrics), write a [plugin](../runtime/plugins.md).
Plugins run before agent callbacks.
