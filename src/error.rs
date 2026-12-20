//! The crate-wide error type.

/// A specialized [`Result`](std::result::Result) for `adkit` operations.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Errors returned by `adkit`.
///
/// The enum is `#[non_exhaustive]`: new variants are added as new subsystems
/// (models, tools, runners) land, so match it with a wildcard arm.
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

    /// An argument failed validation (for example, an empty application name).
    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    /// A value could not be serialized to or deserialized from JSON.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
