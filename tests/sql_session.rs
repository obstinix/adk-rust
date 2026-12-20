//! A conversation survives a restart: the second process reconnects to the
//! same SQLite file and the agent sees the earlier turns.
#![cfg(all(feature = "sqlite", feature = "testing"))]

use adkit::prelude::*;
use adkit::session::SqlSessionService;
use adkit::testing::MockModel;

fn db_url(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("adkit-{}-{name}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    format!("sqlite:{}?mode=rwc", path.display()).replace('\\', "/")
}

async fn runner(url: &str, model: MockModel) -> Runner {
    let sessions = SqlSessionService::connect(url).await.unwrap();
    let agent = LlmAgent::builder("assistant")
        .model(model)
        .output_key("last_answer")
        .build()
        .unwrap();
    Runner::builder("app", agent)
        .session_service(sessions)
        .auto_create_session(true)
        .build()
        .unwrap()
}

#[tokio::test]
async fn conversation_resumes_after_restart() {
    let url = db_url("resume");

    // First "process".
    {
        let model = MockModel::new("mock").reply_text("Nice to meet you, Ada.");
        let r = runner(&url, model).await;
        let answer = r.ask("u1", "s1", "My name is Ada.").await.unwrap();
        assert_eq!(answer, "Nice to meet you, Ada.");
    }

    // Second "process": new service, new runner, same database.
    let model = MockModel::new("mock").reply_text("Your name is Ada.");
    let r = runner(&url, model.clone()).await;
    let answer = r.ask("u1", "s1", "What is my name?").await.unwrap();
    assert_eq!(answer, "Your name is Ada.");

    // The model saw the whole conversation, loaded from the database.
    let request = &model.requests()[0];
    let history: Vec<String> = request.contents.iter().map(Content::text).collect();
    assert_eq!(
        history,
        [
            "My name is Ada.",
            "Nice to meet you, Ada.",
            "What is my name?"
        ]
    );

    // State written through output_key was persisted too.
    let session = r
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u1", "s1")))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(session.state["last_answer"], "Your name is Ada.");
    assert_eq!(session.events.len(), 4);
}

#[tokio::test]
async fn in_memory_sqlite_url_works() {
    let sessions = SqlSessionService::connect("sqlite::memory:").await.unwrap();
    let s = sessions
        .create_session(CreateSessionRequest::new("app", "u").with_session_id("s"))
        .await
        .unwrap();
    assert!(
        sessions
            .get_session(GetSessionRequest::new(s.key()))
            .await
            .unwrap()
            .is_some()
    );
}
