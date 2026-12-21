//! An Agent Development Kit for Rust, built to the architecture of Google's
//! [ADK](https://adk.dev): agents that call models and tools, workflows of
//! agents, and a runner that stores every step as an event.
//!
//! The [guides](https://obstinix.github.io/adk-rust/) explain the concepts
//! and have an [installation page](https://obstinix.github.io/adk-rust/get-started/installation/)
//! and a [quickstart](https://obstinix.github.io/adk-rust/get-started/quickstart/).
//! This is the reference. adkit is independent of Google, which does not
//! develop, maintain or endorse it.
//!
//! # Example
//!
//! An agent with one tool. `testing::MockModel` stands in for a
//! model here, so the example runs without a key; with one, use
//! `Gemini::from_env("gemini-2.5-flash")?`.
//!
//! ```
//! # #[cfg(feature = "testing")]
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> adkit::Result<()> {
//! use adkit::prelude::*;
//! # use adkit::testing::MockModel;
//!
//! let weather = FunctionTool::new(
//!     "get_weather",
//!     "Returns the current weather.",
//!     |_: serde_json::Value, _: ToolContext| async move { Ok("21 °C, sunny") },
//! )?;
//! # let model = MockModel::new("mock")
//! #     .reply_function_call("get_weather", Default::default())
//! #     .reply_text("It is sunny.");
//! let agent = LlmAgent::builder("assistant")
//!     .model(model)
//!     .instruction("Answer questions about the weather.")
//!     .tool(weather)
//!     .build()?;
//!
//! let runner = Runner::builder("my_app", agent).build()?;
//! let reply = runner.ask("user-1", "session-1", "Nice out?").await?;
//! assert_eq!(reply, "It is sunny.");
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "testing"))]
//! # fn main() {}
//! ```
//!
//! # How the modules fit together
//!
//! | Layer | Modules |
//! |---|---|
//! | Runs a turn | [`runner`], with [`plugin`] hooks and [`compaction`] |
//! | Decides what happens | [`agent`] (LLM, workflow and custom agents), [`graph`] workflows, `a2a` remote agents |
//! | Is called by agents | [`model`] clients, [`tool`]s, `mcp` toolsets |
//! | Keeps data | [`session`] (events and state), [`artifact`], [`memory`] |
//! | Shared by all | [`types`] (messages), [`error`], [`platform`] (time and ids), [`telemetry`] (spans) |
//! | For tests | `testing` (a scripted model), `evaluation` (ADK eval sets) |
//!
//! An [`Agent`](agent::Agent) turns an
//! [`InvocationContext`](agent::InvocationContext) into a stream of
//! [`Event`]s. The [`Runner`](runner::Runner) stores each event, applying the
//! state changes in its [`EventActions`], before it asks the agent for the
//! next one. Everything that varies between applications is a trait:
//! [`Agent`](agent::Agent), [`Model`](model::Model), [`Tool`](tool::Tool),
//! [`Toolset`](tool::Toolset), [`Node`](graph::Node),
//! [`Plugin`](plugin::Plugin), [`SessionService`],
//! [`ArtifactService`](artifact::ArtifactService) and
//! [`MemoryService`](memory::MemoryService).
//!
//! # Cargo features
//!
//! Only `gemini` is on by default. Without any feature the crate has no HTTP
//! client, async runtime or SQL driver, and needs Rust 1.85.
//!
//! | Feature | Adds | Rust |
//! |---|---|---|
//! | `gemini` | `model::gemini`: Gemini with an API key | 1.85 |
//! | `vertex` | Gemini on Vertex AI with Google credentials | 1.93 |
//! | `openai` | `model::openai`: OpenAI and compatible servers | 1.85 |
//! | `anthropic` | `model::anthropic`: Claude | 1.94.1 |
//! | `mcp` | `mcp`: tools from MCP servers | 1.88 |
//! | `a2a` | `a2a`: serving and calling agents over Agent2Agent | 1.85 |
//! | `sqlite`, `postgres` | `session::SqlSessionService` | 1.94 |
//! | `file-artifacts` | `artifact::FileArtifactService` | 1.85 |
//! | `otel` | `telemetry::otel`: OTLP export of the spans | 1.85 |
//! | `eval` | `evaluation`: ADK eval sets and metrics | 1.85 |
//! | `testing` | `testing::MockModel` | 1.85 |
//!
//! # Versions
//!
//! This is 0.2. The API may still change before 1.0; a breaking change bumps
//! the minor version.
//!
//! [`Event`]: session::Event
//! [`EventActions`]: session::EventActions
//! [`SessionService`]: session::SessionService

#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "a2a")]
pub mod a2a;
pub mod agent;
pub mod artifact;
pub mod compaction;
pub mod error;
#[cfg(feature = "eval")]
pub mod evaluation;
pub mod graph;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod memory;
pub mod model;
pub mod platform;
pub mod plugin;
mod retry;
pub mod runner;
pub mod session;
pub mod telemetry;
#[cfg(feature = "testing")]
pub mod testing;
pub mod tool;
mod turns;
pub mod types;

pub use error::{Error, Result};

/// The most commonly used items.
pub mod prelude {
    pub use crate::agent::{
        Agent, BeforeModel, BeforeTool, CallbackContext, EventStream, FnAgent, InvocationContext,
        LlmAgent, LoopAgent, ParallelAgent, RunConfig, SequentialAgent, StreamingMode, ToolCall,
        ToolContext,
    };
    pub use crate::error::{Error, Result};
    #[cfg(feature = "gemini")]
    pub use crate::model::Gemini;
    pub use crate::model::{FunctionDeclaration, GenerateConfig, LlmRequest, LlmResponse, Model};
    pub use crate::platform::{Platform, Timestamp};
    pub use crate::runner::Runner;
    pub use crate::session::{
        CreateSessionRequest, Event, EventActions, GetSessionRequest, InMemorySessionService,
        ListSessionsRequest, Session, SessionKey, SessionService,
    };
    pub use crate::tool::{AgentTool, ExitLoopTool, FunctionTool, Tool, Toolset};
    pub use crate::types::{Content, FunctionCall, FunctionResponse, Part, PartData, Role};
}

#[doc(no_inline)]
pub use session::{Event, EventActions, InMemorySessionService, SessionService};
#[doc(no_inline)]
pub use types::{Content, Part};

/// Compiles the README's examples as doctests.
#[cfg(all(doctest, feature = "gemini"))]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
