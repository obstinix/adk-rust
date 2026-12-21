pub mod handling {
    // --8<-- [start:handle]
    use adkit::Error;
    use adkit::prelude::*;

    /// What the application shows for one message.
    async fn answer(runner: &Runner, user: &str, session: &str, text: &str) -> String {
        match runner.ask(user, session, text).await {
            Ok(reply) => reply,
            // The agent stopped to ask the user something.
            Err(Error::InputRequired { .. }) => "Please approve or reject first.".into(),
            // Another turn is still running in this session.
            Err(Error::SessionBusy { .. }) => "One moment, still answering.".into(),
            // The model declined, for example for safety.
            Err(Error::ModelError { code, .. }) => format!("I can't answer that ({code})."),
            // Overloaded provider, broken connection, timeout.
            Err(e) if e.is_transient() => "Please try again in a minute.".into(),
            Err(e) => {
                tracing::error!(error = %e, "the turn failed");
                "Something went wrong on our side.".into()
            }
        }
    }
    // --8<-- [end:handle]

    #[tokio::test]
    async fn each_failure_has_an_answer() -> adkit::Result<()> {
        use adkit::testing::MockModel;
        let mut blocked = LlmResponse::default();
        blocked.error_code = Some("SAFETY".into());
        let model = MockModel::new("m")
            .reply_text("Hi.")
            .reply(blocked)
            .reply_error(Error::Timeout(std::time::Duration::from_secs(5)))
            .reply_error(Error::InvalidResponse("garbage".into()));
        let agent = LlmAgent::builder("a").model(model).build()?;
        let runner = Runner::builder("app", agent).build()?;
        assert_eq!(answer(&runner, "u", "s", "1").await, "Hi.");
        assert_eq!(
            answer(&runner, "u", "s", "2").await,
            "I can't answer that (SAFETY)."
        );
        assert_eq!(
            answer(&runner, "u", "s", "3").await,
            "Please try again in a minute."
        );
        assert_eq!(
            answer(&runner, "u", "s", "4").await,
            "Something went wrong on our side."
        );
        Ok(())
    }
}

pub mod own {
    // --8<-- [start:own]
    use adkit::Error;

    #[derive(Debug, thiserror::Error)]
    #[error("only {left} seats left")]
    struct SoldOut {
        left: u32,
    }

    fn reserve(seats: u32) -> adkit::Result<()> {
        if seats > 2 {
            return Err(Error::other(SoldOut { left: 2 }));
        }
        Ok(())
    }

    fn seats_left(error: &Error) -> Option<u32> {
        match error {
            Error::Other(source) => source.downcast_ref::<SoldOut>().map(|e| e.left),
            _ => None,
        }
    }
    // --8<-- [end:own]

    #[test]
    fn the_source_survives() {
        let error = reserve(5).unwrap_err();
        assert_eq!(seats_left(&error), Some(2));
        assert_eq!(error.to_string(), "only 2 seats left");
    }
}

pub mod recovery {
    // --8<-- [start:fallback]
    use adkit::plugin::Plugin;
    use adkit::prelude::*;
    use futures::future::BoxFuture;

    /// Answers in place of a model that cannot be reached.
    struct Apology;

    impl Plugin for Apology {
        fn name(&self) -> &str {
            "apology"
        }

        fn on_model_error<'a>(
            &'a self,
            _ctx: CallbackContext,
            error: &'a adkit::Error,
        ) -> BoxFuture<'a, adkit::Result<Option<LlmResponse>>> {
            Box::pin(async move {
                Ok(error
                    .is_transient()
                    .then(|| LlmResponse::text("I can't think right now. Please try again.")))
            })
        }
    }
    // --8<-- [end:fallback]

    #[tokio::test]
    async fn the_turn_succeeds() -> adkit::Result<()> {
        let model = adkit::testing::MockModel::new("m")
            .reply_error(adkit::Error::Timeout(std::time::Duration::from_secs(1)));
        let agent = LlmAgent::builder("a").model(model).build()?;
        let runner = Runner::builder("app", agent).plugin(Apology).build()?;
        assert_eq!(
            runner.ask("u", "s", "hi").await?,
            "I can't think right now. Please try again."
        );
        Ok(())
    }
}
