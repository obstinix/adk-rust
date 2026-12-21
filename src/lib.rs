//! # adkit
//!
//! An unofficial, community-maintained Rust implementation of the
//! [Agent Development Kit (ADK)](https://adk.dev) architecture. Not affiliated
//! with or endorsed by Google.
//!
//! **Version 0.2.** The API may still change before 1.0; breaking changes
//! bump the minor version. The modules:
//!
//! - [`types`]: conversation content ([`Content`], [`Part`], function calls),
//!   JSON-compatible with Gemini and ADK.
//! - [`session`]: the event log ([`Event`], [`EventActions`]), scoped state
//!   (`app:`, `user:`, `temp:`), the [`SessionService`] trait, an
//!   [`InMemorySessionService`] and, with the `sqlite` or `postgres`
//!   feature, a SQL-backed service.
//! - [`model`]: the [`Model`](model::Model) trait, request/response types,
//!   streaming aggregation, and clients for Gemini (feature `gemini`, on by
//!   default; Vertex AI sign-in with `vertex`), OpenAI-compatible APIs
//!   (`openai`) and Claude (`anthropic`).
//! - [`platform`]: injectable clock and id sources for reproducible tests.
//! - [`tool`]: the [`Tool`](tool::Tool) trait, typed
//!   [`FunctionTool`](tool::FunctionTool)s, [`AgentTool`](tool::AgentTool),
//!   [`ExitLoopTool`](tool::ExitLoopTool), the [`Toolset`](tool::Toolset)
//!   trait, and tools that [ask the user first](tool#asking-first).
//! - `mcp` (feature `mcp`): tools from MCP servers.
//! - [`agent`]: the [`Agent`](agent::Agent) trait,
//!   [`LlmAgent`](agent::LlmAgent) (instructions, tools, callbacks),
//!   the workflow agents [`SequentialAgent`](agent::SequentialAgent),
//!   [`ParallelAgent`](agent::ParallelAgent) and
//!   [`LoopAgent`](agent::LoopAgent), [`FnAgent`](agent::FnAgent) for custom
//!   steps, and LLM-driven transfer between agents.
//! - [`runner`]: the [`Runner`](runner::Runner), which runs an agent for a
//!   user turn and stores its events.
//! - [`artifact`] and [`memory`]: versioned artifacts (in memory or, with
//!   `file-artifacts`, as files) and searchable memory of past sessions.
//! - [`compaction`]: summarizing old events in long sessions.
//! - [`graph`]: ADK 2.0 graph workflows: nodes, routed edges, joins,
//!   retries and pauses for human input.
//! - [`plugin`]: runner-wide [`Plugin`](plugin::Plugin) hooks.
//! - [`telemetry`]: the `tracing` spans `adkit` emits and, with `otel`, their
//!   OTLP export.
//! - `a2a` (feature `a2a`): serving agents and calling remote agents over the
//!   Agent2Agent protocol.
//! - `evaluation` (feature `eval`): scoring agents against ADK eval sets.
//! - `testing` (feature `testing`): a scripted `MockModel`.
//!
//! ```
//! use adkit::prelude::*;
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> adkit::Result<()> {
//! let sessions = InMemorySessionService::new();
//! let mut session = sessions
//!     .create_session(CreateSessionRequest::new("my_app", "user-1"))
//!     .await?;
//!
//! let event = Event::new(&Platform::system(), "inv-1", "user")
//!     .with_content(Content::user("Hello!"))
//!     .with_state("user:language", "en");
//! sessions.append_event(&mut session, event).await?;
//!
//! assert_eq!(session.state["user:language"], "en");
//! assert_eq!(session.events.len(), 1);
//! # Ok(())
//! # }
//! ```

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
