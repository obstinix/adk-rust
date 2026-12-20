//! [`FnAgent`]: a custom agent from a closure.

use std::fmt;
use std::sync::Arc;

use super::{Agent, EventStream, InvocationContext, validate_agent_name};
use crate::Result;

type RunFn = dyn Fn(InvocationContext) -> EventStream + Send + Sync;

/// An agent whose behavior is a closure returning an event stream.
///
/// Use it for deterministic steps in a workflow (validation, formatting,
/// calling an API) without implementing [`Agent`] by hand. Create events with
/// [`InvocationContext::new_event`], which fills in the author, invocation id
/// and branch; record state changes with
/// [`Event::with_state`](crate::session::Event::with_state).
///
/// ```
/// use adkit::agent::{Agent, FnAgent, InvocationContext};
/// use adkit::types::Content;
/// use futures::stream;
///
/// let greeter = FnAgent::new("greeter", |ctx: InvocationContext| {
///     let event = ctx
///         .new_event()
///         .with_content(Content::model("Hello!"))
///         .with_state("greeted", true);
///     Box::pin(stream::once(async move { Ok(event) }))
/// })
/// .unwrap();
/// assert_eq!(greeter.name(), "greeter");
/// ```
///
/// For multi-step bodies, build the stream with an async generator such as
/// `async_stream::try_stream!`.
#[derive(Clone)]
pub struct FnAgent {
    name: String,
    description: String,
    run: Arc<RunFn>,
}

impl fmt::Debug for FnAgent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FnAgent")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl FnAgent {
    /// An agent named `name` that runs `f`. Fails if the name is invalid.
    pub fn new<F>(name: impl Into<String>, f: F) -> Result<Self>
    where
        F: Fn(InvocationContext) -> EventStream + Send + Sync + 'static,
    {
        let name = name.into();
        validate_agent_name(&name)?;
        Ok(FnAgent {
            name,
            description: String::new(),
            run: Arc::new(f),
        })
    }

    /// Sets the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

impl Agent for FnAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let name = self.name.clone();
        let events = (self.run)(ctx);
        Box::pin(futures::StreamExt::map(events, move |event| {
            event.map(|mut e| {
                if e.author.is_empty() {
                    e.author.clone_from(&name);
                }
                e
            })
        }))
    }
}
