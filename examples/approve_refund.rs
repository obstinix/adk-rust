//! A support agent that asks before it refunds more than 50 euros.
//!
//! ```sh
//! GEMINI_API_KEY=... cargo run --example approve_refund
//! ```

use std::io::{BufRead, Write};

use adkit::prelude::*;
use futures::StreamExt;
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
struct Refund {
    /// The order number.
    order: String,
    /// The amount in cents.
    cents: u64,
}

fn read_line(prompt: &str) -> adkit::Result<String> {
    print!("{prompt}");
    std::io::stdout().flush().map_err(adkit::Error::other)?;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(adkit::Error::other)?;
    Ok(line.trim().to_owned())
}

#[tokio::main]
async fn main() -> adkit::Result<()> {
    let refund = FunctionTool::new(
        "refund",
        "Refunds an order.",
        |refund: Refund, _ctx: ToolContext| async move {
            println!("  (refunding {} cents for {})", refund.cents, refund.order);
            Ok("done")
        },
    )?
    .require_confirmation_if(|refund: &Refund| refund.cents > 5_000);

    let agent = LlmAgent::builder("support")
        .model(Gemini::from_env("gemini-2.5-flash")?)
        .instruction("You handle refunds for a shop. Ask for the order and the amount.")
        .tool(refund)
        .build()?;
    let runner = Runner::builder("shop", agent).build()?;

    let mut message = Content::user(read_line("you: ")?);
    while !message.parts.is_empty() {
        let mut requests = Vec::new();
        let mut turn = runner.run("ada", "session-1", message);
        while let Some(event) = turn.next().await {
            let event = event?;
            if !event.text().is_empty() {
                println!("support: {}", event.text());
            }
            requests.extend(event.confirmation_requests());
        }

        let mut answers = Vec::new();
        for request in &requests {
            let args = serde_json::to_string(&request.call.args)?;
            let answer = read_line(&format!("run {}({args})? [y/N] ", request.call.name))?;
            answers.push(if answer == "y" {
                request.approve()
            } else {
                request.reject()
            });
        }
        message = if answers.is_empty() {
            let text = read_line("you: ")?;
            Content::new(Role::User, (!text.is_empty()).then(|| Part::text(text)))
        } else {
            Content::new(Role::User, answers)
        };
    }
    Ok(())
}
