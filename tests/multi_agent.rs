//! ParallelAgent, LoopAgent, transfer between agents and AgentTool.
#![cfg(feature = "testing")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use adkit::model::LlmResponse;
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use adkit::types::{FunctionCall, JsonObject};
use async_stream::try_stream;
use futures::{StreamExt, stream};
use serde_json::{Value, json};

fn obj(v: Value) -> JsonObject {
    v.as_object().cloned().unwrap()
}

async fn session(runner: &Runner) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "s")))
        .await
        .unwrap()
        .unwrap()
}

async fn events(runner: &Runner, text: &str) -> Vec<Event> {
    runner
        .run("u", "s", Content::user(text))
        .map(Result::unwrap)
        .collect()
        .await
}

fn llm(name: &str, model: &MockModel) -> LlmAgent {
    LlmAgent::builder(name)
        .model(model.clone())
        .build()
        .unwrap()
}

fn counter_agent(name: &str, runs: Arc<AtomicUsize>) -> FnAgent {
    FnAgent::new(name, move |ctx: InvocationContext| {
        let n = runs.fetch_add(1, Ordering::SeqCst) + 1;
        let event = ctx
            .new_event()
            .with_content(Content::model(format!("run {n}")));
        Box::pin(stream::once(async move { Ok(event) }))
    })
    .unwrap()
}

fn escalating_agent(name: &str) -> FnAgent {
    FnAgent::new(name, |ctx: InvocationContext| {
        let mut event = ctx.new_event().with_content(Content::model("stop"));
        event.actions.escalate = true;
        Box::pin(stream::once(async move { Ok(event) }))
    })
    .unwrap()
}

// ---- ParallelAgent ----------------------------------------------------------

#[tokio::test]
async fn parallel_branches_are_isolated_and_merged_afterwards() {
    let (ma, mb, mm) = (
        MockModel::new("a").reply_text("view A"),
        MockModel::new("b").reply_text("view B"),
        MockModel::new("m").reply_text("merged"),
    );
    let fanout = ParallelAgent::builder("fanout")
        .sub_agent(llm("a", &ma))
        .sub_agent(llm("b", &mb))
        .build()
        .unwrap();
    let pipeline = SequentialAgent::builder("pipeline")
        .sub_agent(fanout)
        .sub_agent(llm("merger", &mm))
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline).build().unwrap();
    assert_eq!(runner.ask("u", "s", "question").await.unwrap(), "merged");

    // Each branch saw only the user's message, never its sibling's answer.
    assert_eq!(ma.requests()[0].contents, vec![Content::user("question")]);
    assert_eq!(mb.requests()[0].contents, vec![Content::user("question")]);
    // The agent after the fan-out sees both answers.
    let merger_text: String = mm.requests()[0]
        .contents
        .iter()
        .map(Content::text)
        .collect();
    assert!(
        merger_text.contains("view A") && merger_text.contains("view B"),
        "{merger_text}"
    );

    let s = session(&runner).await;
    let branches: Vec<_> = s
        .events
        .iter()
        .map(|e| (e.author.as_str(), e.branch.as_deref()))
        .collect();
    assert!(branches.contains(&("a", Some("fanout.a"))));
    assert!(branches.contains(&("b", Some("fanout.b"))));
    assert!(branches.contains(&("merger", None)));
}

#[tokio::test]
async fn nested_parallel_branches_extend_the_current_branch() {
    let inner = ParallelAgent::builder("inner")
        .sub_agent(counter_agent("x", Arc::default()))
        .build()
        .unwrap();
    let outer = ParallelAgent::builder("outer")
        .sub_agent(inner)
        .build()
        .unwrap();
    let runner = Runner::builder("app", outer).build().unwrap();
    let out = events(&runner, "go").await;
    assert_eq!(out[0].branch.as_deref(), Some("outer.inner.inner.x"));
}

#[tokio::test]
async fn parallel_failure_cancels_other_branches() {
    struct Flag(Arc<AtomicBool>);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let dropped = Arc::new(AtomicBool::new(false));
    let d = dropped.clone();
    let slow = FnAgent::new("slow", move |_ctx: InvocationContext| {
        let flag = Flag(d.clone());
        Box::pin(try_stream! {
            let _flag = flag;
            std::future::pending::<()>().await;
            yield Event::new(&Platform::system(), "never", "slow");
        })
    })
    .unwrap();
    let failing = FnAgent::new("failing", |_ctx: InvocationContext| {
        Box::pin(stream::once(async { Err(Error::other("branch failed")) }))
    })
    .unwrap();
    let fanout = ParallelAgent::builder("p")
        .sub_agent(slow)
        .sub_agent(failing)
        .build()
        .unwrap();
    let runner = Runner::builder("app", fanout).build().unwrap();
    let out: Vec<_> = tokio::time::timeout(
        Duration::from_secs(5),
        runner.run("u", "s", Content::user("x")).collect::<Vec<_>>(),
    )
    .await
    .expect("parallel agent must not hang");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].as_ref().unwrap_err().to_string(), "branch failed");
    assert!(
        dropped.load(Ordering::SeqCst),
        "the slow branch was cancelled"
    );
}

