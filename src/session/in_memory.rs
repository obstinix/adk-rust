//! An in-process [`SessionService`].

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use futures::future::BoxFuture;
use serde_json::Value;

use super::{
    APP_PREFIX, CreateSessionRequest, Event, GetSessionRequest, ListSessionsRequest, Session,
    SessionKey, SessionService, StateScope, USER_PREFIX, apply_event,
};
use crate::platform::Platform;
use crate::{Error, Result};

type StateMap = BTreeMap<String, Value>;

/// Keeps sessions in memory. Data is lost when the value is dropped.
///
/// Suitable for tests, examples and single-process applications. Stored data
/// is copied in and out, so changing a returned [`Session`] does not change
/// what is stored. Sessions are listed in session-id order.
///
/// ```
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::prelude::*;
///
/// let sessions = InMemorySessionService::new();
/// let mut session = sessions
///     .create_session(CreateSessionRequest::new("app", "ada").with_state("topic", "tea"))
///     .await?;
/// let event = Event::new(&Platform::system(), "turn-1", "user").with_content(Content::user("Hi"));
/// sessions.append_event(&mut session, event).await?;
///
/// let stored = sessions.get_session(GetSessionRequest::new(session.key())).await?;
/// assert_eq!(stored, Some(session));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Default)]
pub struct InMemorySessionService {
    platform: Platform,
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    /// Sessions with only their session-scoped state.
    sessions: BTreeMap<SessionKey, Session>,
    /// `app:` state per app, stored without the prefix.
    app_state: BTreeMap<String, StateMap>,
    /// `user:` state per (app, user), stored without the prefix.
    user_state: BTreeMap<(String, String), StateMap>,
}

