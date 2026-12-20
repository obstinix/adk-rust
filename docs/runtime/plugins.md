# Plugins

A plugin hooks into every agent, model call and tool call of a runner. Use
plugins for concerns that apply across agents: audit logs, policy checks,
metrics, caching.

```rust
--8<-- "tests/snippets/runtime.rs:plugin"
```

## Hooks

| Hook | Runs | Can |
|---|---|---|
| `on_user_message` | when the user's message arrives | replace the message |
| `before_run`, `after_run` | around the whole invocation | end it early with content (before) |
| `on_event` | for each event (fragments included), before it is stored and yielded | replace the event |
| `before_agent`, `after_agent` | around each agent | answer instead of the agent |
| `before_model`, `after_model` | around each model call | change the request or response, or answer instead |
| `on_model_error` | when a model call fails | supply a response instead of failing |
| `before_tool`, `after_tool` | around each tool call | change arguments or results, or answer instead |
| `on_tool_error` | when a tool returns an error | supply a result instead of the error |

Every hook has a default that does nothing, so a plugin implements only
what it needs.

## Order

Plugins run in the order they were added, **before** the agent's own
[callbacks](../agents/callbacks.md). For each hook, the first plugin that
returns a value (or `Respond`) decides the outcome, and the remaining
plugins and callbacks for that hook are skipped, as in ADK. A plugin that
returns `Err` fails the turn.
