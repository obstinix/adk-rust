# adkit

An **unofficial, community-maintained** Rust implementation of the
[Agent Development Kit (ADK)](https://adk.dev) architecture: agents, tools,
sessions, events and multi-agent workflows, designed for Rust rather than
translated from Python.

> Not affiliated with or endorsed by Google. "Gemini" and related names are
> trademarks of Google LLC.
>
> Looking for a broad, batteries-included Rust agent framework? See
> [zavora-ai/adk-rust](https://github.com/zavora-ai/adk-rust). `adkit` takes a
> different approach: a single, small crate that follows ADK's execution model
> closely and grows only when a feature is fully implemented and tested.

## Status

**v0.1.0, milestone M4 of 12.** Not on crates.io yet. The API may still
change before 1.0.

| Milestone | Scope | State |
|---|---|---|
| M0 | Research and architecture ([report](docs/research/m0-research-report.md)) | done |
| M1 | Content types, events, scoped state, session service | done |
| M2 | Model trait and Gemini client | done |
| M3 | LLM agent, function tools, runner | done |
| M4 | Sequential and custom agents → v0.1.0 | **done** |
| M5 | Parallel and loop agents, delegation between agents | next |

## What works today

- **Agents:** `LlmAgent` with templated instructions (`{key}` from session
  state), tools, `output_key`, and before/after callbacks for the agent, each
  model call and each tool call. `SequentialAgent` runs agents as a
  pipeline; `FnAgent` and hand-written `Agent` impls add custom steps.
- **Tools:** `FunctionTool` from a typed async closure; the argument schema
  is derived with `schemars`. Several calls in one model turn run
  concurrently. Tool errors are reported back to the model.
- **Runner:** runs an agent for one user turn, stores every complete event
  before the agent continues, creates sessions on demand, and offers `ask()`
  for the common text-in, text-out case. Dropping the event stream cancels
  the turn, including running tools.
- **Models:** the `Model` trait and a Gemini Developer API client (`gemini`
  feature, on by default) with function calling and SSE streaming.
- **Sessions:** `Event`/`EventActions`, scoped state (`app:`, `user:`,
  session, `temp:`), the `SessionService` trait and an in-memory service.
- **Testing:** `MockModel` (`testing` feature), and an injectable clock and
  id generator for reproducible event logs.

```rust,no_run
use adkit::prelude::*;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, JsonSchema)]
struct WeatherArgs {
    /// City name.
    city: String,
}

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let weather = FunctionTool::new(
        "get_weather",
        "Returns the current weather for a city.",
        |args: WeatherArgs, _ctx: ToolContext| async move {
            Ok(json!({ "city": args.city, "temp_c": 21 }))
        },
    )?;

    let agent = LlmAgent::builder("assistant")
        .model(Gemini::from_env("gemini-2.5-flash")?)
        .instruction("You are a helpful assistant. Use tools when useful.")
        .tool(weather)
        .build()?;

    let runner = Runner::builder("my_app", agent).build()?;
    let reply = runner.ask("user-1", "session-1", "What's the weather in Paris?").await?;
    println!("{reply}");
    Ok(())
}
```

More examples: [`sequential`](examples/sequential.rs) (a Gemini pipeline)
and [`custom_agent`](examples/custom_agent.rs), which runs offline:

```sh
cargo run --example custom_agent
```

Not yet: parallel and loop agents, delegation between agents, plugins,
memory, artifacts, MCP and other model providers.

## Cargo features

| Feature | Default | What it adds |
|---|---|---|
| `gemini` | yes | `model::Gemini` (pulls in `reqwest` with rustls) |
| `testing` | no | `testing::MockModel` |

With `default-features = false` the crate has no HTTP stack.

```rust
use adkit::prelude::*;

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let sessions = InMemorySessionService::new();
    let mut session = sessions
        .create_session(CreateSessionRequest::new("my_app", "user-1"))
        .await?;

    let event = Event::new(&Platform::system(), "inv-1", "user")
        .with_content(Content::user("Hello!"))
        .with_state("user:language", "en");
    sessions.append_event(&mut session, event).await?;

    assert_eq!(session.state["user:language"], "en");
    Ok(())
}
```

## Design

The architecture, comparison with the official SDKs, dependency choices and
roadmap are in [docs/research/m0-research-report.md](docs/research/m0-research-report.md).

- Edition 2024, minimum Rust version 1.85.
- One crate; optional integrations will be Cargo features.
- Traits that may be used as `dyn` objects return boxed futures and streams.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
