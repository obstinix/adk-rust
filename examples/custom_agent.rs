//! A pipeline of custom agents that runs offline (no model, no API key).
//!
//! ```sh
//! cargo run --example custom_agent
//! ```
//!
//! Shows the three ways to write an agent's body: a hand-written [`Agent`]
//! impl, an [`FnAgent`] closure, and state flowing between them through
//! events in a [`SequentialAgent`].

use adkit::prelude::*;
use async_stream::try_stream;
use futures::StreamExt;

/// Counts the words of the user's message and stores the count in state.
struct WordCounter;

impl Agent for WordCounter {
    fn name(&self) -> &str {
        "word_counter"
    }

    fn description(&self) -> &str {
        "Counts the words in the user's message."
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        Box::pin(try_stream! {
            let text = ctx.user_content().map(Content::text).unwrap_or_default();
            let words = text.split_whitespace().count();
            yield ctx
                .new_event()
                .with_content(Content::model(format!("Counted {words} words.")))
                .with_state("word_count", words);
        })
    }
}

#[tokio::main]
async fn main() -> adkit::Result<()> {
    // Reads the count stored by the previous agent.
    let reporter = FnAgent::new("reporter", |ctx: InvocationContext| {
        Box::pin(try_stream! {
            let count = ctx.state("word_count").unwrap_or_default();
            let verdict = if count.as_u64().unwrap_or(0) > 5 { "long" } else { "short" };
            yield ctx.new_event().with_content(Content::model(format!("That message is {verdict}.")));
        })
    })?;

    let pipeline = SequentialAgent::builder("pipeline")
        .sub_agent(WordCounter)
        .sub_agent(reporter)
        .build()?;
    let runner = Runner::builder("custom_agent_example", pipeline).build()?;

    let mut events = runner.run(
        "user-1",
        "session-1",
        Content::user("Rust makes building reliable agents pleasant"),
    );
    while let Some(event) = events.next().await {
        let event = event?;
        println!("[{}] {}", event.author, event.text());
    }
    Ok(())
}
