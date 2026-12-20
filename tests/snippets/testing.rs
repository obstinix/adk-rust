// --8<-- [start:mock-test]
use adkit::prelude::*;
use adkit::testing::MockModel;
use serde_json::json;

#[tokio::test]
async fn answers_with_the_weather_tool() -> adkit::Result<()> {
    // Script the model: first it calls the tool, then it answers.
    let model = MockModel::new("mock")
        .reply_function_call(
            "get_weather",
            json!({ "city": "Paris" }).as_object().unwrap().clone(),
        )
        .reply_text("It is 21 °C in Paris.");
    let weather = FunctionTool::new(
        "get_weather",
        "Weather for a city.",
        |_: serde_json::Value, _ctx: ToolContext| async move { Ok(json!({ "temp_c": 21 })) },
    )?;
    let agent = LlmAgent::builder("assistant")
        .model(model.clone())
        .instruction("Answer weather questions.")
        .tool(weather)
        .build()?;
    let runner = Runner::builder("app", agent).build()?;

    assert_eq!(
        runner.ask("u", "s", "Weather in Paris?").await?,
        "It is 21 °C in Paris."
    );

    // Every request the agent sent is recorded: check what the model saw.
    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].system_instruction.as_ref().unwrap().text(),
        "Answer weather questions."
    );
    let tool_result = requests[1]
        .contents
        .last()
        .unwrap()
        .function_responses()
        .next()
        .unwrap()
        .clone();
    assert_eq!(tool_result.response["temp_c"], 21);
    Ok(())
}
// --8<-- [end:mock-test]
