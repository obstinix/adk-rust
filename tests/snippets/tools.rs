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
