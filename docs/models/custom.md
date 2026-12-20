# Custom models

Implement [`Model`](https://obstinix.github.io/adk-rust/api/adkit/model/trait.Model.html)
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

With `default-features = false`, the crate has no HTTP client, so a custom
model is how such a build reaches an LLM.
