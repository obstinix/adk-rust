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
| `invocation()` | The whole invocation context: session, agent, run settings. |

State changes made by a tool are recorded on the event that carries its
result.

## Cancellation

A tool's future is dropped when the turn is cancelled, so it stops at its
next `.await`. Work that must finish regardless belongs in a task you spawn
yourself.
