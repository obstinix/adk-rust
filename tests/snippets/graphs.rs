pub mod triage {
    // --8<-- [start:triage]
    use adkit::graph::{FnNode, NodeOutput, START, Workflow};
    use serde_json::{Value, json};

    fn triage() -> adkit::Result<Workflow> {
        // A node is an async function: input in, output (and routes) out.
        let classify = FnNode::new("classify", |_ctx, input: Value| async move {
            let text = input.as_str().unwrap_or_default().to_lowercase();
            let route = if text.contains("outage") {
                "urgent"
            } else {
                "normal"
            };
            Ok(NodeOutput::value(input).route(route))
        });
        let page = FnNode::new("page_oncall", |_ctx, _input: Value| async move {
            Ok(NodeOutput::value(json!("paged"))
                .message(adkit::Content::model("Paging the on-call engineer.")))
        });
        let ticket = FnNode::new("file_ticket", |_ctx, _input: Value| async move {
            Ok(NodeOutput::value(json!("filed")).message(adkit::Content::model("Ticket filed.")))
        });

        Workflow::builder("triage")
            .node(classify)
            .node(page)
            .node(ticket)
            .edge(START, "classify")
            .route("classify", "urgent", "page_oncall")
            .default_route("classify", "file_ticket")
            .build()
    }
    // --8<-- [end:triage]

    #[tokio::test]
    async fn routes_by_content() {
        let runner = adkit::runner::Runner::builder("app", triage().unwrap())
            .build()
            .unwrap();
        assert_eq!(
            runner
                .ask("u", "s", "Total outage in eu-west")
                .await
                .unwrap(),
            "Paging the on-call engineer."
        );
        assert_eq!(
            runner
                .ask("u", "s2", "Typo on the pricing page")
                .await
                .unwrap(),
            "Ticket filed."
        );
    }
}

pub mod join {
    // --8<-- [start:join]
    use adkit::graph::{FnNode, NodeOutput, START, Workflow};
    use serde_json::{Value, json};

    fn quote() -> adkit::Result<Workflow> {
        let flights = FnNode::new("flights", |_ctx, _input: Value| async move {
            Ok(NodeOutput::value(json!({ "price": 420 })))
        });
        let hotel = FnNode::new("hotel", |_ctx, _input: Value| async move {
            Ok(NodeOutput::value(json!({ "price": 310 })))
        });
        // A join receives {"flights": ..., "hotel": ...} once both are done.
        let total = FnNode::new("total", |_ctx, parts: Value| async move {
            let sum = parts["flights"]["price"].as_i64().unwrap_or(0)
                + parts["hotel"]["price"].as_i64().unwrap_or(0);
            Ok(NodeOutput::value(sum).message(adkit::Content::model(format!("Total: {sum} EUR"))))
        });

        Workflow::builder("quote")
            .node(flights)
            .node(hotel)
            .join("both")
            .node(total)
            .edge(START, "flights") // two edges from START: both run concurrently
            .edge(START, "hotel")
            .edge("flights", "both")
            .edge("hotel", "both")
            .edge("both", "total")
            .build()
    }
    // --8<-- [end:join]

    #[tokio::test]
    async fn join_waits_for_both() {
        let runner = adkit::runner::Runner::builder("app", quote().unwrap())
            .build()
            .unwrap();
        assert_eq!(
            runner.ask("u", "s", "Paris trip").await.unwrap(),
            "Total: 730 EUR"
        );
    }
}

pub mod retries {
    use adkit::graph::{FnNode, NodeOutput, RetryPolicy, START, Workflow};
    use serde_json::Value;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn flaky_fetch(calls: Arc<AtomicUsize>) -> FnNode {
        FnNode::new("fetch", move |ctx, _input: Value| {
            let calls = calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                if ctx.attempt() < 3 {
                    return Err(adkit::Error::InvalidResponse("upstream busy".into()));
                }
                Ok(NodeOutput::value("data"))
            }
        })
    }

    // --8<-- [start:retry]
    fn resilient(fetch: FnNode) -> adkit::Result<Workflow> {
        Workflow::builder("resilient")
            .node(fetch)
            .edge(START, "fetch")
            // Up to 4 attempts, 200 ms, 400 ms, 800 ms apart (plus jitter).
            .retry(
                "fetch",
                RetryPolicy::new()
                    .max_attempts(4)
                    .initial_delay(Duration::from_millis(200))
                    .backoff_factor(2.0),
            )
            // Each attempt fails with Error::Timeout after 10 seconds.
            .timeout("fetch", Duration::from_secs(10))
            .build()
    }
    // --8<-- [end:retry]

    #[tokio::test]
    async fn third_attempt_succeeds() {
        let calls = Arc::new(AtomicUsize::new(0));
        let wf = resilient(flaky_fetch(calls.clone())).unwrap();
        let runner = adkit::runner::Runner::builder("app", wf).build().unwrap();
        runner
            .run("u", "s", adkit::Content::user("go"))
            .for_each(|_| async {})
            .await;
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }
    use futures::StreamExt;
}

