//! Sessions: the event log and state of one conversation.
//!
//! A [`Session`] is identified by `(app_name, user_id, session_id)` and holds
//! the ordered [`Event`]s of a conversation plus a key/value state map.
//! Agents never modify state directly: they put changes in an event's
//! [`EventActions::state_delta`], and [`SessionService::append_event`] applies
//! them. Keys are scoped by prefix (see [`StateScope`]):
//!
//! | Prefix  | Scope | Shared with | Persisted |
//! |---------|-------|-------------|-----------|
//! | `app:`  | [`StateScope::App`] | every user and session of the app | yes |
//! | `user:` | [`StateScope::User`] | every session of the same user | yes |
//! | none    | [`StateScope::Session`] | this session only | yes |
//! | `temp:` | [`StateScope::Temp`] | this in-memory session object only | **no** |
//!
//! `app:` state is visible to *all users* of an application. Do not store
//! per-user data under it.

mod event;
mod in_memory;
#[cfg(any(feature = "sqlite", feature = "postgres"))]
mod sql;

use std::collections::BTreeMap;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use event::{Event, EventActions, EventCompaction, NodeInfo, StateDelta};
pub use in_memory::InMemorySessionService;
#[cfg(any(feature = "sqlite", feature = "postgres"))]
pub use sql::SqlSessionService;

use crate::Result;
use crate::platform::Timestamp;
use crate::tool::ConfirmationRequest;

/// Prefix of application-scoped state keys.
pub const APP_PREFIX: &str = "app:";
/// Prefix of user-scoped state keys.
pub const USER_PREFIX: &str = "user:";
/// Prefix of temporary (never persisted) state keys.
pub const TEMP_PREFIX: &str = "temp:";

/// The scope of a state key, decided by its prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StateScope {
    /// `app:` keys, shared by every user and session of the application.
    App,
    /// `user:` keys, shared by every session of one user.
    User,
    /// Unprefixed keys, private to one session.
    Session,
    /// `temp:` keys, visible during the current invocation, never persisted.
    Temp,
}

impl StateScope {
    /// Splits `key` into its scope and the key without the prefix.
    ///
    /// ```
    /// use adkit::session::StateScope;
    /// assert_eq!(StateScope::of("user:name"), (StateScope::User, "name"));
    /// assert_eq!(StateScope::of("topic"), (StateScope::Session, "topic"));
    /// ```
    pub fn of(key: &str) -> (StateScope, &str) {
        if let Some(rest) = key.strip_prefix(APP_PREFIX) {
            (StateScope::App, rest)
        } else if let Some(rest) = key.strip_prefix(USER_PREFIX) {
            (StateScope::User, rest)
        } else if let Some(rest) = key.strip_prefix(TEMP_PREFIX) {
            (StateScope::Temp, rest)
        } else {
            (StateScope::Session, key)
        }
    }
}

/// The address of a session.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionKey {
    /// Application name.
    pub app_name: String,
    /// User id.
    pub user_id: String,
    /// Session id.
    pub session_id: String,
}

impl SessionKey {
    /// A key from its three parts.
    pub fn new(
        app_name: impl Into<String>,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
    ) -> Self {
        SessionKey {
            app_name: app_name.into(),
            user_id: user_id.into(),
            session_id: session_id.into(),
        }
    }
}

/// One conversation: its events and its state.
///
/// `state` as returned by a [`SessionService`] contains the session's own keys
/// plus the current `app:` and `user:` keys (with their prefixes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Session {
    /// Session id.
    pub id: String,
    /// Application name.
    pub app_name: String,
    /// User id.
    pub user_id: String,
    /// State visible to this session.
    #[serde(default)]
    pub state: BTreeMap<String, Value>,
    /// Events in the order they were appended.
    #[serde(default)]
    pub events: Vec<Event>,
    /// When the session last changed.
    #[serde(default)]
    pub last_update_time: Timestamp,
}

impl Session {
    /// The session's address.
    pub fn key(&self) -> SessionKey {
        SessionKey::new(&self.app_name, &self.user_id, &self.id)
    }

    /// Tool calls the user has been asked to confirm and has not answered,
    /// oldest first. Lets an application show the question again after a
    /// restart.
    pub fn confirmation_requests(&self) -> Vec<ConfirmationRequest> {
        crate::tool::pending_confirmations(&self.events)
    }
}

/// Applies `event` to an in-memory `session` the way every
/// [`SessionService`] must, and returns the event as it should be stored.
///
/// - A partial event is returned unchanged and not applied.
/// - `temp:` keys are written to `session.state` and then removed from the
///   returned event's delta, so they are never persisted.
/// - All other keys are written to `session.state` (with their prefixes),
///   the event is pushed onto `session.events`, and
///   `session.last_update_time` becomes the event's timestamp.
///
/// Implementations of [`SessionService`] call this on the caller's session
/// and then persist the returned event and its delta.
pub fn apply_event(session: &mut Session, mut event: Event) -> Event {
    if event.partial {
        return event;
    }
    for (key, value) in &event.actions.state_delta {
        session.state.insert(key.clone(), value.clone());
    }
    event
        .actions
        .state_delta
        .retain(|k, _| StateScope::of(k).0 != StateScope::Temp);
    session.events.push(event.clone());
    session.last_update_time = event.timestamp;
    event
}

/// Arguments for [`SessionService::create_session`].
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct CreateSessionRequest {
    /// Application name. Must not be empty.
    pub app_name: String,
    /// User id. Must not be empty.
    pub user_id: String,
    /// Session id. Generated when `None` or blank; surrounding whitespace is
    /// trimmed.
    pub session_id: Option<String>,
    /// Initial state. `app:`/`user:` keys update the shared scopes; `temp:`
    /// keys are dropped.
    pub state: BTreeMap<String, Value>,
}

