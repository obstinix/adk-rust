# LLM agents

An [`LlmAgent`](https://obstinix.github.io/adk-rust/api/adkit/agent/struct.LlmAgent.html)
pairs a model with instructions and tools. On each turn it builds a request
from the conversation, calls the model, runs any tools the model asks for,
and repeats until the model answers.

## Build one

```rust
--8<-- "tests/snippets/quickstart.rs:first-agent"
```

The builder's main settings:

| Method | Purpose |
|---|---|
| `model(m)` | The [model](../models/index.md) to call. Required. |
| `instruction(text)` | The system instruction, with `{key}` placeholders from state. |
| `instruction_fn(f)` | An instruction computed per turn by an async function. |
| `description(text)` | What the agent does; other agents read it to decide on transfers. |
| `tool(t)`, `toolset(s)` | [Tools](../tools/index.md) the model may call. |
| `sub_agent(a)` | Agents it may [transfer](multi-agent.md) the conversation to. |
| `generate_config(c)` | Temperature, token limits, JSON output, thinking. |
| `output_key(key)` | Store the final reply's text in session state under `key`. |
| `include_contents(mode)` | `Default` (the whole history) or `None` (the current turn only). |

## Instructions and state

An instruction can read [session state](../sessions/state.md). `{key}` is
replaced by the value of `key`; `{key?}` is optional and becomes empty when
the key is missing. A missing required key fails the turn.

```rust
--8<-- "tests/snippets/agents.rs:instructions"
```

State usually comes from earlier events: tools, callbacks and other agents'
`output_key`. To start a session with state, create it first:

```rust
--8<-- "tests/snippets/agents.rs:seed-state"
```

## Structured output

Ask for JSON that follows a schema through `GenerateConfig`:

```rust
--8<-- "tests/snippets/agents.rs:structured"
```

The model's reply is JSON text. With `output_key`, it is stored in state for
the next agent or your code to parse.

## What the model sees

On each call the agent sends:

1. The system instruction, rendered from state.
2. The conversation history of its branch: the user's messages and its own
   responses as they are; other agents' messages as quoted context, so they
   read as information rather than instructions.
3. The declarations of its tools.

Framework-generated call ids are removed, and [compaction](../sessions/compaction.md)
summaries stand in for the events they replace.

## Limits

`RunConfig::max_llm_calls` caps the model calls of one invocation, across all
agents (default 500). The turn fails with `Error::LimitExceeded` when it is
reached:

```rust
let config = RunConfig::default().max_llm_calls(20);
let events = runner.run_with_config("user-1", "session-1", Content::user("Hi"), config);
```

## Related

- [Callbacks](callbacks.md) to inspect or change requests, responses and tool calls.
- [Function tools](../tools/function-tools.md).
- [Multi-agent systems](multi-agent.md).
