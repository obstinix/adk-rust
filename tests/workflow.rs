//! SequentialAgent and custom agents, driven by MockModel.
#![cfg(feature = "testing")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use async_stream::try_stream;
use futures::{StreamExt, stream};

async fn session(runner: &Runner) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "s")))
        .await
        .unwrap()
        .unwrap()
}

async fn run_all(runner: &Runner, text: &str) -> Vec<Result<Event>> {
    runner.run("u", "s", Content::user(text)).collect().await
}

fn reply_agent(name: &str, text: &str, ran: Arc<AtomicUsize>) -> FnAgent {
    let text = text.to_owned();
    FnAgent::new(name, move |ctx: InvocationContext| {
        ran.fetch_add(1, Ordering::SeqCst);
        let event = ctx.new_event().with_content(Content::model(text.clone()));
        Box::pin(stream::once(async move { Ok(event) }))
    })
    .unwrap()
}

#[tokio::test]
async fn pipeline_passes_state_and_history() {
    let researcher_model = MockModel::new("m").reply_text("Rust was first released in 2015.");
    let writer_model = MockModel::new("m").reply_text("Summary: Rust is from 2015.");
    let researcher = LlmAgent::builder("researcher")
        .model(researcher_model.clone())
        .instruction("Find facts.")
        .output_key("facts")
        .build()
        .unwrap();
    let writer = LlmAgent::builder("writer")
        .model(writer_model.clone())
        .instruction("Summarize: {facts}")
        .build()
        .unwrap();
    let pipeline = SequentialAgent::builder("pipeline")
        .sub_agent(researcher)
        .sub_agent(writer)
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();

    let reply = runner.ask("u", "s", "Tell me about Rust").await.unwrap();
    assert_eq!(reply, "Summary: Rust is from 2015.");

    let writer_req = &writer_model.requests()[0];
    assert_eq!(
        writer_req.system_instruction.as_ref().unwrap().text(),
        "Summarize: Rust was first released in 2015."
    );
    // The writer sees the user's message and the researcher's reply as quoted context.
    assert_eq!(writer_req.contents.len(), 2);
    assert_eq!(writer_req.contents[0], Content::user("Tell me about Rust"));
    let context = &writer_req.contents[1];
    assert_eq!(context.role, Some(Role::User));
    assert!(
        context.text().contains("[researcher] said:"),
        "{}",
        context.text()
    );
    assert!(context.text().contains("Rust was first released in 2015."));

    let s = session(&runner).await;
    let authors: Vec<_> = s.events.iter().map(|e| e.author.as_str()).collect();
    assert_eq!(authors, ["user", "researcher", "writer"]);
    assert_eq!(s.state["facts"], "Rust was first released in 2015.");
    assert!(
        s.events
            .iter()
            .all(|e| e.invocation_id == s.events[0].invocation_id)
    );
}

