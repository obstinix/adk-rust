pub mod run {
    // --8<-- [start:evaluate]
    use adkit::evaluation::{AgentEvaluator, EvalConfig, EvalSet};
    use adkit::prelude::*;

    async fn evaluate(agent: LlmAgent) -> adkit::Result<bool> {
        let set = EvalSet::load("tests/fixtures/eval/home.evalset.json")?;
        let config = EvalConfig::load("tests/fixtures/eval/eval_config.json")?;
        let result = AgentEvaluator::new(agent)
            .config(config)
            .evaluate(&set)
            .await?;
        print!("{}", result.summary());
        Ok(result.passed())
    }
    // --8<-- [end:evaluate]

    #[tokio::test]
    async fn summary_lists_each_case() {
        use serde_json::json;
        let model = adkit::testing::MockModel::new("m")
            .reply_function_call(
                "set_device",
                json!({"device_id": "device_2", "status": "OFF"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .reply_text("device_2 is now turned off.")
            .reply_function_call(
                "get_temperature",
                json!({"room": "living room"}).as_object().unwrap().clone(),
            )
            .reply_text("The living room is 22 degrees Celsius.")
            .reply_text("You're welcome, Ada.");
        let tool = |name: &'static str| {
            FunctionTool::new(
                name,
                "A tool.",
                |_: serde_json::Value, _ctx: ToolContext| async move { Ok(json!({"ok": true})) },
            )
            .unwrap()
        };
        let agent = LlmAgent::builder("home_agent")
            .model(model)
            .tool(tool("set_device"))
            .tool(tool("get_temperature"))
            .build()
            .unwrap();
        assert!(evaluate(agent).await.unwrap());
    }
}
