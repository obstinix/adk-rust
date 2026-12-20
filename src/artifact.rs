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

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use futures::future::BoxFuture;

use crate::types::{Part, PartData};
use crate::{Error, Result};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CodeExecutionResult, Part};

    fn key(session: &str, name: &str) -> ArtifactKey {
        ArtifactKey::new("app", "u", session, name)
    }

    #[tokio::test]
    async fn versions_increase_and_load() {
        let s = InMemoryArtifactService::new();
        assert_eq!(
            s.save_artifact(key("s1", "a.txt"), Part::text("v0"))
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            s.save_artifact(key("s1", "a.txt"), Part::text("v1"))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            s.load_artifact(key("s1", "a.txt"), None).await.unwrap(),
            Some(Part::text("v1"))
        );
        assert_eq!(
            s.load_artifact(key("s1", "a.txt"), Some(0)).await.unwrap(),
            Some(Part::text("v0"))
        );
        assert_eq!(
            s.load_artifact(key("s1", "a.txt"), Some(2)).await.unwrap(),
            None
        );
        assert_eq!(
            s.load_artifact(key("s1", "a.txt"), Some(-1)).await.unwrap(),
            None
        );
        assert_eq!(
            s.load_artifact(key("s1", "missing"), None).await.unwrap(),
            None
        );
        assert_eq!(
            s.list_versions(key("s1", "a.txt")).await.unwrap(),
            vec![0, 1]
        );
    }

    #[tokio::test]
    async fn scopes() {
        let s = InMemoryArtifactService::new();
        s.save_artifact(key("s1", "notes.txt"), Part::text("s1"))
            .await
            .unwrap();
        s.save_artifact(key("s1", "user:profile"), Part::text("shared"))
            .await
            .unwrap();
        s.save_artifact(
            ArtifactKey::for_user("app", "u", "avatar.png"),
            Part::inline_data("image/png", vec![1]),
        )
        .await
        .unwrap();

        // Another session of the same user sees only user-scoped artifacts.
        assert_eq!(
            s.load_artifact(key("s2", "notes.txt"), None).await.unwrap(),
            None
        );
        assert_eq!(
            s.load_artifact(key("s2", "user:profile"), None)
                .await
                .unwrap(),
            Some(Part::text("shared"))
        );
        assert!(
            s.load_artifact(key("s2", "user:avatar.png"), None)
                .await
                .unwrap()
                .is_some()
        );

        let listed = s
            .list_artifact_keys("app".into(), "u".into(), Some("s1".into()))
            .await
            .unwrap();
        assert_eq!(listed, ["notes.txt", "user:avatar.png", "user:profile"]);
        let listed = s
            .list_artifact_keys("app".into(), "u".into(), Some("s2".into()))
            .await
            .unwrap();
        assert_eq!(listed, ["user:avatar.png", "user:profile"]);
        // Another user sees nothing.
        assert!(
            s.list_artifact_keys("app".into(), "v".into(), Some("s1".into()))
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn delete_and_validation() {
        let s = InMemoryArtifactService::new();
        s.save_artifact(key("s1", "a"), Part::text("x"))
            .await
            .unwrap();
        s.delete_artifact(key("s1", "a")).await.unwrap();
        s.delete_artifact(key("s1", "a")).await.unwrap();
        assert!(s.list_versions(key("s1", "a")).await.unwrap().is_empty());

        assert!(
            s.save_artifact(key("s1", ""), Part::text("x"))
                .await
                .is_err()
        );
        assert!(
            s.save_artifact(key("../s", "a"), Part::text("x"))
                .await
                .is_err()
        );
        assert!(
            s.save_artifact(ArtifactKey::new("a/b", "u", "s", "f"), Part::text("x"))
                .await
                .is_err()
        );
        let code = Part::new(PartData::CodeExecutionResult(CodeExecutionResult {
            outcome: "OUTCOME_OK".into(),
            output: None,
        }));
        assert!(s.save_artifact(key("s1", "c"), code).await.is_err());
    }
}
