# Custom models

Implement `Model`
to use a provider adkit has no client for, a gateway with its own protocol,
or a deterministic stand-in.

```rust
--8<-- "tests/snippets/models.rs:custom-model"
```

## The contract

`generate` returns a stream of `LlmResponse`s:

- When `request.stream` is `false`, exactly one response, with
  `partial == false`.
- When it is `true`, any number of `partial` fragments as they arrive, then
  exactly one final response (`partial == false`) holding the whole message.
  Only the final response is stored in the session.
- Dropping the stream must cancel the request.

Report provider failures as `Err` items (an `Error::Api` or
`Error::Transport`), and content the model refused as a response with
`error_code` set.

## Streaming

`StreamAggregator` does the bookkeeping: it marks fragments partial and builds
the final message from them, including function calls and usage.

```rust
--8<-- "tests/snippets/models.rs:custom-streaming"
```

A model that cannot stream may answer a streaming request with its one complete
response.

## What a request holds

| Field | Contains |
|---|---|
| `system_instruction` | the agent's instruction, with state filled in |
| `contents` | the conversation, oldest first, ending with the message or tool results to answer |
| `tools` | the declarations: name, description, JSON schema |
| `config` | the [generation settings](index.md#generation-settings); reject the ones you cannot honor |
| `model` | a model name that overrides yours, if a callback set one |
| `extra_body` | provider fields to merge into the body as they are |

Give each `FunctionCall` you return the id the provider assigned, so that its
response can be matched.

## Without HTTP

With `default-features = false`, the crate has no HTTP client, so a custom
model is how such a build reaches an LLM.
