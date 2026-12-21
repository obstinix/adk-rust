//! Artifacts: named, versioned binary or text files attached to a session or
//! a user.
//!
//! An artifact is a [`Part`] (inline data, text or a file reference) saved
//! under a file name. Each save creates a new version, numbered from 0.
//! Names starting with `user:` are user-scoped: shared by all of that user's
//! sessions. Other names belong to one session.
//!
//! Agents, tools and callbacks reach artifacts through their context
//! ([`CallbackContext::save_artifact`](crate::agent::CallbackContext::save_artifact)
//! and friends); saves are recorded in the emitted event's
//! [`EventActions::artifact_delta`](crate::session::EventActions::artifact_delta).

#[cfg(feature = "file-artifacts")]
mod file;

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use futures::future::BoxFuture;

use crate::types::{Part, PartData};
use crate::{Error, Result};

#[cfg(feature = "file-artifacts")]
pub use file::FileArtifactService;

/// Prefix of user-scoped artifact names.
pub const USER_PREFIX: &str = "user:";

/// Where an artifact lives: the owning app, user and (for session-scoped
/// names) session, plus its file name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub struct ArtifactKey {
    /// Application name.
    pub app_name: String,
    /// User id.
    pub user_id: String,
    /// Session id. Ignored for `user:` names; `None` makes any name
    /// user-scoped.
    pub session_id: Option<String>,
    /// File name, e.g. `report.pdf` or `user:avatar.png`.
    pub filename: String,
}

impl ArtifactKey {
    /// A session-scoped key (or user-scoped, if `filename` starts with `user:`).
    pub fn new(
        app_name: impl Into<String>,
        user_id: impl Into<String>,
        session_id: impl Into<String>,
        filename: impl Into<String>,
    ) -> Self {
        ArtifactKey {
            app_name: app_name.into(),
            user_id: user_id.into(),
            session_id: Some(session_id.into()),
            filename: filename.into(),
        }
    }

    /// A user-scoped key.
    pub fn for_user(
        app_name: impl Into<String>,
        user_id: impl Into<String>,
        filename: impl Into<String>,
    ) -> Self {
        ArtifactKey {
            app_name: app_name.into(),
            user_id: user_id.into(),
            session_id: None,
            filename: filename.into(),
        }
    }
}

/// Storage for artifacts.
///
/// Methods return boxed futures so the trait can be used as
/// `Arc<dyn ArtifactService>`.
pub trait ArtifactService: Send + Sync + 'static {
    /// Saves a new version and returns its number (0 for the first save).
    /// Only text, inline data and file references can be saved.
    fn save_artifact(&self, key: ArtifactKey, artifact: Part) -> BoxFuture<'_, Result<i64>>;

    /// Loads the given version, or the latest when `version` is `None`.
    /// Returns `Ok(None)` if the artifact or version does not exist.
    fn load_artifact(
        &self,
        key: ArtifactKey,
        version: Option<i64>,
    ) -> BoxFuture<'_, Result<Option<Part>>>;

    /// File names visible to a session: its own artifacts plus the user's
    /// `user:` artifacts, sorted. With `session_id: None`, only the user's.
    fn list_artifact_keys(
        &self,
        app_name: String,
        user_id: String,
        session_id: Option<String>,
    ) -> BoxFuture<'_, Result<Vec<String>>>;

    /// Deletes all versions of an artifact. Deleting a missing artifact is not
    /// an error.
    fn delete_artifact(&self, key: ArtifactKey) -> BoxFuture<'_, Result<()>>;

    /// The existing version numbers, ascending.
    fn list_versions(&self, key: ArtifactKey) -> BoxFuture<'_, Result<Vec<i64>>>;
}

/// The storage location of `key`: `(app, user, scope, filename)` where scope
/// is the session id, or `None` for user-scoped names. Session-less keys
/// for plain names are stored as `user:`-prefixed, as ADK does.
type Location = (String, String, Option<String>, String);

fn locate(key: &ArtifactKey) -> Result<Location> {
    for (name, value) in [("app_name", &key.app_name), ("user_id", &key.user_id)] {
        validate_segment(name, value)?;
    }
    if key.filename.trim().is_empty() {
        return Err(Error::InvalidArgument(
            "artifact filename must not be empty".into(),
        ));
    }
    if key.filename.starts_with(USER_PREFIX) {
        return Ok((
            key.app_name.clone(),
            key.user_id.clone(),
            None,
            key.filename.clone(),
        ));
    }
    match &key.session_id {
        Some(session) => {
            validate_segment("session_id", session)?;
            Ok((
                key.app_name.clone(),
                key.user_id.clone(),
                Some(session.clone()),
                key.filename.clone(),
            ))
        }
        None => Ok((
            key.app_name.clone(),
            key.user_id.clone(),
            None,
            format!("{USER_PREFIX}{}", key.filename),
        )),
    }
}