impl CreateSessionRequest {
    /// A request for a new session with a generated id and empty state.
    pub fn new(app_name: impl Into<String>, user_id: impl Into<String>) -> Self {
        CreateSessionRequest {
            app_name: app_name.into(),
            user_id: user_id.into(),
            ..Default::default()
        }
    }

    /// Uses `session_id` instead of a generated id.
    pub fn with_session_id(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    /// Adds an initial state entry.
    pub fn with_state(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.state.insert(key.into(), value.into());
        self
    }
}

/// Arguments for [`SessionService::get_session`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GetSessionRequest {
    /// The session to read.
    pub key: SessionKey,
    /// Keep only the last `n` events (`Some(0)` returns no events).
    pub num_recent_events: Option<usize>,
    /// Keep only events with `timestamp >= after`.
    pub after: Option<Timestamp>,
}

impl GetSessionRequest {
    /// A request for the whole session.
    pub fn new(key: SessionKey) -> Self {
        GetSessionRequest {
            key,
            num_recent_events: None,
            after: None,
        }
    }

    /// Keep only the last `n` events.
    pub fn num_recent_events(mut self, n: usize) -> Self {
        self.num_recent_events = Some(n);
        self
    }

    /// Keep only events at or after `t`.
    pub fn after(mut self, t: Timestamp) -> Self {
        self.after = Some(t);
        self
    }
}

/// Arguments for [`SessionService::list_sessions`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ListSessionsRequest {
    /// Application name.
    pub app_name: String,
    /// Restrict to one user; `None` lists every user's sessions.
    pub user_id: Option<String>,
}

impl ListSessionsRequest {
    /// Sessions of one user of `app_name`.
    pub fn for_user(app_name: impl Into<String>, user_id: impl Into<String>) -> Self {
        ListSessionsRequest {
            app_name: app_name.into(),
            user_id: Some(user_id.into()),
        }
    }

    /// Sessions of every user of `app_name`.
    pub fn for_app(app_name: impl Into<String>) -> Self {
        ListSessionsRequest {
            app_name: app_name.into(),
            user_id: None,
        }
    }
}

/// Storage for sessions.
///
/// Methods return boxed futures so the trait can be used as
/// `Arc<dyn SessionService>`.
pub trait SessionService: Send + Sync + 'static {
    /// Creates a session.
    ///
    /// Fails with [`Error::SessionAlreadyExists`](crate::Error::SessionAlreadyExists)
    /// if the id is taken, or [`Error::InvalidArgument`](crate::Error::InvalidArgument)
    /// if `app_name` or `user_id` is empty.
    fn create_session(&self, req: CreateSessionRequest) -> BoxFuture<'_, Result<Session>>;

    /// Reads a session, or `Ok(None)` if it does not exist.
    fn get_session(&self, req: GetSessionRequest) -> BoxFuture<'_, Result<Option<Session>>>;

    /// Lists sessions with their state but **without events**.
    fn list_sessions(&self, req: ListSessionsRequest) -> BoxFuture<'_, Result<Vec<Session>>>;

    /// Deletes a session. Deleting a missing session is not an error.
    fn delete_session(&self, key: SessionKey) -> BoxFuture<'_, Result<()>>;

    /// Appends `event` to `session`, applying its state delta per
    /// [`apply_event`], persists it, and returns the stored event.
    ///
    /// Partial events are returned without being stored. Appending an event
    /// equal to one already stored (same id and fields) does nothing, so a
    /// retried call does not apply a delta twice. Fails with
    /// [`Error::SessionNotFound`](crate::Error::SessionNotFound) if the
    /// session does not exist in the store.
    fn append_event<'a>(
        &'a self,
        session: &'a mut Session,
        event: Event,
    ) -> BoxFuture<'a, Result<Event>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Platform;
    use serde_json::json;

    fn session() -> Session {
        Session {
            id: "s".into(),
            app_name: "a".into(),
            user_id: "u".into(),
            state: BTreeMap::new(),
            events: vec![],
            last_update_time: Timestamp::EPOCH,
        }
    }

    #[test]
    fn scope_of_prefixes() {
        assert_eq!(StateScope::of("app:x"), (StateScope::App, "x"));
        assert_eq!(StateScope::of("user:x"), (StateScope::User, "x"));
        assert_eq!(StateScope::of("temp:x"), (StateScope::Temp, "x"));
        assert_eq!(StateScope::of("x"), (StateScope::Session, "x"));
        assert_eq!(
            StateScope::of("application:x"),
            (StateScope::Session, "application:x")
        );
    }

    #[test]
    fn apply_event_updates_state_and_trims_temp() {
        let mut s = session();
        let e = Event::new(&Platform::system(), "i", "agent")
            .with_state("a", 1)
            .with_state("temp:t", 2)
            .with_state("user:n", "x");
        let stored = apply_event(&mut s, e.clone());
        assert_eq!(s.state.get("a"), Some(&json!(1)));
        assert_eq!(
            s.state.get("temp:t"),
            Some(&json!(2)),
            "temp visible in memory"
        );
        assert_eq!(s.state.get("user:n"), Some(&json!("x")));
        assert!(
            !stored.actions.state_delta.contains_key("temp:t"),
            "temp not persisted"
        );
        assert_eq!(s.events, vec![stored.clone()]);
        assert_eq!(s.last_update_time, e.timestamp);
    }

    #[test]
    fn apply_event_ignores_partial() {
        let mut s = session();
        let e = Event::new(&Platform::system(), "i", "agent")
            .with_partial(true)
            .with_state("a", 1);
        let out = apply_event(&mut s, e.clone());
        assert_eq!(out, e);
        assert!(s.events.is_empty());
        assert!(s.state.is_empty());
    }
}
