# Function tools

`FunctionTool` turns an async Rust function into a tool. Its arguments are a
type that implements `Deserialize` and `JsonSchema`; the JSON schema the model
sees is generated from that type, and doc comments become descriptions.

```toml
[dependencies]
schemars = "1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

## Define a tool

```rust
--8<-- "tests/snippets/tools.rs:function-tool"
```

The model sees this declaration (the struct's own doc comment becomes the
schema's description):

```json
{
  "name": "lookup_order",
  "description": "Looks up an order's status by its number.",
  "parametersJsonSchema": {
    "title": "OrderLookup",
    "description": "The arguments the model must provide. Doc comments become the\nparameter descriptions in the tool's JSON schema.",
    "type": "object",
    "properties": {
      "order_id": { "description": "The order number, for example \"A-1042\".", "type": "string" },
      "with_history": { "description": "Include the shipping history.", "type": "boolean", "default": false }
    },
    "required": ["order_id"]
  }
}
```

## Arguments

- Fields with `#[serde(default)]` or of type `Option<T>` are optional.
- Enums become `enum` constraints, nested structs nested objects.
- A tool without arguments can take `serde_json::Value` and ignore it.
- Arguments that fail to deserialize are reported to the model as an error;
  the function does not run.

## Results

Return any `Serialize` value. A JSON object is sent as is; anything else is
wrapped as `{"result": ...}`. Return `Err` to report a failure the model can
read; see [errors](index.md#errors).

## The tool context

The second argument, `ToolContext`, gives the tool:

| Method | Purpose |
|---|---|
| `state(key)`, `set_state(key, value)` | Read and change [session state](../sessions/state.md). |
| `save_artifact`, `load_artifact`, `list_artifacts` | [Artifacts](../sessions/artifacts.md). |
| `search_memory(query)` | [Memory](../sessions/memory.md). |
| `function_call_id()` | The id of the call being answered. |
| `request_confirmation(...)`, `tool_confirmation()` | [Ask the user](confirmation.md#ask-from-inside-a-tool) and read the answer. |
| `invocation()` | The whole invocation context: session, agent, run settings. |

State changes made by a tool are recorded on the event that carries its
result.

## Options

| Method on `FunctionTool` | Effect |
|---|---|
| `timeout(duration)` | Stops a call that takes longer. The model reads the error. |
| `require_confirmation()`, `require_confirmation_if(f)` | The user must [approve the call](confirmation.md) first. |
| `long_running()` | The result [arrives after the turn](confirmation.md#work-that-outlives-the-turn). |

## Cancellation

A tool's future is dropped when the turn is cancelled, so it stops at its
next `.await`. The model does not see the unfinished call in later turns.
Work that must finish regardless belongs in a task you spawn
yourself.
