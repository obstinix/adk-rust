# Testing agents

<div class="requires" markdown><span>Feature `testing`</span></div>

Agent behavior can be tested without network access or API keys. `MockModel`
replays scripted responses and records every request it receives.

```toml
[dev-dependencies]
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["testing"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## A complete test

```rust
--8<-- "tests/snippets/testing.rs:mock-test"
```

## Scripting responses

| Method | Scripts |
|---|---|
| `reply_text(text)` | a text answer |
| `reply_function_call(name, args)` | a tool call |
| `reply(response)` | any `LlmResponse` |
| `reply_streamed_text(parts)` | fragments, for streaming runs |
| `reply_items(items)` | an exact sequence of stream items, including errors |
| `reply_error(error)` | a failed call |

Each model call takes the next scripted response; a call with none left
fails the turn. `requests()` returns every request received, and
`remaining()` the number of scripted responses not yet used.

## What to assert

- **The reply:** `runner.ask(...)` returns the final text.
- **What the model saw:** `model.requests()`: the system instruction, the
  history, the tool declarations, the tool results.
- **What happened:** collect `runner.run(...)` into a `Vec<Event>` and check
  authors, function calls, state deltas.
- **What was stored:** read the session back from `runner.session_service()`.

## Reproducible event logs

`Platform::new(ManualClock::new(start), SequentialIds::new("id"))` on the
runner makes timestamps and ids deterministic, so a whole event log can be
compared with a stored snapshot.

## Testing with real providers

adkit's own suite against the real APIs is
[`tests/live.rs`](https://github.com/obstinix/adk-rust/blob/main/tests/live.rs):
a refused key, generation, streaming, tool calls through the agent loop, a
second turn, and structured output. Its tests are ignored unless you ask for
them, and each run costs a little:

```sh
git clone https://github.com/obstinix/adk-rust && cd adk-rust
GEMINI_API_KEY=...    cargo test --test live gemini:: -- --ignored
OPENAI_API_KEY=...    cargo test --test live --features openai openai -- --ignored
ANTHROPIC_API_KEY=... cargo test --test live --features anthropic claude -- --ignored
```

On GitHub, the **Live providers** workflow runs the same tests once a week and
by hand, for each key that is set as a secret of the `live-apis` environment.
Pushes and pull requests never use a key.

## Evaluating with a real model

Unit tests with `MockModel` check the code around the model. To check the
model's behavior itself, run [evaluations](evaluation.md) against a real
model.
