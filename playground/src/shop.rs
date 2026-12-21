//! The agent that runs on the home page.

use std::time::Duration;

// --8<-- [start:agent]
use adkit::prelude::*;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, JsonSchema)]
struct Lookup {
    order: String,
}

#[derive(Deserialize, JsonSchema)]
struct Refund {
    order: String,
    cents: u64,
}

pub fn agent(model: impl Model) -> adkit::Result<LlmAgent> {
    let lookup = FunctionTool::new(
        "lookup_order",
        "Looks up an order.",
        |args: Lookup, ctx: ToolContext| async move {
            warehouse(&ctx).await;
            ctx.set_state("order", args.order.clone());
            Ok(json!({ "order": args.order, "status": "shipped", "carrier": "rail" }))
        },
    )?;

    let refund = FunctionTool::new(
        "refund",
        "Refunds an order.",
        |args: Refund, ctx: ToolContext| async move {
            warehouse(&ctx).await;
            ctx.set_state("refunded_cents", args.cents);
            Ok(json!({ "order": args.order, "refunded_cents": args.cents }))
        },
    )?
    .require_confirmation_if(|refund: &Refund| refund.cents > 5_000);

    LlmAgent::builder("shop")
        .model(model)
        .instruction("Help with orders. Use the tools.")
        .tool(lookup)
        .tool(refund)
        .build()
}
// --8<-- [end:agent]

/// Stands in for a slow service.
async fn warehouse(ctx: &ToolContext) {
    ctx.invocation()
        .platform()
        .sleep(Duration::from_millis(1400))
        .await;
}
