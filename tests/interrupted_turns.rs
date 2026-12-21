//! What a session looks like to the model after a turn was cut short.

#![cfg(feature = "testing")]

use adkit::agent::LlmAgent;
use adkit::runner::Runner;
use adkit::testing::MockModel;
use adkit::tool::{FunctionTool, ToolContext};
use adkit::types::{Content, JsonObject};
use futures::StreamExt;

fn hanging_tool(name: &str) -> FunctionTool {
    FunctionTool::new(name, "Never returns.", |_: JsonObject, _: ToolContext| {
        futures::future::pending::<adkit::Result<bool>>()
    })
    .unwrap()
}

/// Providers reject a history holding a function call without a response, so
/// a cancelled call must not reach the model again.
#[tokio::test]
async fn a_turn_dropped_during_a_tool_leaves_the_session_usable() {
    let model = MockModel::new("mock")
        .reply_function_call("slow", JsonObject::new())
        .reply_text("Still here.");
    let agent = LlmAgent::builder("assistant")
        .model(model.clone())
        .tool(hanging_tool("slow"))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();

    let mut turn = runner.run("u", "s", Content::user("start"));
    let call = turn.next().await.unwrap().unwrap();
    assert_eq!(call.function_calls().count(), 1);
    assert!(futures::poll!(turn.next()).is_pending());
    drop(turn);

    assert_eq!(runner.ask("u", "s", "hello?").await.unwrap(), "Still here.");
    let contents = &model.requests()[1].contents;
    assert!(
        contents.iter().all(|c| c.function_calls().next().is_none()),
        "{contents:?}"
    );
    assert_eq!(contents.len(), 2, "both user messages are kept");
}

/// Two turns at once would lose each other's events.
#[tokio::test]
async fn a_second_turn_is_refused_or_waits() {
    use adkit::Error;
    use adkit::runner::BusySession;

    let build = |policy| {
        let model = MockModel::new("m").reply_text("one").reply_text("two");
        let agent = LlmAgent::builder("a").model(model.clone()).build().unwrap();
        let runner = Runner::builder("app", agent)
            .busy_session(policy)
            .build()
            .unwrap();
        (runner, model)
    };

    let (runner, _) = build(BusySession::Reject);
    let mut first = runner.run("u", "s", Content::user("1"));
    first.next().await.unwrap().unwrap();
    let refused = runner.clone().ask("u", "s", "2").await;
    assert!(
        matches!(&refused, Err(Error::SessionBusy { session_id }) if session_id == "s"),
        "{refused:?}"
    );
    assert_eq!(runner.ask("u", "other", "2").await.unwrap(), "two");
    drop(first);

    let (runner, model) = build(BusySession::Wait);
    let (one, two) = futures::join!(runner.ask("u", "s", "1"), runner.ask("u", "s", "2"));
    assert_eq!((one.unwrap(), two.unwrap()), ("one".into(), "two".into()));
    assert_eq!(model.requests()[1].contents.len(), 3, "sees the first turn");
}
