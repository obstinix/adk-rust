//! The landing page's example and the data its event ledger shows.
//!
//! `turn_matches_the_page` runs the example's agent with a scripted model and
//! a fixed clock and ids, and checks that the events stored in the session
//! are exactly the ones in docs/assets/landing/turn.json, which the landing
//! page displays. Regenerate the file with
//! `ADKIT_BLESS=1 cargo test --all-features --test doc_snippets landing`.

pub mod turn {
    // --8<-- [start:agent]
    use adkit::prelude::*;
    use futures::StreamExt;
    use schemars::JsonSchema;
    use serde::Deserialize;
    use serde_json::json;

    #[derive(Deserialize, JsonSchema)]
    struct WeatherArgs {
        /// City name, for example "Paris".
        city: String,
    }

    fn weather_agent(model: impl Model) -> adkit::Result<LlmAgent> {
        let weather = FunctionTool::new(
            "get_weather",
            "Returns the current weather for a city.",
            |args: WeatherArgs, _ctx: ToolContext| async move {
                Ok(json!({ "city": args.city, "temp_c": 21, "sky": "clear" }))
            },
        )?;
        LlmAgent::builder("weather_assistant")
            .model(model)
            .instruction("Answer questions about the weather with get_weather.")
            .tool(weather)
            .build()
    }
    // --8<-- [end:agent]

    // --8<-- [start:run]
    async fn run_turn(runner: &Runner) -> adkit::Result<()> {
        let message = Content::user("What's the weather in Paris?");
        let mut events = runner.run("user-1", "session-1", message);
        // An event reaches this loop only after the runner has stored it.
        while let Some(event) = events.next().await {
            println!("{}", serde_json::to_string(&event?)?);
        }
        Ok(())
    }
    // --8<-- [end:run]

    fn main_shape() -> adkit::Result<Runner> {
        let agent = weather_agent(Gemini::from_env("gemini-2.5-flash")?)?;
        Runner::builder("weather_app", agent).build()
    }

    // ---- the recording ----

    use adkit::platform::{ManualClock, Platform, SequentialIds, Timestamp};
    use adkit::testing::MockModel;
    use std::path::PathBuf;

    fn scripted() -> MockModel {
        MockModel::new("gemini-2.5-flash")
            .reply_function_call(
                "get_weather",
                json!({ "city": "Paris" }).as_object().unwrap().clone(),
            )
            .reply_text("It's 21 °C and clear in Paris right now.")
    }

    fn recorded_runner() -> Runner {
        let platform = Platform::new(
            ManualClock::new(Timestamp::from_secs_f64(1_798_000_000.0)),
            SequentialIds::new("e"),
        );
        Runner::builder("weather_app", weather_agent(scripted()).unwrap())
            .platform(platform)
            .build()
            .unwrap()
    }

    async fn stored_events(runner: &Runner) -> Vec<serde_json::Value> {
        let session = runner
            .session_service()
            .get_session(GetSessionRequest::new(SessionKey::new(
                "weather_app",
                "user-1",
                "session-1",
            )))
            .await
            .unwrap()
            .expect("the session exists");
        session
            .events
            .iter()
            .map(|e| serde_json::to_value(e).unwrap())
            .collect()
    }

    /// The value with every object's keys in sorted order, so the file does
    /// not depend on whether a feature turns on serde_json's preserve_order.
    fn canonical(v: &serde_json::Value) -> serde_json::Value {
        match v {
            serde_json::Value::Object(map) => {
                let mut keys: Vec<_> = map.keys().collect();
                keys.sort();
                let mut out = serde_json::Map::new();
                for k in keys {
                    out.insert(k.clone(), canonical(&map[k]));
                }
                serde_json::Value::Object(out)
            }
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(canonical).collect())
            }
            other => other.clone(),
        }
    }

    /// What the page's ledger row says about an event.
    fn summary(event: &serde_json::Value) -> String {
        let part = &event["content"]["parts"][0];
        if let Some(text) = part["text"].as_str() {
            text.to_owned()
        } else if let Some(call) = part.get("functionCall") {
            format!("{}({})", call["name"].as_str().unwrap(), call["args"])
        } else {
            part["functionResponse"]["response"].to_string()
        }
    }

    #[tokio::test]
    async fn turn_matches_the_page() {
        let runner = recorded_runner();
        run_turn(&runner).await.unwrap();
        let events = canonical(&serde_json::Value::Array(stored_events(&runner).await));

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let path = root.join("docs/assets/landing/turn.json");
        if std::env::var_os("ADKIT_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, serde_json::to_string_pretty(&events).unwrap() + "\n").unwrap();
        }
        let file = std::fs::read_to_string(&path).expect("docs/assets/landing/turn.json exists");
        let want: serde_json::Value = serde_json::from_str(&file).unwrap();
        assert_eq!(events, want, "the landing page's events changed: re-bless");

        // The ledger rows on the page quote each stored event; keep them in step.
        let page = std::fs::read_to_string(root.join("docs/index.md")).unwrap();
        for event in events.as_array().unwrap() {
            let quoted = summary(event);
            let escaped = quoted.replace('"', "&quot;");
            assert!(
                page.contains(&quoted) || page.contains(&escaped),
                "docs/index.md no longer shows {quoted:?}"
            );
        }
    }

    #[tokio::test]
    async fn dropping_the_stream_keeps_what_was_stored() {
        let runner = recorded_runner();
        let mut events = runner.run(
            "user-1",
            "session-1",
            Content::user("What's the weather in Paris?"),
        );
        let first = events.next().await.unwrap().unwrap();
        assert_eq!(first.function_calls().next().unwrap().name, "get_weather");
        drop(events); // cancels the turn: the tool result and the reply never happen
        let stored = stored_events(&runner).await;
        assert_eq!(
            stored.len(),
            2,
            "the user's message and the function call stay stored"
        );
    }

    #[allow(dead_code)]
    fn uses(_: fn() -> adkit::Result<Runner>) {}
    #[test]
    fn main_shape_compiles() {
        uses(main_shape);
    }
}
