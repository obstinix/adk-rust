pub mod function {
    // --8<-- [start:function-tool]
    use adkit::prelude::*;
    use schemars::JsonSchema;
    use serde::Deserialize;
    use serde_json::json;

    /// The arguments the model must provide. Doc comments become the
    /// parameter descriptions in the tool's JSON schema.
    #[derive(Deserialize, JsonSchema)]
    struct OrderLookup {
        /// The order number, for example "A-1042".
        order_id: String,
        /// Include the shipping history.
        #[serde(default)]
        with_history: bool,
    }

    fn order_tool() -> adkit::Result<FunctionTool> {
        FunctionTool::new(
            "lookup_order",
            "Looks up an order's status by its number.",
            |args: OrderLookup, ctx: ToolContext| async move {
                if !args.order_id.starts_with("A-") {
                    // An Err is reported to the model as {"error": "..."}.
                    return Err(adkit::Error::InvalidArgument(format!(
                        "unknown order {}",
                        args.order_id
                    )));
                }
                ctx.set_state("last_order", args.order_id.clone()); // tools can change state
                Ok(
                    json!({ "order_id": args.order_id, "status": "shipped", "history": args.with_history }),
                )
            },
        )
    }
    // --8<-- [end:function-tool]

    #[test]
    fn schema_comes_from_the_type() {
        let decl = order_tool().unwrap().declaration();
        let schema = decl.parameters_json_schema.unwrap();
        assert_eq!(schema["required"], json!(["order_id"]));
        assert_eq!(
            schema["properties"]["order_id"]["description"],
            "The order number, for example \"A-1042\"."
        );
    }

    #[tokio::test]
    async fn errors_reach_the_model() {
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call(
                "lookup_order",
                json!({"order_id": "Z-9"}).as_object().unwrap().clone(),
            )
            .reply_text("I could not find that order.");
        let agent = LlmAgent::builder("support")
            .model(model.clone())
            .tool(order_tool().unwrap())
            .build()
            .unwrap();
        let runner = Runner::builder("app", agent).build().unwrap();
        assert_eq!(
            runner.ask("u", "s", "Where is Z-9?").await.unwrap(),
            "I could not find that order."
        );
        let sent = model.requests()[1]
            .contents
            .last()
            .unwrap()
            .function_responses()
            .next()
            .unwrap()
            .clone();
        assert_eq!(
            sent.response["error"],
            "invalid argument: unknown order Z-9"
        );
    }
}

pub mod confirmation {
    use adkit::testing::MockModel;
    use serde_json::json;

    // --8<-- [start:confirm-tool]
    use adkit::prelude::*;
    use schemars::JsonSchema;
    use serde::Deserialize;

    #[derive(Deserialize, JsonSchema)]
    struct Refund {
        order: String,
        cents: u64,
    }

    fn refund_tool() -> adkit::Result<FunctionTool> {
        let tool = FunctionTool::new(
            "refund",
            "Refunds an order.",
            |refund: Refund, _ctx: ToolContext| async move {
                // Call your payment provider here.
                Ok(format!(
                    "refunded {} cents for {}",
                    refund.cents, refund.order
                ))
            },
        )?;
        Ok(tool.require_confirmation_if(|refund: &Refund| refund.cents > 5_000))
    }
    // --8<-- [end:confirm-tool]

    // --8<-- [start:confirm-run]
    use futures::StreamExt;

    async fn refund_with_approval(runner: &Runner) -> adkit::Result<()> {
        let mut requests = Vec::new();
        let mut turn = runner.run("ada", "s1", Content::user("Refund order A-1042."));
        while let Some(event) = turn.next().await {
            requests.extend(event?.confirmation_requests());
        }

        // Show each request (`call`, `hint`, `payload`) and collect the answers.
        let answers = requests.iter().map(|request| {
            if request.call.args["cents"].as_u64() < Some(20_000) {
                request.approve()
            } else {
                request.reject()
            }
        });

        let mut turn = runner.run("ada", "s1", Content::new(Role::User, answers));
        while let Some(event) = turn.next().await {
            println!("{}", event?.text());
        }
        Ok(())
    }
    // --8<-- [end:confirm-run]

