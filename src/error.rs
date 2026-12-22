//! The crate-wide error type.
//!
//! Every fallible operation returns [`Result`]. Whether an error is worth
//! another try is answered by [`Error::is_transient`]. Two kinds of failure
//! do not surface here: a tool's error goes back to the model, and a model's
//! refusal arrives as an event with
//! [`error_code`](crate::session::Event::error_code) set
//! ([`Runner::ask`](crate::runner::Runner::ask) turns it into
//! [`Error::ModelError`]).

/// A specialized [`Result`](std::result::Result) for `adkit` operations.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// OpenAI's error codes for an account that must pay or raise a limit first.
const OUT_OF_CREDIT: [&str; 6] = [
    "insufficient_quota",
    "credit_balance_exhausted",
    "billing_hard_limit_reached",
    "organization_spend_limit_exceeded",
    "project_spend_limit_exceeded",
    "organization_usage_limit_exceeded",
];

/// Errors returned by `adkit`.
///
/// The enum is `#[non_exhaustive]`: new variants are added as new subsystems
/// (models, tools, runners) land, so match it with a wildcard arm.
///
/// ```
/// use adkit::Error;
///
/// fn message(error: &Error) -> &'static str {
///     match error {
///         Error::SessionBusy { .. } => "Still answering your last message.",
///         Error::ModelError { .. } => "The model declined to answer.",
///         e if e.is_transient() => "Please try again.",
///         _ => "Something went wrong.",
///     }
/// }
/// assert_eq!(message(&Error::other("disk full")), "Something went wrong.");
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The addressed session does not exist.
    #[error("session not found: app={app_name:?} user={user_id:?} session={session_id:?}")]
    SessionNotFound {
        /// Application name of the missing session.
        app_name: String,
        /// User id of the missing session.
        user_id: String,
        /// Id of the missing session.
        session_id: String,
    },

    /// A session with the requested id already exists.
    #[error("session already exists: app={app_name:?} user={user_id:?} session={session_id:?}")]
    SessionAlreadyExists {
        /// Application name of the existing session.
        app_name: String,
        /// User id of the existing session.
        user_id: String,
        /// Id of the existing session.
        session_id: String,
    },

    /// Another turn is running in this session. See
    /// [`BusySession`](crate::runner::BusySession).
    #[error("session {session_id:?} is busy with another turn")]
    SessionBusy {
        /// Id of the busy session.
        session_id: String,
    },

    /// The agent stopped to wait for the user, so there is no reply yet.
    /// Returned by [`Runner::ask`](crate::runner::Runner::ask); use
    /// [`Runner::run`](crate::runner::Runner::run) to see what it asks.
    #[error("agent {agent:?} is waiting for an answer to {requests:?}")]
    InputRequired {
        /// The agent that waits.
        agent: String,
        /// Ids of the function calls to answer.
        requests: Vec<String>,
    },

    /// An argument failed validation (for example, an empty application name).
    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    /// A value could not be serialized to or deserialized from JSON.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Required configuration is missing or invalid (for example, no API key).
    #[error("configuration error: {0}")]
    Configuration(String),

    /// A model provider answered with an error status.
    #[error("{provider} API error (HTTP {status}{}): {message}", code.as_deref().map(|c| format!(", {c}")).unwrap_or_default())]
    Api {
        /// Provider name, e.g. `"gemini"`.
        provider: &'static str,
        /// HTTP status code.
        status: u16,
        /// Provider-specific status, e.g. `"INVALID_ARGUMENT"`, if given.
        code: Option<String>,
        /// Error message from the provider.
        message: String,
    },

    /// The request could not be sent or the response could not be read
    /// (connection, TLS, timeout).
    #[error("transport error: {0}")]
    Transport(#[source] Box<dyn std::error::Error + Send + Sync>),

    /// A provider returned data `adkit` could not interpret.
    #[error("invalid response: {0}")]
    InvalidResponse(String),

    /// The model answered with an error instead of content (for example, a
    /// safety block). Returned by convenience APIs such as
    /// [`Runner::ask`](crate::runner::Runner::ask); the event stream reports
    /// these as events with `error_code` set.
    #[error("model returned an error: {code}{}", message.as_deref().map(|m| format!(": {m}")).unwrap_or_default())]
    ModelError {
        /// Provider error code, e.g. `"SAFETY"`.
        code: String,
        /// Provider error message, if any.
        message: Option<String>,
    },

    /// A storage backend (a database or the file system) failed.
    #[error("storage error: {0}")]
    Storage(#[source] Box<dyn std::error::Error + Send + Sync>),

    /// A graph workflow node failed, after any retries.
    #[error("node {node:?} failed: {source}")]
    Node {
        /// Name of the node.
        node: String,
        /// Why it failed.
        #[source]
        source: Box<Error>,
    },

    /// A graph workflow could not continue: a node broke a rule of the graph
    /// (for example, produced two outputs), or a paused workflow got a reply
    /// that answers none of its open requests.
    #[error("workflow error: {0}")]
    Workflow(String),

    /// An operation took longer than allowed.
    #[error("timed out after {0:?}")]
    Timeout(std::time::Duration),

    /// A configured limit was reached (for example, the number of model calls
    /// in one invocation).
    #[error("limit exceeded: {0}")]
    LimitExceeded(String),

    /// An error raised by application code: a tool, callback or custom agent.
    #[error(transparent)]
    Other(Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    /// Wraps an application error. Accepts any error type, or a message:
    /// `Error::other("quota reached")`.
    pub fn other(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Error::Other(error.into())
    }

    /// Whether the same request may succeed later: the provider was
    /// overloaded or failed (HTTP 408, 429, 500, 502, 503, 504 or 529), the
    /// connection broke, or time ran out. A [`Node`](Error::Node) error is
    /// transient when its cause is. An OpenAI account that is out of credit
    /// or over a spend limit also answers 429, which is not transient.
    ///
    /// ```
    /// use adkit::Error;
    /// use std::time::Duration;
    ///
    /// assert!(Error::Timeout(Duration::from_secs(5)).is_transient());
    /// assert!(!Error::InvalidArgument("empty name".into()).is_transient());
    /// ```
    pub fn is_transient(&self) -> bool {
        match self {
            // Out of credit or over a spend limit: 429, but waiting won't help.
            Error::Api {
                code: Some(code), ..
            } if OUT_OF_CREDIT.contains(&code.as_str()) => false,
            Error::Api { status, .. } => {
                matches!(status, 408 | 429 | 500 | 502 | 503 | 504 | 529)
            }
            Error::Transport(_) | Error::Timeout(_) => true,
            Error::Node { source, .. } => source.is_transient(),
            _ => false,
        }
    }
}
