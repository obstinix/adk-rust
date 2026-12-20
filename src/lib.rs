//! # adkit
//!
//! An unofficial, community-maintained Rust implementation of the
//! [Agent Development Kit (ADK)](https://adk.dev) architecture. Not affiliated
//! with or endorsed by Google.
//!
//! **Status: pre-release (v0.1, milestone M4).** This version provides the
//! foundation the agent runtime is built on:
//!
//! - [`types`]: conversation content ([`Content`], [`Part`], function calls),
//!   JSON-compatible with Gemini and ADK.
//! - [`session`]: the event log ([`Event`], [`EventActions`]), scoped state
//!   (`app:`, `user:`, `temp:`), the [`SessionService`] trait and an
//!   [`InMemorySessionService`].
//! - [`model`]: the [`Model`](model::Model) trait, request/response types,
//!   streaming aggregation and, with the default `gemini` feature, a Gemini
//!   client.
//! - [`platform`]: injectable clock and id sources for reproducible tests.
//! - [`tool`]: the [`Tool`](tool::Tool) trait and typed
//!   [`FunctionTool`](tool::FunctionTool)s.
//! - [`agent`]: the [`Agent`](agent::Agent) trait,
//!   [`LlmAgent`](agent::LlmAgent) (instructions, tools, callbacks),
//!   [`SequentialAgent`](agent::SequentialAgent) for pipelines, and
//!   [`FnAgent`](agent::FnAgent) for custom steps.
//! - [`runner`]: the [`Runner`](runner::Runner), which runs an agent for a
//!   user turn and stores its events.
//! - `testing` (feature `testing`): a scripted `MockModel`.
//!
//! Parallel and loop agents, delegation between agents, memory, artifacts and
//! MCP arrive in later milestones.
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

pub mod agent;
pub mod error;
pub mod model;
pub mod platform;
pub mod runner;
pub mod session;
#[cfg(feature = "testing")]
pub mod testing;
pub mod tool;
pub mod types;

pub use error::{Error, Result};

/// The most commonly used items.
pub mod prelude {
    pub use crate::agent::{
        Agent, BeforeModel, BeforeTool, CallbackContext, EventStream, FnAgent, InvocationContext,
        LlmAgent, RunConfig, SequentialAgent, StreamingMode, ToolCall, ToolContext,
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
    pub use crate::tool::{FunctionTool, Tool};
    pub use crate::types::{Content, FunctionCall, FunctionResponse, Part, PartData, Role};
}

#[doc(no_inline)]
pub use session::{Event, EventActions, InMemorySessionService, SessionService};
#[doc(no_inline)]
pub use types::{Content, Part};