#[tokio::test]
async fn parallel_escalation_stops_remaining_branches() {
    let never = FnAgent::new("never", |_ctx: InvocationContext| {
        Box::pin(try_stream! {
            std::future::pending::<()>().await;
            yield Event::new(&Platform::system(), "x", "never");
        })
    })
    .unwrap();
    let fanout = ParallelAgent::builder("p")
        .sub_agent(never)
        .sub_agent(escalating_agent("stopper"))
        .build()
        .unwrap();
    let runner = Runner::builder("app", fanout).build().unwrap();
    let out = tokio::time::timeout(Duration::from_secs(5), events(&runner, "x"))
        .await
        .expect("escalation must end the parallel agent");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].author, "stopper");
}

// ---- LoopAgent --------------------------------------------------------------

#[tokio::test]
async fn loop_runs_max_iterations() {
    let runs = Arc::new(AtomicUsize::new(0));
    let looped = LoopAgent::builder("l")
        .sub_agent(counter_agent("step", runs.clone()))
        .max_iterations(3)
        .build()
        .unwrap();
    let runner = Runner::builder("app", looped).build().unwrap();
    let texts: Vec<_> = events(&runner, "x").await.iter().map(Event::text).collect();
    assert_eq!(texts, ["run 1", "run 2", "run 3"]);
}

