# Examples

The repository's [`examples`](https://github.com/obstinix/adk-rust/tree/main/examples)
directory has complete programs. Two need no API key.

| Example | Shows | Needs |
|---|---|---|
| [`custom_agent`](https://github.com/obstinix/adk-rust/blob/main/examples/custom_agent.rs) | a hand-written `Agent`, an `FnAgent` and state flowing between them in a `SequentialAgent` | nothing |
| [`graph_approval`](https://github.com/obstinix/adk-rust/blob/main/examples/graph_approval.rs) | an expense-approval graph that pauses for a person and resumes on the next message | nothing |
| [`weather`](https://github.com/obstinix/adk-rust/blob/main/examples/weather.rs) | an LLM agent with a function tool | `GEMINI_API_KEY` |
| [`approve_refund`](https://github.com/obstinix/adk-rust/blob/main/examples/approve_refund.rs) | a tool that asks on the terminal before it runs | `GEMINI_API_KEY` |
| [`sequential`](https://github.com/obstinix/adk-rust/blob/main/examples/sequential.rs) | a researcher and a writer sharing state through `output_key` | `GEMINI_API_KEY` |

```sh
git clone https://github.com/obstinix/adk-rust
cd adk-rust
cargo run --example graph_approval
```

The others read the key from `GEMINI_API_KEY`: set it as in the
[quickstart](../get-started/quickstart.md#3-run-it), then
`cargo run --example weather`.

## Recipes

Complete functions for common needs, to copy and change.

### Chat on the terminal

Streams the reply as it is written and names the tools as they are called:

```rust
--8<-- "tests/snippets/recipes.rs:chat"
```

Call it with `std::io::stdin().lock()`.

### Show a conversation again

```rust
--8<-- "tests/snippets/recipes.rs:history"
```

### A token budget per user

A plugin sees every model call of every agent. This one keeps a total in
`user:` state, which all of a user's sessions share:

```rust
--8<-- "tests/snippets/recipes.rs:usage"
```

The total is stored with the reply's event, so it survives a restart when the
[session service](../sessions/persistence.md) does. Turns of one user that run
at the same time in different sessions can each miss the other's tokens.

### More

- [An HTTP endpoint](../runtime/deployment.md#behind-an-http-server)
- [A deadline for a turn](../runtime/streaming.md#cancellation)
- [Asking before a tool runs](../tools/confirmation.md)
- [Memory across sessions](../sessions/memory.md)
- [Messages with images](../sessions/events.md#content-and-parts)
- [A test without a model](../testing/index.md#a-complete-test)

## The examples in this documentation

Every Rust example on these pages is included from
[`tests/snippets`](https://github.com/obstinix/adk-rust/tree/main/tests/snippets)
and compiled and run by `cargo test --all-features --test doc_snippets` in
CI, so the documentation cannot drift from the API unnoticed. Short inline
fragments that are not complete programs are the exception.
