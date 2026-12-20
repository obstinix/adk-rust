//! The Agent2Agent (A2A) protocol (feature `a2a`), through the official
//! [`a2a-rs`](https://github.com/a2aproject/a2a-rs) SDK.
//!
//! - [`A2aServer`] serves an agent: JSON-RPC and HTTP+JSON bindings and the
//!   agent card, as an `axum` router. [`A2aExecutor`] is the piece that runs
//!   the agent, for custom servers.
//! - [`RemoteA2aAgent`] is an agent that calls an agent served over A2A,
//!   usable anywhere an agent is: as a root agent, a sub-agent to transfer to,
//!   or a graph node.
//!
//! Content crosses the protocol as A2A parts: text, files, and data parts
//! for function calls and responses tagged with ADK's metadata
//! (`adk_type`, `adk_is_long_running`), so agents built with ADK in other
//! languages exchange the same information. A2A protocol version 1.0.
//!
//! The SDK's types are re-exported as [`types`].

mod convert;
mod remote;
mod server;

pub use remote::{RemoteA2aAgent, RemoteA2aAgentBuilder};
pub use server::{A2aExecutor, A2aServer, agent_card};

/// The A2A protocol types (`a2a-lf` crate), such as
/// [`AgentCard`](types::AgentCard).
pub use ::a2a as types;
