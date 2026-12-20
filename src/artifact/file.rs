//! An [`ArtifactService`] that keeps artifacts in a directory (feature
//! `file-artifacts`).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use tokio::fs;
use tokio::io::AsyncWriteExt;

use super::{ArtifactKey, ArtifactService, Location, locate, validate_artifact, validate_segment};
use crate::types::Part;
use crate::{Error, Result};

/// Longest encoded path component accepted (most file systems allow 255
/// bytes).
const MAX_COMPONENT: usize = 200;

/// Keeps artifacts as files under a root directory.
///
/// ```no_run
/// use adkit::artifact::FileArtifactService;
///
/// let artifacts = FileArtifactService::new("./artifacts");
/// ```
///
/// Layout, with every name percent-encoded so any app, user, session or
/// file name is a safe path component on every platform:
///
/// ```text
/// <root>/<app>/<user>/user/<filename>/<version>.json        user: names
/// <root>/<app>/<user>/sessions/<session>/<filename>/<version>.json
/// ```
///
/// Each version file holds the saved [`Part`] as JSON. A save claims its
/// version number by creating the file exclusively, so concurrent saves
/// never overwrite each other, and writes it before it becomes visible
/// under its final name. The root directory is created on first save.
#[derive(Clone, Debug)]
pub struct FileArtifactService {
    root: PathBuf,
}

impl FileArtifactService {
    /// A service storing artifacts under `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        FileArtifactService { root: root.into() }
    }

    /// The root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn user_dir(&self, app: &str, user: &str) -> Result<PathBuf> {
        Ok(self.root.join(encode(app)?).join(encode(user)?))
    }

    fn artifact_dir(&self, loc: &Location) -> Result<PathBuf> {
        let (app, user, scope, name) = loc;
        let base = self.user_dir(app, user)?;
        let scoped = match scope {
            None => base.join("user"),
            Some(session) => base.join("sessions").join(encode(session)?),
        };
        Ok(scoped.join(encode(name)?))
    }

    async fn versions(dir: &Path) -> Result<Vec<i64>> {
        let mut entries = match fs::read_dir(dir).await {
            Ok(e) => e,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io(e)),
        };
        let mut versions = Vec::new();
        while let Some(entry) = entries.next_entry().await.map_err(io)? {
            let name = entry.file_name();
            if let Some(v) = name
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .and_then(|n| n.parse::<i64>().ok())
            {
                versions.push(v);
            }
        }
        versions.sort_unstable();
        Ok(versions)
    }

    async fn save(&self, key: &ArtifactKey, artifact: Part) -> Result<i64> {
        validate_artifact(&artifact)?;
        let dir = self.artifact_dir(&locate(key)?)?;
        fs::create_dir_all(&dir).await.map_err(io)?;
        let body = serde_json::to_vec(&artifact)?;
        let mut version = Self::versions(&dir).await?.last().map_or(0, |v| v + 1);
        loop {
            // Write under a temporary name, then claim the version number:
            // `hard_link` fails if the version already exists.
            let tmp = dir.join(format!(".{version}.{}.tmp", uuid::Uuid::new_v4()));
            let mut file = fs::File::create(&tmp).await.map_err(io)?;
            file.write_all(&body).await.map_err(io)?;
            file.sync_all().await.map_err(io)?;
            drop(file);
            let target = dir.join(format!("{version}.json"));
            let claimed = fs::hard_link(&tmp, &target).await;
            let _ = fs::remove_file(&tmp).await;
            match claimed {
                Ok(()) => return Ok(version),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => version += 1,
                Err(e) => return Err(io(e)),
            }
        }
    }

    async fn load(&self, key: &ArtifactKey, version: Option<i64>) -> Result<Option<Part>> {
        let dir = self.artifact_dir(&locate(key)?)?;
        let version = match version {
            Some(v) if v < 0 => return Ok(None),
            Some(v) => v,
            None => match Self::versions(&dir).await?.last() {
                Some(v) => *v,
                None => return Ok(None),
            },
        };
        match fs::read(dir.join(format!("{version}.json"))).await {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    async fn names_in(dir: &Path, out: &mut Vec<String>) -> Result<()> {
        let mut entries = match fs::read_dir(dir).await {
            Ok(e) => e,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io(e)),
        };
        while let Some(entry) = entries.next_entry().await.map_err(io)? {
            let has_versions = !Self::versions(&entry.path()).await?.is_empty();
            if let (true, Some(name)) = (has_versions, entry.file_name().to_str()) {
                out.push(decode(name)?);
            }
        }
        Ok(())
    }

    async fn list(&self, app: &str, user: &str, session: Option<&str>) -> Result<Vec<String>> {
        validate_segment("app_name", app)?;
        validate_segment("user_id", user)?;
        let base = self.user_dir(app, user)?;
        let mut names = Vec::new();
        Self::names_in(&base.join("user"), &mut names).await?;
        if let Some(session) = session {
            validate_segment("session_id", session)?;
            Self::names_in(&base.join("sessions").join(encode(session)?), &mut names).await?;
        }
        names.sort();
        names.dedup();
        Ok(names)
    }

    async fn delete(&self, key: &ArtifactKey) -> Result<()> {
        let dir = self.artifact_dir(&locate(key)?)?;
        match fs::remove_dir_all(&dir).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io(e)),
        }
    }
}