fn validate_segment(name: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() || value.contains(['/', '\\']) || value == "." || value == ".." {
        return Err(Error::InvalidArgument(format!(
            "{name} {value:?} is not a valid path segment"
        )));
    }
    Ok(())
}

fn validate_artifact(part: &Part) -> Result<()> {
    match part.data {
        PartData::Text(_) | PartData::InlineData(_) | PartData::FileData(_) => Ok(()),
        _ => Err(Error::InvalidArgument(
            "only text, inline data and file references can be saved as artifacts".into(),
        )),
    }
}

/// Keeps artifacts in memory. Data is lost when the value is dropped.
///
/// ```
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> adkit::Result<()> {
/// use adkit::artifact::{ArtifactKey, ArtifactService, InMemoryArtifactService};
/// use adkit::types::Part;
///
/// let artifacts = InMemoryArtifactService::new();
/// let key = ArtifactKey::new("app", "ada", "session-1", "report.txt");
/// assert_eq!(artifacts.save_artifact(key.clone(), Part::text("Draft")).await?, 0);
/// assert_eq!(artifacts.save_artifact(key.clone(), Part::text("Final")).await?, 1);
/// let latest = artifacts.load_artifact(key, None).await?;
/// assert_eq!(latest.unwrap().as_text(), Some("Final"));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Default)]
pub struct InMemoryArtifactService {
    artifacts: Mutex<BTreeMap<Location, Vec<Part>>>,
}

impl InMemoryArtifactService {
    /// An empty service.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<Location, Vec<Part>>> {
        self.artifacts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, key: &ArtifactKey, artifact: Part) -> Result<i64> {
        validate_artifact(&artifact)?;
        let location = locate(key)?;
        let mut map = self.lock();
        let versions = map.entry(location).or_default();
        versions.push(artifact);
        i64::try_from(versions.len() - 1)
            .map_err(|_| Error::LimitExceeded("too many artifact versions".into()))
    }

    fn load(&self, key: &ArtifactKey, version: Option<i64>) -> Result<Option<Part>> {
        let location = locate(key)?;
        let map = self.lock();
        let Some(versions) = map.get(&location) else {
            return Ok(None);
        };
        Ok(match version {
            None => versions.last().cloned(),
            Some(v) => usize::try_from(v)
                .ok()
                .and_then(|i| versions.get(i))
                .cloned(),
        })
    }

    fn list(&self, app: &str, user: &str, session: Option<&str>) -> Result<Vec<String>> {
        validate_segment("app_name", app)?;
        validate_segment("user_id", user)?;
        let map = self.lock();
        let mut names: Vec<String> = map
            .keys()
            .filter(|(a, u, scope, _)| {
                a == app && u == user && (scope.is_none() || scope.as_deref() == session)
            })
            .map(|(_, _, _, name)| name.clone())
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }
}

impl ArtifactService for InMemoryArtifactService {
    fn save_artifact(&self, key: ArtifactKey, artifact: Part) -> BoxFuture<'_, Result<i64>> {
        Box::pin(async move { self.save(&key, artifact) })
    }

    fn load_artifact(
        &self,
        key: ArtifactKey,
        version: Option<i64>,
    ) -> BoxFuture<'_, Result<Option<Part>>> {
        Box::pin(async move { self.load(&key, version) })
    }

    fn list_artifact_keys(
        &self,
        app_name: String,
        user_id: String,
        session_id: Option<String>,
    ) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move { self.list(&app_name, &user_id, session_id.as_deref()) })
    }

    fn delete_artifact(&self, key: ArtifactKey) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let location = locate(&key)?;
            self.lock().remove(&location);
            Ok(())
        })
    }

    fn list_versions(&self, key: ArtifactKey) -> BoxFuture<'_, Result<Vec<i64>>> {
        Box::pin(async move {
            let location = locate(&key)?;
            let n = self.lock().get(&location).map_or(0, Vec::len);
            Ok((0..n).filter_map(|i| i64::try_from(i).ok()).collect())
        })
    }
}
