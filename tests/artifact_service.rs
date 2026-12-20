//! Behavior every `ArtifactService` must have, run against the in-memory
//! service and (feature `file-artifacts`) the file service.

use std::sync::Arc;

use adkit::artifact::{ArtifactKey, ArtifactService, InMemoryArtifactService};
use adkit::types::{CodeExecutionResult, Part, PartData};

fn key(session: &str, name: &str) -> ArtifactKey {
    ArtifactKey::new("app", "u", session, name)
}

fn in_memory() -> Arc<dyn ArtifactService> {
    Arc::new(InMemoryArtifactService::new())
}

#[cfg(feature = "file-artifacts")]
fn temp_root(name: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "adkit-artifacts-{}-{name}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[cfg(feature = "file-artifacts")]
fn files() -> Arc<dyn ArtifactService> {
    Arc::new(adkit::artifact::FileArtifactService::new(temp_root(
        "suite",
    )))
}

async fn versions_increase_and_load(s: Arc<dyn ArtifactService>) {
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

async fn binary_data_round_trips(s: Arc<dyn ArtifactService>) {
    let data: Vec<u8> = (0..=255).collect();
    let part = Part::inline_data("application/octet-stream", data);
    s.save_artifact(key("s1", "blob.bin"), part.clone())
        .await
        .unwrap();
    assert_eq!(
        s.load_artifact(key("s1", "blob.bin"), None).await.unwrap(),
        Some(part)
    );
}

async fn scopes(s: Arc<dyn ArtifactService>) {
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
    let user_only = s
        .list_artifact_keys("app".into(), "u".into(), None)
        .await
        .unwrap();
    assert_eq!(user_only, ["user:avatar.png", "user:profile"]);
    // Another user sees nothing.
    assert!(
        s.list_artifact_keys("app".into(), "v".into(), Some("s1".into()))
            .await
            .unwrap()
            .is_empty()
    );
}

async fn unusual_names(s: Arc<dyn ArtifactService>) {
    for name in [
        "dir/sub/file.txt",
        "CON",
        "naïve 文件.md",
        "trailing.",
        "100%_done",
    ] {
        s.save_artifact(key("s:1", name), Part::text(name))
            .await
            .unwrap();
        assert_eq!(
            s.load_artifact(key("s:1", name), None).await.unwrap(),
            Some(Part::text(name)),
            "{name}"
        );
    }
    let listed = s
        .list_artifact_keys("app".into(), "u".into(), Some("s:1".into()))
        .await
        .unwrap();
    assert_eq!(listed.len(), 5);
}

async fn delete_and_validation(s: Arc<dyn ArtifactService>) {
    s.save_artifact(key("s1", "a"), Part::text("x"))
        .await
        .unwrap();
    s.delete_artifact(key("s1", "a")).await.unwrap();
    s.delete_artifact(key("s1", "a")).await.unwrap();
    assert!(s.list_versions(key("s1", "a")).await.unwrap().is_empty());
    assert!(
        s.list_artifact_keys("app".into(), "u".into(), Some("s1".into()))
            .await
            .unwrap()
            .is_empty()
    );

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

async fn concurrent_saves_get_distinct_versions(s: Arc<dyn ArtifactService>) {
    let mut handles = Vec::new();
    for i in 0..10 {
        let s = s.clone();
        handles.push(tokio::spawn(async move {
            s.save_artifact(key("s1", "log"), Part::text(i.to_string()))
                .await
                .unwrap()
        }));
    }
    let mut versions = Vec::new();
    for h in handles {
        versions.push(h.await.unwrap());
    }
    versions.sort_unstable();
    assert_eq!(versions, (0..10).collect::<Vec<i64>>());
    assert_eq!(s.list_versions(key("s1", "log")).await.unwrap().len(), 10);
}

macro_rules! suite {
    ($backend:ident => $make:expr) => {
        mod $backend {
            use super::*;
            #[tokio::test]
            async fn versions_increase_and_load() {
                super::versions_increase_and_load($make).await;
            }
            #[tokio::test]
            async fn binary_data_round_trips() {
                super::binary_data_round_trips($make).await;
            }
            #[tokio::test]
            async fn scopes() {
                super::scopes($make).await;
            }
            #[tokio::test]
            async fn unusual_names() {
                super::unusual_names($make).await;
            }
            #[tokio::test]
            async fn delete_and_validation() {
                super::delete_and_validation($make).await;
            }
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
            async fn concurrent_saves_get_distinct_versions() {
                super::concurrent_saves_get_distinct_versions($make).await;
            }
        }
    };
}

suite!(memory => in_memory());
#[cfg(feature = "file-artifacts")]
suite!(file => files());

#[cfg(feature = "file-artifacts")]
#[tokio::test]
async fn files_survive_a_new_service_instance() {
    use adkit::artifact::FileArtifactService;
    let root = temp_root("restart");
    let first = FileArtifactService::new(&root);
    first
        .save_artifact(key("s1", "user:prefs.json"), Part::text("{}"))
        .await
        .unwrap();
    first
        .save_artifact(key("s1", "user:prefs.json"), Part::text("{\"a\":1}"))
        .await
        .unwrap();
    drop(first);

    let second = FileArtifactService::new(&root);
    assert_eq!(
        second
            .list_versions(key("s2", "user:prefs.json"))
            .await
            .unwrap(),
        [0, 1]
    );
    assert_eq!(
        second
            .load_artifact(key("s2", "user:prefs.json"), None)
            .await
            .unwrap(),
        Some(Part::text("{\"a\":1}"))
    );
    assert_eq!(
        second
            .save_artifact(key("s2", "user:prefs.json"), Part::text("v2"))
            .await
            .unwrap(),
        2
    );
}
