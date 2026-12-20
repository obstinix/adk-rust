//! # adkit
//!
//! An unofficial, community-maintained Rust implementation of the
//! [Agent Development Kit (ADK)](https://adk.dev) architecture. Not affiliated
//! with or endorsed by Google.
//!
//! **Status: pre-release (milestone M1).** This version provides the
//! foundation the agent runtime is built on:
//!
//! - [`types`]: conversation content ([`Content`], [`Part`], function calls),
//!   JSON-compatible with Gemini and ADK.
//! - [`session`]: the event log ([`Event`], [`EventActions`]), scoped state
//!   (`app:`, `user:`, `temp:`), the [`SessionService`] trait and an
//!   [`InMemorySessionService`].
//! - [`platform`]: injectable clock and id sources for reproducible tests.
//!
//! Models, tools, agents and the runner arrive in later milestones.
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

pub mod error;
pub mod platform;
pub mod session;
pub mod types;

pub use error::{Error, Result};

/// The most commonly used items.
pub mod prelude {
    pub use crate::error::{Error, Result};
    pub use crate::platform::{Platform, Timestamp};
    pub use crate::session::{
        CreateSessionRequest, Event, EventActions, GetSessionRequest, InMemorySessionService,
        ListSessionsRequest, Session, SessionKey, SessionService,
    };
    pub use crate::types::{Content, FunctionCall, FunctionResponse, Part, PartData, Role};
}

#[doc(no_inline)]
pub use session::{Event, EventActions, InMemorySessionService, SessionService};
#[doc(no_inline)]
pub use types::{Content, Part};