#[tokio::test]
async fn nested_sequences_run_in_order() {
    let ran = Arc::new(AtomicUsize::new(0));
    let inner = SequentialAgent::builder("inner")
        .sub_agent(reply_agent("b", "B", ran.clone()))
        .sub_agent(reply_agent("c", "C", ran.clone()))
        .build()
        .unwrap();
    let outer = SequentialAgent::builder("outer")
        .sub_agent(reply_agent("a", "A", ran.clone()))
        .sub_agent(inner)
        .sub_agent(reply_agent("d", "D", ran.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", outer).build().unwrap();
    let texts: Vec<String> = run_all(&runner, "go")
        .await
        .into_iter()
        .map(|e| e.unwrap().text())
        .collect();
    assert_eq!(texts, ["A", "B", "C", "D"]);
    assert_eq!(ran.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn custom_agent_state_is_visible_downstream() {
    let setter = FnAgent::new("setter", |ctx: InvocationContext| {
        let event = ctx
            .new_event()
            .with_state("temp:topic", "databases")
            .with_state("user:seen", true);
        Box::pin(stream::once(async move { Ok(event) }))
    })
    .unwrap();
    let model = MockModel::new("m").reply_text("ok");
    let answerer = LlmAgent::builder("answerer")
        .model(model.clone())
        .instruction("Topic: {temp:topic}. Seen: {user:seen}.")
        .build()
        .unwrap();
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(setter)
        .sub_agent(answerer)
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    assert_eq!(
        model.requests()[0]
            .system_instruction
            .as_ref()
            .unwrap()
            .text(),
        "Topic: databases. Seen: true."
    );
    let s = session(&runner).await;
    assert!(
        !s.state.contains_key("temp:topic"),
        "temp state is not persisted"
    );
    assert_eq!(s.state["user:seen"], true);
}

#[tokio::test]
async fn ending_the_invocation_stops_the_sequence() {
    let ran = Arc::new(AtomicUsize::new(0));
    let gate_model = MockModel::new("m");
    let gate = LlmAgent::builder("gate")
        .model(gate_model.clone())
        .before_agent(|_| async { Ok(Some(Content::model("Closed today."))) })
        .build()
        .unwrap();
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(gate)
        .sub_agent(reply_agent("after", "should not run", ran.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "Closed today.");
    assert_eq!(ran.load(Ordering::SeqCst), 0);
    assert!(gate_model.requests().is_empty());
}

#[tokio::test]
async fn custom_agent_can_end_the_invocation() {
    let ran = Arc::new(AtomicUsize::new(0));
    let stopper = FnAgent::new("stopper", |ctx: InvocationContext| {
        Box::pin(try_stream! {
            yield ctx.new_event().with_content(Content::model("stopping"));
            ctx.end_invocation();
        })
    })
    .unwrap();
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(stopper)
        .sub_agent(reply_agent("never", "x", ran.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "stopping");
    assert_eq!(ran.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn sub_agent_error_stops_the_sequence() {
    let ran = Arc::new(AtomicUsize::new(0));
    let failing = FnAgent::new("failing", |_ctx: InvocationContext| {
        Box::pin(stream::once(async { Err(Error::other("upstream outage")) }))
    })
    .unwrap();
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(reply_agent("first", "1", ran.clone()))
        .sub_agent(failing)
        .sub_agent(reply_agent("third", "3", ran.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    let out = run_all(&runner, "x").await;
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].as_ref().unwrap().text(), "1");
    assert_eq!(out[1].as_ref().unwrap_err().to_string(), "upstream outage");
    assert_eq!(ran.load(Ordering::SeqCst), 1);
    assert_eq!(session(&runner).await.events.len(), 2, "user + first");
}

#[tokio::test]
async fn sequence_callbacks_wrap_all_sub_agents() {
    let ran = Arc::new(AtomicUsize::new(0));
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(reply_agent("a", "A", ran.clone()))
        .before_agent(|ctx: CallbackContext| async move {
            ctx.set_state("pipeline_started", true);
            Ok(None)
        })
        .after_agent(|ctx: CallbackContext| async move {
            let started = ctx.state("pipeline_started").unwrap_or_default();
            Ok(Some(Content::model(format!("done (started={started})"))))
        })
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    let out: Vec<Event> = run_all(&runner, "x")
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].author, "p");
    assert_eq!(out[1].author, "a");
    assert_eq!(out[2].author, "p");
    assert_eq!(out[2].text(), "done (started=true)");
}

#[tokio::test]
async fn dropping_the_stream_stops_remaining_agents() {
    let ran = Arc::new(AtomicUsize::new(0));
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(reply_agent("a", "A", ran.clone()))
        .sub_agent(reply_agent("b", "B", ran.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    let mut events = runner.run("u", "s", Content::user("x"));
    assert_eq!(events.next().await.unwrap().unwrap().text(), "A");
    drop(events);
    assert_eq!(ran.load(Ordering::SeqCst), 1);
}

/// An agent implementing the trait by hand: echoes the user's message.
struct Echo;

impl Agent for Echo {
    fn name(&self) -> &str {
        "echo"
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let text = ctx.user_content().map(Content::text).unwrap_or_default();
        let mut event = ctx
            .new_event()
            .with_content(Content::model(format!("echo: {text}")));
        event.author = String::new(); // filled in by the runner path
        Box::pin(stream::once(async move { Ok(event) }))
    }
}

#[tokio::test]
async fn hand_written_agent() {
    let runner = Runner::builder("app", Echo).build().unwrap();
    assert_eq!(runner.ask("u", "s", "hi").await.unwrap(), "echo: hi");
    assert_eq!(
        session(&runner).await.events[1].author,
        "echo",
        "runner fills in a missing author"
    );
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(Echo)
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    let out: Vec<Event> = run_all(&runner, "hey")
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(out[0].author, "echo", "sequence fills in a missing author");
}

#[test]
fn duplicate_names_are_rejected() {
    let ran = Arc::new(AtomicUsize::new(0));
    let err = SequentialAgent::builder("p")
        .sub_agent(reply_agent("a", "1", ran.clone()))
        .sub_agent(reply_agent("a", "2", ran.clone()))
        .build()
        .unwrap_err();
    assert!(err.to_string().contains("\"a\""), "{err}");
    assert!(
        SequentialAgent::builder("p")
            .sub_agent(reply_agent("p", "1", ran.clone()))
            .build()
            .is_err()
    );
    assert!(SequentialAgent::builder("bad name").build().is_err());
    assert!(FnAgent::new("user", |_| Box::pin(stream::empty())).is_err());
}

#[tokio::test]
async fn empty_sequence_produces_nothing() {
    let runner = Runner::builder("app", SequentialAgent::builder("p").build().unwrap())
        .build()
        .unwrap();
    assert!(run_all(&runner, "x").await.is_empty());
    assert!(matches!(
        runner.ask("u", "s", "x").await,
        Err(Error::InvalidResponse(_))
    ));
}
