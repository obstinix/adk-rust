pub mod sqlite {
    // --8<-- [start:sqlite]
    use adkit::prelude::*;
    use adkit::session::SqlSessionService;

    async fn persistent_runner(agent: LlmAgent) -> adkit::Result<Runner> {
        // Creates the file and the tables if they are missing.
        // PostgreSQL works the same way: "postgres://user:pass@host/db".
        let sessions = SqlSessionService::connect("sqlite:sessions.db?mode=rwc").await?;
        Runner::builder("app", agent)
            .session_service(sessions)
            .build()
    }
    // --8<-- [end:sqlite]

    #[tokio::test]
    async fn survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("adkit-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = format!("sqlite:{}?mode=rwc", dir.join("s.db").display());
        let make = |text: &'static str| adkit::testing::MockModel::new("m").reply_text(text);
        let a = LlmAgent::builder("a").model(make("first")).build().unwrap();
        let r = Runner::builder("app", a)
            .session_service(SqlSessionService::connect(&url).await.unwrap())
            .build()
            .unwrap();
        r.ask("u", "s", "one").await.unwrap();
        drop(r);
        let model = make("second");
        let b = LlmAgent::builder("a").model(model.clone()).build().unwrap();
        let r = Runner::builder("app", b)
            .session_service(SqlSessionService::connect(&url).await.unwrap())
            .build()
            .unwrap();
        r.ask("u", "s", "two").await.unwrap();
        assert_eq!(model.requests()[0].contents.len(), 3);
    }
}