#[tokio::test]
async fn escalation_ends_the_loop_and_skips_the_rest_of_the_pass() {
    let after = Arc::new(AtomicUsize::new(0));
    let looped = LoopAgent::builder("l")
        .sub_agent(escalating_agent("checker"))
        .sub_agent(counter_agent("after", after.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", looped).build().unwrap();
    let out = events(&runner, "x").await;
    assert_eq!(out.len(), 1);
    assert_eq!(after.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn exit_loop_tool_ends_a_refinement_loop() {
    let writer_model = MockModel::new("w")
        .reply_text("draft 1")
        .reply_text("draft 2");
    let critic_model = MockModel::new("c")
        .reply_text("needs more detail")
        .reply_function_call("exit_loop", JsonObject::new());
    let writer = LlmAgent::builder("writer")
        .model(writer_model.clone())
        .build()
        .unwrap();
    let critic = LlmAgent::builder("critic")
        .model(critic_model.clone())
        .instruction("Call exit_loop when the draft is good.")
        .tool(ExitLoopTool::new())
        .build()
        .unwrap();
    let looped = LoopAgent::builder("refine")
        .sub_agent(writer)
        .sub_agent(critic)
        .max_iterations(5)
        .build()
        .unwrap();
    let runner = Runner::builder("app", looped).build().unwrap();
    let out = events(&runner, "write a poem").await;

    assert_eq!(writer_model.requests().len(), 2);
    assert_eq!(
        critic_model.requests().len(),
        2,
        "no summarization call after exit_loop"
    );
    assert_eq!(critic_model.requests()[0].tools[0].name, "exit_loop");
    let last = out.last().unwrap();
    assert!(last.actions.escalate && last.actions.skip_summarization);
    assert!(last.is_final_response());
    assert_eq!(last.function_responses().next().unwrap().name, "exit_loop");
}

#[tokio::test]
async fn model_call_limit_counts_across_loop_iterations() {
    let mut model = MockModel::new("m");
    for i in 0..10 {
        model = model.reply_text(format!("answer {i}"));
    }
    let looped = LoopAgent::builder("forever")
        .sub_agent(llm("talker", &model))
        .build()
        .unwrap();
    let runner = Runner::builder("app", looped).build().unwrap();
    let out: Vec<_> = runner
        .run_with_config(
            "u",
            "s",
            Content::user("x"),
            RunConfig::default().max_llm_calls(4),
        )
        .collect()
        .await;
    assert!(matches!(out.last().unwrap(), Err(Error::LimitExceeded(_))));
    assert_eq!(model.requests().len(), 4);
}

// ---- transfer_to_agent ------------------------------------------------------

fn transfer_call(target: &str) -> LlmResponse {
    LlmResponse::from_content(Content::new(
        Role::Model,
        [Part::function_call(FunctionCall::new(
            "transfer_to_agent",
            obj(json!({ "agent_name": target })),
        ))],
    ))
}

struct Desk {
    runner: Runner,
    coordinator: MockModel,
    billing: MockModel,
}

fn help_desk(coordinator: MockModel, billing: MockModel, billing_can_return: bool) -> Desk {
    let billing_agent = LlmAgent::builder("billing")
        .description("Answers questions about bills and payments.")
        .model(billing.clone())
        .disallow_transfer_to_parent(!billing_can_return)
        .build()
        .unwrap();
    let support_agent = LlmAgent::builder("support")
        .description("Fixes technical problems.")
        .model(MockModel::new("support"))
        .build()
        .unwrap();
    let root = LlmAgent::builder("coordinator")
        .model(coordinator.clone())
        .instruction("Route the user to the right desk.")
        .sub_agent(billing_agent)
        .sub_agent(support_agent)
        .build()
        .unwrap();
    Desk {
        runner: Runner::builder("app", root).build().unwrap(),
        coordinator,
        billing,
    }
}

#[tokio::test]
async fn transfer_hands_the_turn_to_the_target() {
    let desk = help_desk(
        MockModel::new("c").reply(transfer_call("billing")),
        MockModel::new("b")
            .reply_text("Your bill is $5.")
            .reply_text("Anything else?"),
        true,
    );
    assert_eq!(
        desk.runner
            .ask("u", "s", "How much do I owe?")
            .await
            .unwrap(),
        "Your bill is $5."
    );

    let req = &desk.coordinator.requests()[0];
    let transfer = req
        .tools
        .iter()
        .find(|t| t.name == "transfer_to_agent")
        .expect("transfer tool");
    assert_eq!(
        transfer.parameters_json_schema.as_ref().unwrap()["properties"]["agent_name"]["enum"],
        json!(["billing", "support"])
    );
    let si = req.system_instruction.as_ref().unwrap().text();
    assert!(
        si.starts_with("Route the user to the right desk.\n\n"),
        "{si}"
    );
    assert!(si.contains(
        "Agent name: billing\nAgent description: Answers questions about bills and payments."
    ));
    assert!(si.contains("`billing`, `support`"));
    assert!(
        !si.contains("transfer to your parent agent"),
        "the root has no parent"
    );

    // The target can go back to its parent or to its peer.
    let billing_req = &desk.billing.requests()[0];
    let si = billing_req.system_instruction.as_ref().unwrap().text();
    assert!(
        si.contains("transfer to your parent agent coordinator"),
        "{si}"
    );
    let enum_ = &billing_req.tools[0]
        .parameters_json_schema
        .as_ref()
        .unwrap()["properties"]["agent_name"]["enum"];
    assert_eq!(enum_, &json!(["coordinator", "support"]));

    let s = session(&desk.runner).await;
    let authors: Vec<_> = s.events.iter().map(|e| e.author.as_str()).collect();
    assert_eq!(authors, ["user", "coordinator", "coordinator", "billing"]);
    assert_eq!(
        s.events[2].actions.transfer_to_agent.as_deref(),
        Some("billing")
    );

    // The next turn goes straight to billing.
    assert_eq!(
        desk.runner.ask("u", "s", "Thanks").await.unwrap(),
        "Anything else?"
    );
    assert_eq!(
        desk.coordinator.requests().len(),
        1,
        "coordinator not consulted again"
    );
}

#[tokio::test]
async fn agent_that_cannot_return_does_not_keep_the_conversation() {
    let desk = help_desk(
        MockModel::new("c")
            .reply(transfer_call("billing"))
            .reply_text("Back at the front desk."),
        MockModel::new("b").reply_text("Your bill is $5."),
        false,
    );
    desk.runner.ask("u", "s", "bill?").await.unwrap();
    let billing_req = &desk.billing.requests()[0];
    let enum_ = &billing_req.tools[0]
        .parameters_json_schema
        .as_ref()
        .unwrap()["properties"]["agent_name"]["enum"];
    assert_eq!(enum_, &json!(["support"]), "parent excluded");
    assert_eq!(
        desk.runner.ask("u", "s", "next").await.unwrap(),
        "Back at the front desk."
    );
}

#[tokio::test]
async fn transfer_to_unknown_agent_is_reported_to_the_model() {
    let desk = help_desk(
        MockModel::new("c")
            .reply(transfer_call("sales"))
            .reply_text("Let me help you myself."),
        MockModel::new("b"),
        true,
    );
    assert_eq!(
        desk.runner.ask("u", "s", "x").await.unwrap(),
        "Let me help you myself."
    );
    let s = session(&desk.runner).await;
    let response = s.events[2].function_responses().next().unwrap();
    assert!(
        response.response["error"]
            .as_str()
            .unwrap()
            .contains("cannot transfer to \"sales\"")
    );
    assert!(s.events[2].actions.transfer_to_agent.is_none());
    assert!(desk.billing.requests().is_empty());
}

#[tokio::test]
async fn transfer_to_a_workflow_agent_returns_to_the_root_next_turn() {
    let runs = Arc::new(AtomicUsize::new(0));
    let report = SequentialAgent::builder("report")
        .description("Produces the monthly report.")
        .sub_agent(counter_agent("step_one", runs.clone()))
        .build()
        .unwrap();
    let coordinator = MockModel::new("c")
        .reply(transfer_call("report"))
        .reply_text("Hello again.");
    let root = LlmAgent::builder("coordinator")
        .model(coordinator.clone())
        .sub_agent(report)
        .build()
        .unwrap();
    let runner = Runner::builder("app", root).build().unwrap();
    assert_eq!(
        runner.ask("u", "s", "report please").await.unwrap(),
        "run 1"
    );
    assert_eq!(runner.ask("u", "s", "hi").await.unwrap(), "Hello again.");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn agents_without_targets_get_no_transfer_tool() {
    let model = MockModel::new("m").reply_text("x");
    let runner = Runner::builder("app", llm("solo", &model)).build().unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    assert!(model.requests()[0].tools.is_empty());
    assert!(model.requests()[0].system_instruction.is_none());
}

// ---- AgentTool --------------------------------------------------------------

#[tokio::test]
async fn agent_tool_runs_in_an_isolated_session() {
    let translator_model = MockModel::new("t").reply_text("bonjour");
    let translator = LlmAgent::builder("translator")
        .description("Translates text.")
        .model(translator_model.clone())
        .instruction("Translate to {user:lang}. Tone: {temp:tone?}.")
        .output_key("last_translation")
        .build()
        .unwrap();
    let assistant_model = MockModel::new("a")
        .reply_function_call("translator", obj(json!({"request": "hello"})))
        .reply_text("It's \"bonjour\".");
    let assistant = LlmAgent::builder("assistant")
        .model(assistant_model.clone())
        .tool(AgentTool::new(translator).unwrap())
        .before_agent(|ctx: CallbackContext| async move {
            ctx.set_state("temp:tone", "formal");
            Ok(None)
        })
        .build()
        .unwrap();
    let service = Arc::new(InMemorySessionService::new());
    service
        .create_session(
            CreateSessionRequest::new("app", "u")
                .with_session_id("s")
                .with_state("user:lang", "French"),
        )
        .await
        .unwrap();
    let runner = Runner::builder("app", assistant)
        .shared_session_service(service)
        .build()
        .unwrap();
    runner.ask("u", "s", "Translate hello").await.unwrap();

    let declaration = &assistant_model.requests()[0].tools[0];
    assert_eq!(declaration.name, "translator");
    assert_eq!(declaration.description, "Translates text.");

    let treq = &translator_model.requests()[0];
    assert_eq!(
        treq.contents,
        vec![Content::user("hello")],
        "only the request, no parent history"
    );
    assert_eq!(
        treq.system_instruction.as_ref().unwrap().text(),
        "Translate to French. Tone: formal."
    );

    let s = session(&runner).await;
    let fr = s
        .events
        .iter()
        .find_map(|e| e.function_responses().next().cloned())
        .unwrap();
    assert_eq!(Value::Object(fr.response), json!({"result": "bonjour"}));
    assert_eq!(
        s.state["last_translation"], "bonjour",
        "child state copied back"
    );
    assert_eq!(
        assistant_model.requests().len(),
        2,
        "assistant summarized the result"
    );
}

#[tokio::test]
async fn agent_tool_can_skip_summarization() {
    let child = FnAgent::new("lookup", |ctx: InvocationContext| {
        let event = ctx.new_event().with_content(Content::model("42"));
        Box::pin(stream::once(async move { Ok(event) }))
    })
    .unwrap()
    .with_description("Looks things up.");
    let model =
        MockModel::new("m").reply_function_call("lookup", obj(json!({"request": "answer?"})));
    let agent = LlmAgent::builder("asker")
        .model(model.clone())
        .tool(AgentTool::new(child).unwrap().skip_summarization(true))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let out = events(&runner, "x").await;
    assert_eq!(model.requests().len(), 1);
    let last = out.last().unwrap();
    assert!(last.is_final_response());
    assert_eq!(
        last.function_responses().next().unwrap().response["result"],
        "42"
    );
}

#[test]
fn tree_name_validation_spans_all_agent_kinds() {
    let dup = LlmAgent::builder("root")
        .model(MockModel::new("m"))
        .sub_agent(counter_agent("x", Arc::default()))
        .sub_agent(
            LoopAgent::builder("loop")
                .sub_agent(counter_agent("x", Arc::default()))
                .build()
                .unwrap(),
        )
        .build();
    assert!(dup.is_err());
    assert!(
        ParallelAgent::builder("p")
            .sub_agent(counter_agent("p", Arc::default()))
            .build()
            .is_err()
    );
}