    #[tokio::test]
    async fn the_refund_runs_after_approval() {
        let args = json!({"order": "A-1042", "cents": 12_000});
        let model = MockModel::new("m")
            .reply_function_call("refund", args.as_object().unwrap().clone())
            .reply_text("Refunded.");
        let agent = LlmAgent::builder("support")
            .model(model.clone())
            .tool(refund_tool().unwrap())
            .build()
            .unwrap();
        let runner = Runner::builder("shop", agent).build().unwrap();
        refund_with_approval(&runner).await.unwrap();
        let seen = model.requests()[1].contents[2].clone();
        assert_eq!(
            seen.function_responses().next().unwrap().response["result"],
            "refunded 12000 cents for A-1042"
        );
    }

    #[test]
    fn one_rule_for_an_agent() {
        let build = |model: MockModel| -> adkit::Result<LlmAgent> {
            // --8<-- [start:confirm-agent]
            let agent = LlmAgent::builder("ops")
                .model(model)
                .tool(refund_tool()?)
                .confirm_tools(|call| !call.name.starts_with("get_"))
                .build()?;
            // --8<-- [end:confirm-agent]
            Ok(agent)
        };
        build(MockModel::new("m")).unwrap();
    }

    #[test]
    fn asking_from_inside() {
        #[derive(Deserialize, JsonSchema)]
        struct Trip {
            to: String,
        }
        async fn price_of(_: &str) -> u64 {
            180
        }
        // --8<-- [start:confirm-inside]
        use adkit::tool::ToolConfirmation;

        let book = FunctionTool::new(
            "book_train",
            "Books a train.",
            |trip: Trip, ctx: ToolContext| async move {
                let price = price_of(&trip.to).await;
                let Some(answer) = ctx.tool_confirmation() else {
                    let question = format!("Book {} for {price} euros?", trip.to);
                    ctx.request_confirmation(
                        ToolConfirmation::request(question)
                            .with_payload(json!({ "seats": ["window", "aisle"] })),
                    )?;
                    return Ok(json!({ "status": "waiting for the traveller" }));
                };
                Ok(json!({ "booked": trip.to, "seat": answer.payload }))
            },
        );
        // --8<-- [end:confirm-inside]
        book.unwrap();
    }
}

pub mod long_running {
    use adkit::prelude::*;
    use adkit::testing::MockModel;
    use serde_json::json;

    async fn start_render() -> adkit::Result<()> {
        Ok(())
    }

    #[tokio::test]
    async fn a_render_reports_back() -> adkit::Result<()> {
        // --8<-- [start:long-running]
        let render = FunctionTool::new(
            "render_video",
            "Renders the edited video.",
            |_: serde_json::Value, ctx: ToolContext| async move {
                start_render().await?;
                // The worker needs the id to report back.
                Ok(json!({ "status": "queued", "ticket": ctx.function_call_id() }))
            },
        )?
        .long_running();
        // --8<-- [end:long-running]

        let model = MockModel::new("m")
            .reply_function_call("render_video", Default::default())
            .reply_text("It is rendering.")
            .reply_text("Your video is ready.");
        let agent = LlmAgent::builder("studio")
            .model(model.clone())
            .tool(render)
            .build()?;
        let runner = Runner::builder("studio", agent).build()?;
        runner.ask("ada", "s1", "Render it.").await?;
        let call_id = model.requests()[1].contents[1]
            .function_calls()
            .next()
            .and_then(|c| c.id.clone())
            .unwrap();

        // --8<-- [start:long-running-done]
        let result = json!({ "url": "https://example.com/film.mp4" });
        let done = FunctionResponse::new("render_video", result.as_object().unwrap().clone())
            .with_id(call_id);
        let message = Content::new(Role::User, [Part::function_response(done)]);
        let turn = runner.run("ada", "s1", message);
        // --8<-- [end:long-running-done]
        use futures::StreamExt;
        let events: Vec<_> = turn.collect().await;
        assert_eq!(events[0].as_ref().unwrap().text(), "Your video is ready.");
        Ok(())
    }
}
