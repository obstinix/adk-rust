//! A two-step pipeline backed by Gemini: a researcher collects facts, a writer
//! summarizes them. The researcher's output reaches the writer through
//! session state (`output_key` + `{facts}` in the instruction).
//!
//! ```sh
//! GEMINI_API_KEY=... cargo run --example sequential
//! ```

use std::sync::Arc;

use adkit::model::Model;
use adkit::prelude::*;
use futures::StreamExt;

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let model: Arc<dyn Model> = Arc::new(Gemini::from_env("gemini-3.8-flash")?);

    let researcher = LlmAgent::builder("researcher")
        .shared_model(model.clone())
        .instruction("List three short, verifiable facts about the user's topic.")
        .output_key("facts")
        .build()?;
    let writer = LlmAgent::builder("writer")
        .shared_model(model)
        .instruction("Write one friendly paragraph using only these facts:\n{facts}")
        .build()?;
    let pipeline = SequentialAgent::builder("pipeline")
        .sub_agent(researcher)
        .sub_agent(writer)
        .build()?;

    let runner = Runner::builder("sequential_example", pipeline).build()?;
    let mut events = runner.run(
        "user-1",
        "session-1",
        Content::user("The Rust programming language"),
    );
    while let Some(event) = events.next().await {
        let event = event?;
        if event.is_final_response() {
            println!("--- {} ---\n{}\n", event.author, event.text());
        }
    }
    Ok(())
}
