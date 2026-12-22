# Installation

## Requirements

- **Rust 1.85 or newer** for the core and most features. A few features need
  a newer compiler because their dependencies do; see the table below.
- An async runtime. The examples use [tokio](https://tokio.rs); the core
  does not spawn tasks, so it runs on any executor.
- An API key for the model provider you use, or none at all for tests with
  [`MockModel`](../testing/index.md).

## Add the crate

adkit 0.2.0 is not published on crates.io yet. Until it is, add it from
its GitHub repository; Cargo builds it from source:

```sh
cargo add adkit --git https://github.com/obstinix/adk-rust
cargo add tokio --features macros,rt-multi-thread
```

The resulting `Cargo.toml`:

```toml
[dependencies]
adkit = { git = "https://github.com/obstinix/adk-rust" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Choose features

The default feature set is `gemini`. Turn on what you need:

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["openai", "mcp", "sqlite"] }
```

| Feature | Adds | Minimum Rust |
|---|---|---|
| `gemini` (default) | `model::Gemini`, the Gemini API client | 1.85 |
| `vertex` | Gemini on Vertex AI with Application Default Credentials | 1.93 |
| `openai` | `model::openai`: OpenAI (Responses API) and compatible servers | 1.85 |
| `anthropic` | `model::anthropic::Claude`, through Anthropic's Rust SDK | 1.94.1 |
| `mcp` | `mcp::McpToolset`, through the official `rmcp` SDK | 1.88 |
| `sqlite`, `postgres` | `session::SqlSessionService` | 1.94 |
| `file-artifacts` | `artifact::FileArtifactService` | 1.85 |
| `a2a` | `a2a`: serve and call agents over A2A | 1.85 |
| `otel` | `telemetry::otel`: OTLP export of traces | 1.85 |
| `eval` | `evaluation`: ADK eval sets and metrics | 1.85 |
| `testing` | `testing::MockModel` | 1.85 |

With `default-features = false` the crate has no HTTP client at all, which
suits applications that bring their own [model](../models/custom.md).
[Cargo features](../reference/cargo-features.md) lists what each feature pulls
in.

## API keys

Each model client reads its key from the environment, or takes it in its
builder:

| Provider | Environment variable |
|---|---|
| Gemini API | `GOOGLE_API_KEY` or `GEMINI_API_KEY` ([get a key](https://aistudio.google.com/apikey)) |
| Vertex AI | Application Default Credentials (`gcloud auth application-default login`) |
| OpenAI | `OPENAI_API_KEY` |
| Anthropic | `ANTHROPIC_API_KEY` |

Keys never appear in logs or in `Debug` output.

## Check the setup

The repository's examples that need no key run anywhere:

```sh
git clone https://github.com/obstinix/adk-rust
cd adk-rust
cargo run --example graph_approval
```

Then build your [first agent](quickstart.md).
