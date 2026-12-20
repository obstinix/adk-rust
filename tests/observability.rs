//! The invocation done signal and streaming parity.
#![cfg(feature = "testing")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adkit::prelude::*;
use adkit::testing::MockModel;
use adkit::types::JsonObject;
use futures::{StreamExt, stream};
use serde_json::json;

#[tokio::test]
async fn done_fires_when_the_stream_is_dropped() {
    let observed = Arc::new(AtomicBool::new(false));
    let o = observed.clone();
    let background = FunctionTool::new(
        "background",
        "Starts work",
        move |_: JsonObject, ctx: ToolContext| {
            let o = o.clone();
            async move {
                let done = ctx.invocation().done();
                assert!(!ctx.invocation().is_done());
                tokio::spawn(async move {
                    done.await;
                    o.store(true, Ordering::SeqCst);
                });
                std::future::pending::<()>().await;
                Ok(json!({}))
            }
        },
    )
    .unwrap();
    let model = MockModel::new("m").reply_function_call("background", JsonObject::new());
    let agent = LlmAgent::builder("a")
        .model(model)
        .tool(background)
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();

    let mut events = runner.run("u", "s", Content::user("go"));
    events.next().await.unwrap().unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(50), events.next())
            .await
            .is_err()
    );
    assert!(!observed.load(Ordering::SeqCst));
    drop(events);
    for _ in 0..100 {
        if observed.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(
        observed.load(Ordering::SeqCst),
        "background task saw the invocation end"
    );
}

#[tokio::test]
async fn done_fires_when_the_turn_completes() {
    let saved: Arc<Mutex<Option<InvocationContext>>> = Arc::default();
    let s = saved.clone();
    let agent = FnAgent::new("a", move |ctx: InvocationContext| {
        assert!(!ctx.is_done());
        *s.lock().unwrap() = Some(ctx.clone());
        let e = ctx.new_event().with_content(Content::model("ok"));
        Box::pin(stream::once(async move { Ok(e) }))
    })
    .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    let ctx = saved.lock().unwrap().clone().unwrap();
    assert!(ctx.is_done());
    tokio::time::timeout(Duration::from_secs(1), ctx.done())
        .await
        .unwrap();
}

#[tokio::test]
async fn streamed_and_unstreamed_turns_store_the_same_final_content() {
    async fn final_event(model: MockModel, mode: StreamingMode) -> Event {
        let runner = Runner::builder("app", LlmAgent::builder("a").model(model).build().unwrap())
            .build()
            .unwrap();
        let events: Vec<Event> = runner
            .run_with_config(
                "u",
                "s",
                Content::user("x"),
                RunConfig::default().streaming(mode),
            )
            .map(Result::unwrap)
            .collect()
            .await;
        events.into_iter().rfind(|e| !e.partial).unwrap()
    }
    let streamed = final_event(
        MockModel::new("m").reply_streamed_text(["The ", "answer ", "is 42."]),
        StreamingMode::Sse,
    )
    .await;
    let whole = final_event(
        MockModel::new("m").reply_text("The answer is 42."),
        StreamingMode::None,
    )
    .await;
    assert_eq!(streamed.content, whole.content);
    assert_eq!(streamed.finish_reason, whole.finish_reason);
}
