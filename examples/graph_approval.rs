//! An expense-approval graph workflow that runs offline (no model, no API
//! key).
//!
//! ```sh
//! cargo run --example graph_approval
//! ```
//!
//! Small expenses are approved automatically. Large ones pause the workflow
//! and ask a person; their reply, sent as the next message, resumes it.

use adkit::graph::{FnNode, NodeContext, NodeOutput, RequestInput, START, Workflow};
use adkit::prelude::*;
use futures::TryStreamExt;
use serde_json::{Value, json};

/// `$12.50` for the number 12.5.
fn dollars(amount: &Value) -> String {
    format!("${:.2}", amount.as_f64().unwrap_or_default())
}

fn workflow() -> Result<Workflow> {
    // Reads the amount from the message and routes on its size.
    let check = FnNode::new("check", |_ctx, input: Value| async move {
        let amount: f64 = input
            .as_str()
            .and_then(|s| s.trim().trim_start_matches('$').parse().ok())
            .ok_or_else(|| Error::InvalidArgument(format!("not an amount: {input}")))?;
        let size = if amount > 100.0 { "large" } else { "small" };
        Ok(NodeOutput::value(amount).route(size))
    });

    // Pauses for a person. On resume it runs again and sees their answer.
    let review = FnNode::new("review", |ctx: NodeContext, amount: Value| async move {
        let Some(answer) = ctx.resumed_input("manager") else {
            let request = RequestInput::new(format!(
                "Approve an expense of {}? (yes/no)",
                dollars(&amount)
            ))
            .id("manager")
            .payload(json!({ "amount": amount }));
            return Ok(NodeOutput::request_input(request));
        };
        let approved = answer
            .as_str()
            .is_some_and(|a| a.eq_ignore_ascii_case("yes"));
        Ok(NodeOutput::value(amount).route(if approved { "approved" } else { "rejected" }))
    })
    .rerun_on_resume(true);

    let pay = FnNode::new("pay", |_ctx, amount: Value| async move {
        let text = format!("Paid {}.", dollars(&amount));
        Ok(NodeOutput::value(text.clone()).message(Content::model(text)))
    });
    let refuse = FnNode::new("refuse", |_ctx, amount: Value| async move {
        let text = format!("The {} expense was rejected.", dollars(&amount));
        Ok(NodeOutput::value(text.clone()).message(Content::model(text)))
    });

    Workflow::builder("expenses")
        .node(check)
        .node(review)
        .node(pay)
        .node(refuse)
        .edge(START, "check")
        .route("check", "small", "pay")
        .route("check", "large", "review")
        .route("review", "approved", "pay")
        .route("review", "rejected", "refuse")
        .build()
}

/// Sends one message and prints what came back.
async fn send(runner: &Runner, session: &str, text: &str) -> Result<()> {
    println!("> {text}");
    let events: Vec<Event> = runner
        .run("me", session, Content::user(text))
        .try_collect()
        .await?;
    for event in events {
        for call in event.function_calls() {
            let question = call.args["message"].as_str().unwrap_or_default();
            println!("  [{} asks] {question}", event.author);
        }
        let reply = event.text();
        if !reply.is_empty() {
            println!("  {reply}");
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let runner = Runner::builder("expenses_app", workflow()?).build()?;

    send(&runner, "s1", "$42").await?;

    send(&runner, "s2", "$250").await?;
    // The workflow is paused; this reply answers its request.
    send(&runner, "s2", "yes").await?;

    send(&runner, "s3", "$900").await?;
    send(&runner, "s3", "no").await?;
    Ok(())
}