impl InMemorySessionService {
    /// An empty service using the wall clock and UUID session ids.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty service that takes session ids and times from `platform`.
    pub fn with_platform(platform: Platform) -> Self {
        InMemorySessionService {
            platform,
            inner: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn create(&self, req: CreateSessionRequest) -> Result<Session> {
        require_non_empty("app_name", &req.app_name)?;
        require_non_empty("user_id", &req.user_id)?;
        let session_id = match req.session_id.as_deref().map(str::trim) {
            Some(id) if !id.is_empty() => id.to_owned(),
            _ => self.platform.new_id(),
        };
        let key = SessionKey::new(&req.app_name, &req.user_id, &session_id);

        let mut inner = self.lock();
        if inner.sessions.contains_key(&key) {
            return Err(Error::SessionAlreadyExists {
                app_name: key.app_name,
                user_id: key.user_id,
                session_id: key.session_id,
            });
        }
        let session_state = inner.store_shared_state(&key, &req.state);
        let session = Session {
            id: session_id,
            app_name: req.app_name,
            user_id: req.user_id,
            state: session_state,
            events: Vec::new(),
            last_update_time: self.platform.now(),
        };
        inner.sessions.insert(key, session.clone());
        Ok(inner.merged(session))
    }

    fn get(&self, req: GetSessionRequest) -> Result<Option<Session>> {
        let key = SessionKey {
            session_id: req.key.session_id.trim().to_owned(),
            ..req.key
        };
        let inner = self.lock();
        let Some(stored) = inner.sessions.get(&key) else {
            return Ok(None);
        };
        let mut session = stored.clone();
        if let Some(after) = req.after {
            session.events.retain(|e| e.timestamp >= after);
        }
        if let Some(n) = req.num_recent_events {
            let skip = session.events.len().saturating_sub(n);
            session.events.drain(..skip);
        }
        Ok(Some(inner.merged(session)))
    }

    fn list(&self, req: ListSessionsRequest) -> Result<Vec<Session>> {
        let inner = self.lock();
        Ok(inner
            .sessions
            .iter()
            .filter(|(k, _)| {
                k.app_name == req.app_name && req.user_id.as_ref().is_none_or(|u| &k.user_id == u)
            })
            .map(|(_, s)| {
                let mut s = s.clone();
                s.events.clear();
                inner.merged(s)
            })
            .collect())
    }

    fn delete(&self, key: SessionKey) {
        self.lock().sessions.remove(&key);
    }

    fn append(&self, session: &mut Session, event: Event) -> Result<Event> {
        if event.partial {
            return Ok(event);
        }
        let key = session.key();
        let mut inner = self.lock();
        let Some(stored) = inner.sessions.get(&key) else {
            return Err(Error::SessionNotFound {
                app_name: key.app_name,
                user_id: key.user_id,
                session_id: key.session_id,
            });
        };

        // An equal re-delivery (same id and fields) is a no-op.
        let mut trimmed = event.clone();
        trimmed
            .actions
            .state_delta
            .retain(|k, _| StateScope::of(k).0 != StateScope::Temp);
        if stored
            .events
            .iter()
            .any(|e| e.id == trimmed.id && *e == trimmed)
        {
            return Ok(trimmed);
        }

        let event = apply_event(session, event);
        let session_delta = inner.store_shared_state(&key, &event.actions.state_delta);
        let stored = inner
            .sessions
            .get_mut(&key)
            .expect("session presence checked above while holding the lock");
        stored.state.extend(session_delta);
        stored.events.push(event.clone());
        stored.last_update_time = event.timestamp;
        Ok(event)
    }
}

impl Inner {
    /// Writes the `app:` and `user:` entries of `delta` to the shared scopes
    /// and returns the session-scoped entries. `temp:` entries are dropped.
    fn store_shared_state(&mut self, key: &SessionKey, delta: &StateMap) -> StateMap {
        let mut session_delta = StateMap::new();
        for (k, v) in delta {
            match StateScope::of(k) {
                (StateScope::App, rest) => {
                    self.app_state
                        .entry(key.app_name.clone())
                        .or_default()
                        .insert(rest.to_owned(), v.clone());
                }
                (StateScope::User, rest) => {
                    self.user_state
                        .entry((key.app_name.clone(), key.user_id.clone()))
                        .or_default()
                        .insert(rest.to_owned(), v.clone());
                }
                (StateScope::Session, _) => {
                    session_delta.insert(k.clone(), v.clone());
                }
                (StateScope::Temp, _) => {}
            }
        }
        session_delta
    }

    /// Adds the current `app:` and `user:` state to a copy of a session.
    fn merged(&self, mut session: Session) -> Session {
        if let Some(app) = self.app_state.get(&session.app_name) {
            for (k, v) in app {
                session.state.insert(format!("{APP_PREFIX}{k}"), v.clone());
            }
        }
        if let Some(user) = self
            .user_state
            .get(&(session.app_name.clone(), session.user_id.clone()))
        {
            for (k, v) in user {
                session.state.insert(format!("{USER_PREFIX}{k}"), v.clone());
            }
        }
        session
    }
}

fn require_non_empty(name: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Error::InvalidArgument(format!("{name} must not be empty")))
    } else {
        Ok(())
    }
}

impl SessionService for InMemorySessionService {
    fn create_session(&self, req: CreateSessionRequest) -> BoxFuture<'_, Result<Session>> {
        Box::pin(async move { self.create(req) })
    }

    fn get_session(&self, req: GetSessionRequest) -> BoxFuture<'_, Result<Option<Session>>> {
        Box::pin(async move { self.get(req) })
    }

    fn list_sessions(&self, req: ListSessionsRequest) -> BoxFuture<'_, Result<Vec<Session>>> {
        Box::pin(async move { self.list(req) })
    }

    fn delete_session(&self, key: SessionKey) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.delete(key);
            Ok(())
        })
    }

    fn append_event<'a>(
        &'a self,
        session: &'a mut Session,
        event: Event,
    ) -> BoxFuture<'a, Result<Event>> {
        Box::pin(async move { self.append(session, event) })
    }
}
