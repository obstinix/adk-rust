# Quickstart

Build an agent that answers weather questions with a tool, run it against
Gemini, look at the events of a turn, and test it with a scripted model.

Running it against Gemini needs an API key. The test in
[step 5](#5-test-without-an-api-key) does not.

## 1. Create a project

```sh
cargo new weather-agent
cd weather-agent
cargo add adkit --git https://github.com/obstinix/adk-rust
cargo add futures schemars serde_json
cargo add serde --features derive
cargo add tokio --features macros,rt-multi-thread
```

## 2. Write the agent

Replace `src/main.rs`:

```rust
--8<-- "tests/snippets/quickstart.rs:first-agent"
```

The pieces:

- **`FunctionTool`** wraps an async function. Its arguments are a Rust type;
  the JSON schema the model sees is derived from it, doc comments included.
- **`LlmAgent`** combines a model, an instruction and tools. It calls the
  model, runs the tools the model asks for, and calls the model again with
  the results until it answers.
- **`Runner`** runs one turn for a user and session and stores every event.
  `ask` returns the final reply as text.

## 3. Run it

Get a key from [Google AI Studio](https://aistudio.google.com/apikey), then:

=== "Linux and macOS"

    ```sh
    export GEMINI_API_KEY=...
    cargo run
    ```

=== "Windows (PowerShell)"

    ```powershell
    $env:GEMINI_API_KEY = "..."
    cargo run
    ```

It prints the model's answer, for example:

```text
It's 21 °C and clear in Paris right now.
```

The wording comes from the model and varies; the temperature comes from
your tool.

## 4. See the events

`ask` hides the turn's steps. `run` streams every event instead. Add this
below `main`:

```rust
--8<-- "tests/snippets/quickstart.rs:events"
```

In `main`, replace the lines from `let reply` to `println!` with
`show_turn(&runner).await?;`. For the weather question this prints:

```text
weather_assistant calls get_weather({"city":"Paris"})
get_weather returned {"city":"Paris","sky":"clear","temp_c":21}
weather_assistant: It's 21 °C and clear in Paris right now.
```

Each line is a stored event: the model's tool call, the tool's result, the
final answer. [Key concepts](concepts.md) explains them.

## 5. Test without an API key

`MockModel` (feature `testing`) replays scripted responses and records every
request, so agent behavior is tested offline and deterministically. Add to
`Cargo.toml`:

```toml
[dev-dependencies]
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["testing"] }
```

Save this as `tests/agent.rs` and run `cargo test`. It needs no key and no
network:

```rust
--8<-- "tests/snippets/testing.rs:mock-test"
```

## Common problems

| Error | Cause |
|---|---|
| `Error: Configuration("set GOOGLE_API_KEY or GEMINI_API_KEY")` | No key in the environment. |
| `Error: Api { provider: "gemini", status: 404, ... }` | The model name is wrong or not available to your key. |
| `Error: InvalidArgument("invalid agent name ...")` | Agent and tool names must be identifiers: letters, digits and `_`. |

More in [Troubleshooting](../reference/troubleshooting.md).

## Next

- [LLM agents](../agents/llm-agents.md): instructions, state, structured output.
- [Workflow agents](../agents/workflow-agents.md) and [graph workflows](../graphs/index.md).
- [Persistent sessions](../sessions/persistence.md) to keep conversations across restarts.
