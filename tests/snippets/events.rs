pub mod reading {
    // --8<-- [start:describe]
    use adkit::prelude::*;
    use futures::TryStreamExt;

    /// Says in a line what an event records.
    fn describe(event: &Event) -> String {
        let who = &event.author;
        if let Some(code) = &event.error_code {
            return format!("{who} failed: {code}");
        }
        if let Some(call) = event.function_calls().next() {
            return format!("{who} calls {}", call.name);
        }
        if let Some(result) = event.function_responses().next() {
            return format!("{who} got a result from {}", result.name);
        }
        if event.is_final_response() {
            return format!("{who} answers: {}", event.text());
        }
        format!("{who}: {}", event.text())
    }

    async fn trace(runner: &Runner, text: &str) -> adkit::Result<Vec<String>> {
        let turn = runner.run("ada", "s1", Content::user(text));
        turn.map_ok(|event| describe(&event)).try_collect().await
    }
    // --8<-- [end:describe]

    #[tokio::test]
    async fn a_tool_turn_is_three_events() -> adkit::Result<()> {
        use adkit::testing::MockModel;
        use serde_json::json;
        let model = MockModel::new("m")
            .reply_function_call(
                "get_weather",
                json!({"city": "Oslo"}).as_object().unwrap().clone(),
            )
            .reply_text("It is 4 °C.");
        let weather = FunctionTool::new(
            "get_weather",
            "Weather.",
            |_: serde_json::Value, _: ToolContext| async move { Ok(json!({"temp_c": 4})) },
        )?;
        let agent = LlmAgent::builder("assistant")
            .model(model)
            .tool(weather)
            .build()?;
        let runner = Runner::builder("app", agent).build()?;
        assert_eq!(
            trace(&runner, "Weather in Oslo?").await?,
            [
                "assistant calls get_weather",
                "assistant got a result from get_weather",
                "assistant answers: It is 4 °C.",
            ]
        );
        // The session also holds the user's message.
        let key = SessionKey::new("app", "ada", "s1");
        let stored = runner
            .session_service()
            .get_session(GetSessionRequest::new(key))
            .await?;
        assert_eq!(stored.unwrap().events.len(), 4);
        Ok(())
    }
}

pub mod content {
    use adkit::prelude::*;

    #[test]
    fn a_message_with_a_picture() {
        let png_bytes = vec![0x89, 0x50, 0x4e, 0x47];
        // --8<-- [start:content]
        use adkit::types::{FileData, PartData};

        let question = Content::new(
            Role::User,
            [
                Part::text("What is in these pictures?"),
                Part::inline_data("image/png", png_bytes), // sent with the request
                Part::new(PartData::FileData(FileData {
                    file_uri: "gs://my-bucket/photo.jpg".into(), // fetched by the provider
                    mime_type: Some("image/jpeg".into()),
                    display_name: None,
                })),
            ],
        );
        assert_eq!(question.text(), "What is in these pictures?");
        // --8<-- [end:content]
        assert_eq!(question.parts.len(), 3);
    }

    #[test]
    fn parts_are_matched_by_payload() {
        let message = Content::model("Hello");
        // --8<-- [start:parts]
        for part in &message.parts {
            match &part.data {
                PartData::Text(text) if part.thought => println!("(thinking) {text}"),
                PartData::Text(text) => println!("{text}"),
                PartData::FunctionCall(call) => {
                    println!("calls {} with {:?}", call.name, call.args)
                }
                PartData::InlineData(blob) => {
                    println!("{} bytes of {}", blob.data.len(), blob.mime_type)
                }
                _ => {} // the enum may gain variants
            }
        }
        // --8<-- [end:parts]
    }
}

pub mod emitting {
    use adkit::prelude::*;
    use futures::{StreamExt, stream};

    // --8<-- [start:emit]
    /// Marks an order as packed: one event with a message, a state change and
    /// data for the application.
    fn packer() -> adkit::Result<FnAgent> {
        FnAgent::new("packer", |ctx: InvocationContext| {
            let mut event = ctx
                .new_event() // fills in the author, turn and branch
                .with_content(Content::model("Packed."))
                .with_state("status", "packed");
            let details = serde_json::json!({ "warehouse": "north" });
            event.custom_metadata = details.as_object().cloned();
            stream::once(async move { Ok(event) }).boxed()
        })
    }
    // --8<-- [end:emit]

    #[tokio::test]
    async fn the_event_is_stored_with_its_metadata() -> adkit::Result<()> {
        let runner = Runner::builder("shop", packer()?).build()?;
        assert_eq!(runner.ask("ada", "s1", "Pack it").await?, "Packed.");
        let key = SessionKey::new("shop", "ada", "s1");
        let session = runner
            .session_service()
            .get_session(GetSessionRequest::new(key))
            .await?
            .unwrap();
        assert_eq!(session.state["status"], "packed");
        assert_eq!(
            session.events[1].custom_metadata.as_ref().unwrap()["warehouse"],
            "north"
        );
        Ok(())
    }
}

pub mod json {
    use adkit::prelude::*;

    #[test]
    fn camel_case_and_seconds() -> adkit::Result<()> {
        use adkit::platform::{ManualClock, SequentialIds};
        let platform = Platform::new(
            ManualClock::new(Timestamp::from_secs_f64(1_767_225_600.0)),
            SequentialIds::new("event"),
        );
        let event = Event::new(&platform, "e-1", "packer")
            .with_content(Content::model("Packed."))
            .with_state("status", "packed");
        let json = serde_json::to_value(&event)?;
        assert_eq!(json["id"], "event-1");
        assert_eq!(json["invocationId"], "e-1");
        assert_eq!(json["author"], "packer");
        assert_eq!(json["timestamp"], 1_767_225_600.0);
        assert_eq!(json["content"]["role"], "model");
        assert_eq!(json["content"]["parts"][0]["text"], "Packed.");
        assert_eq!(json["actions"]["stateDelta"]["status"], "packed");
        println!("{}", serde_json::to_string_pretty(&event)?);
        let back: Event = serde_json::from_value(json)?;
        assert_eq!(back, event);
        Ok(())
    }
}
