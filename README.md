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

**Pre-release, milestone M1 of 12.** Not on crates.io yet. Nothing here is a
stable API.

| Milestone | Scope | State |
|---|---|---|
| M0 | Research and architecture ([report](docs/research/m0-research-report.md)) | done |
| M1 | Content types, events, scoped state, session service | **done** |
| M2 | Model trait and Gemini client | next |
| M3 | LLM agent, function tools, runner | planned |
| M4 | Sequential and custom agents → v0.1.0 | planned |

## What works today

- `Content`, `Part` and function call/response types with Gemini/ADK-compatible JSON.
- `Event` and `EventActions` (state delta, artifact delta, transfer, escalate,
  skip summarization) with ADK's `is_final_response` rules.
- Scoped state: `app:` (all users), `user:` (all of a user's sessions),
  unprefixed (one session) and `temp:` (never persisted).
- The `SessionService` trait and `InMemorySessionService`.
- Injectable clock and id generator for reproducible tests.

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