pub mod human {
    // --8<-- [start:human]
    use adkit::graph::{FnNode, NodeContext, NodeOutput, RequestInput, START, Workflow};
    use serde_json::{Value, json};

    fn approvals() -> adkit::Result<Workflow> {
        let review = FnNode::new("review", |ctx: NodeContext, input: Value| async move {
            let amount: u64 = input
                .as_str()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            // First run: ask. After the user answers: run again with the answer.
            let Some(answer) = ctx.resumed_input("manager") else {
                let ask = RequestInput::new(format!("Approve an expense of {amount}?"))
                    .id("manager")
                    .payload(json!({ "amount": amount }));
                return Ok(NodeOutput::request_input(ask));
            };
            let approved = answer
                .as_str()
                .is_some_and(|a| a.eq_ignore_ascii_case("yes"));
            Ok(NodeOutput::value(amount).route(if approved { "approved" } else { "rejected" }))
        })
        .rerun_on_resume(true);
        let pay = FnNode::new("pay", |_ctx, amount: Value| async move {
            Ok(NodeOutput::new().message(adkit::Content::model(format!("Paid {amount}."))))
        });
        let refuse = FnNode::new("refuse", |_ctx, _amount: Value| async move {
            Ok(NodeOutput::new().message(adkit::Content::model("Rejected.")))
        });

        Workflow::builder("approvals")
            .node(review)
            .node(pay)
            .node(refuse)
            .edge(START, "review")
            .route("review", "approved", "pay")
            .route("review", "rejected", "refuse")
            .build()
    }
    // --8<-- [end:human]

    use adkit::prelude::*;

    #[tokio::test]
    async fn pauses_then_resumes() -> adkit::Result<()> {
        let runner = Runner::builder("app", approvals()?).build()?;
        // --8<-- [start:human-run]
        use futures::TryStreamExt;

        // Turn 1: the workflow asks and the turn ends.
        let events: Vec<Event> = runner
            .run("u", "s", Content::user("250"))
            .try_collect()
            .await?;
        let ask = events
            .iter()
            .find(|e| !e.long_running_tool_ids.is_empty())
            .unwrap();
        let call = ask.function_calls().next().unwrap();
        assert_eq!(call.name, "adk_request_input");
        assert_eq!(call.args["message"], "Approve an expense of 250?");

        // Turn 2: the answer resumes the workflow where it stopped.
        let reply = runner.ask("u", "s", "yes").await?;
        assert_eq!(reply, "Paid 250.");
        // --8<-- [end:human-run]
        Ok(())
    }
}

pub mod agent_node {
    // --8<-- [start:agent-node]
    use adkit::graph::{START, Workflow};
    use adkit::prelude::*;

    fn draft_and_edit(model: impl Model + Clone) -> adkit::Result<Workflow> {
        let drafter = LlmAgent::builder("drafter")
            .model(model.clone())
            .instruction("Draft a short answer.")
            .build()?;
        let editor = LlmAgent::builder("editor")
            .model(model)
            .instruction("Tighten the draft you are given.")
            .build()?;
        Workflow::builder("writing")
            .agent(drafter) // runs as an AgentNode named "drafter"
            .agent(editor)
            .edge(START, "drafter")
            .edge("drafter", "editor") // the editor receives the drafter's reply
            .build()
    }
    // --8<-- [end:agent-node]

    #[tokio::test]
    async fn editor_sees_only_the_draft() {
        let model = adkit::testing::MockModel::new("m")
            .reply_text("A long draft.")
            .reply_text("Short.");
        let runner = Runner::builder("app", draft_and_edit(model.clone()).unwrap())
            .build()
            .unwrap();
        assert_eq!(
            runner.ask("u", "s", "Explain Rust").await.unwrap(),
            "Short."
        );
        assert_eq!(
            model.requests()[1].contents,
            [Content::user("A long draft.")]
        );
    }
}
