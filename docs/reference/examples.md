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
GEMINI_API_KEY=... cargo run --example weather
```

## The examples in this documentation

Every Rust example on these pages is included from
[`tests/snippets`](https://github.com/obstinix/adk-rust/tree/main/tests/snippets)
and compiled and run by `cargo test --all-features --test doc_snippets` in
CI, so the documentation cannot drift from the API unnoticed. Short inline
fragments that are not complete programs are the exception.
