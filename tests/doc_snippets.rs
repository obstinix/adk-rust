//! The code shown in the documentation site (docs/), compiled here so the
//! guides cannot drift from the API. Pages include sections of these files
//! by name; the tests run the examples whose output a page describes.
#![cfg(feature = "testing")]
#![allow(dead_code, unused_imports)]

#[path = "snippets/agents.rs"]
mod agents;
#[path = "snippets/graphs.rs"]
mod graphs;
#[path = "snippets/landing.rs"]
mod landing;
#[path = "snippets/models.rs"]
mod models;
#[path = "snippets/quickstart.rs"]
mod quickstart;
#[path = "snippets/runtime.rs"]
mod runtime;
#[path = "snippets/sessions.rs"]
mod sessions;
#[path = "snippets/testing.rs"]
mod testing;
#[path = "snippets/tools.rs"]
mod tools;
#[path = "snippets/workflows.rs"]
mod workflows;

#[cfg(feature = "a2a")]
#[path = "snippets/a2a.rs"]
mod a2a;
#[cfg(feature = "eval")]
#[path = "snippets/evaluation.rs"]
mod evaluation;
#[cfg(feature = "mcp")]
#[path = "snippets/mcp.rs"]
mod mcp;
#[cfg(feature = "otel")]
#[path = "snippets/otel.rs"]
mod otel;
#[cfg(feature = "sqlite")]
#[path = "snippets/sql.rs"]
mod sql;
