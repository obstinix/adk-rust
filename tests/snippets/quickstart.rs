pub mod first_agent {
    // --8<-- [start:first-agent]
    use adkit::prelude::*;
    use schemars::JsonSchema;
    use serde::Deserialize;
    use serde_json::json;

    #[derive(Deserialize, JsonSchema)]
    struct WeatherArgs {
        /// City name, for example "Paris".
        city: String,
    }

    #[tokio::main]
    async fn main() -> adkit::Result<()> {
        // A tool is a typed async function; its JSON schema comes from the type.
        let weather = FunctionTool::new(
            "get_weather",
            "Returns the current weather for a city.",
            |args: WeatherArgs, _ctx: ToolContext| async move {
                Ok(json!({ "city": args.city, "temp_c": 21, "sky": "clear" }))
            },
        )?;

        let agent = LlmAgent::builder("weather_assistant")
            .description("Answers questions about the weather.")
            .model(Gemini::from_env("gemini-3.8-flash")?)
            .instruction("You answer weather questions. Use get_weather for current conditions.")
            .tool(weather)
            .build()?;

        // The runner stores sessions; this one keeps them in memory.
        let runner = Runner::builder("weather_app", agent).build()?;
        let reply = runner
            .ask("user-1", "session-1", "What's the weather in Paris?")
            .await?;
        println!("{reply}");
        Ok(())
    }
    // --8<-- [end:first-agent]
}

pub mod events {
    use adkit::prelude::*;

    // --8<-- [start:events]
    use futures::StreamExt;

    /// Prints every event of one turn: tool calls, tool results and replies.
    async fn show_turn(runner: &Runner) -> adkit::Result<()> {
        let mut events = runner.run("user-1", "session-1", Content::user("Weather in Paris?"));
        while let Some(event) = events.next().await {
            let event = event?;
            for call in event.function_calls() {
                println!(
                    "{} calls {}({})",
                    event.author,
                    call.name,
                    serde_json::Value::Object(call.args.clone())
                );
            }
            for result in event.function_responses() {
                println!(
                    "{} returned {}",
                    result.name,
                    serde_json::Value::Object(result.response.clone())
                );
            }
            if !event.text().is_empty() {
                println!("{}: {}", event.author, event.text());
            }
        }
        Ok(())
    }
    // --8<-- [end:events]

    #[tokio::test]
    async fn prints_a_turn() {
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call(
                "get_weather",
                serde_json::json!({"city": "Paris"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .reply_text("It is 21 °C and clear in Paris.");
        let tool = FunctionTool::new(
            "get_weather",
            "Weather.",
            |_: serde_json::Value, _ctx: ToolContext| async move {
                Ok(serde_json::json!({"city": "Paris", "temp_c": 21, "sky": "clear"}))
            },
        )
        .unwrap();
        let agent = LlmAgent::builder("weather_assistant")
            .model(model)
            .tool(tool)
            .build()
            .unwrap();
        let runner = Runner::builder("weather_app", agent).build().unwrap();
        show_turn(&runner).await.unwrap();
    }
}
