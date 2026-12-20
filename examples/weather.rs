//! An agent with one tool, backed by Gemini.
//!
//! ```sh
//! GEMINI_API_KEY=... cargo run --example weather
//! ```

use adkit::prelude::*;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, JsonSchema)]
struct WeatherArgs {
    /// City name.
    city: String,
}

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let weather = FunctionTool::new(
        "get_weather",
        "Returns the current weather for a city.",
        |args: WeatherArgs, _ctx: ToolContext| async move {
            Ok(json!({ "city": args.city, "temp_c": 21 }))
        },
    )?;

    let agent = LlmAgent::builder("assistant")
        .model(Gemini::from_env("gemini-2.5-flash")?)
        .instruction("You are a helpful assistant. Use tools when useful.")
        .tool(weather)
        .build()?;

    let runner = Runner::builder("my_app", agent).build()?;
    let reply = runner
        .ask("user-1", "session-1", "What's the weather in Paris?")
        .await?;
    println!("{reply}");
    Ok(())
}