fn io(e: std::io::Error) -> Error {
    Error::Storage(Box::new(e))
}

/// Encodes a name as one safe path component: `_` followed by the name
/// with every byte outside `A-Z a-z 0-9 - .` written as `%XX` (and `_`
/// itself encoded). The leading `_` avoids names that are special on some
/// platforms, such as `.`, `..`, `CON` or `NUL`.
fn encode(name: &str) -> Result<String> {
    let mut out = String::from("_");
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'.' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    // A trailing dot or space is dropped by Windows; keep it distinct.
    if out.ends_with('.') {
        out.pop();
        out.push_str("%2E");
    }
    if out.len() > MAX_COMPONENT {
        return Err(Error::InvalidArgument(format!(
            "name is too long to store as a file: {name:?}"
        )));
    }
    Ok(out)
}

fn decode(component: &str) -> Result<String> {
    let bad = || Error::Storage(format!("unexpected file in artifact store: {component:?}").into());
    let s = component.strip_prefix('_').ok_or_else(bad)?;
    let mut bytes = Vec::with_capacity(s.len());
    let mut iter = s.bytes();
    while let Some(b) = iter.next() {
        if b == b'%' {
            let hex = [iter.next().ok_or_else(bad)?, iter.next().ok_or_else(bad)?];
            let hex = std::str::from_utf8(&hex).map_err(|_| bad())?;
            bytes.push(u8::from_str_radix(hex, 16).map_err(|_| bad())?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).map_err(|_| bad())
}

impl ArtifactService for FileArtifactService {
    fn save_artifact(&self, key: ArtifactKey, artifact: Part) -> BoxFuture<'_, Result<i64>> {
        Box::pin(async move { self.save(&key, artifact).await })
    }

    fn load_artifact(
        &self,
        key: ArtifactKey,
        version: Option<i64>,
    ) -> BoxFuture<'_, Result<Option<Part>>> {
        Box::pin(async move { self.load(&key, version).await })
    }

    fn list_artifact_keys(
        &self,
        app_name: String,
        user_id: String,
        session_id: Option<String>,
    ) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async move { self.list(&app_name, &user_id, session_id.as_deref()).await })
    }

    fn delete_artifact(&self, key: ArtifactKey) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.delete(&key).await })
    }

    fn list_versions(&self, key: ArtifactKey) -> BoxFuture<'_, Result<Vec<i64>>> {
        Box::pin(async move { Self::versions(&self.artifact_dir(&locate(&key)?)?).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_round_trips_and_is_safe() {
        for name in [
            "a.txt",
            "user:avatar.png",
            "dir/sub\\file",
            "..",
            ".",
            "CON",
            "nul.txt",
            "trailing.",
            "naïve 文件.md",
            "100%_done",
        ] {
            let enc = encode(name).unwrap();
            assert!(enc.starts_with('_'), "{enc}");
            assert!(
                enc.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._%".contains(&b)),
                "{enc}"
            );
            assert!(!enc.ends_with('.'), "{enc}");
            assert_eq!(decode(&enc).unwrap(), name);
        }
        assert!(encode(&"x".repeat(300)).is_err());
        assert!(decode("no-prefix").is_err());
    }
}
