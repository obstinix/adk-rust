//! LlmAgent + Runner lifecycle, driven by MockModel.
#![cfg(feature = "testing")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use adkit::model::{GenerateConfig, LlmResponse};
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use adkit::types::{FunctionCall, JsonObject, PartData};
use futures::StreamExt;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

fn obj(v: Value) -> JsonObject {
    v.as_object().cloned().unwrap()
}

#[derive(Deserialize, JsonSchema)]
struct CityArgs {
    city: String,
}

fn weather_tool(calls: Arc<AtomicUsize>) -> FunctionTool {
    FunctionTool::new(
        "get_weather",
        "Weather for a city",
        move |args: CityArgs, ctx: ToolContext| {
            let calls = calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                ctx.set_state("last_city", args.city.clone());
                Ok(json!({ "city": args.city, "temp_c": 21 }))
            }
        },
    )
    .unwrap()
}

async fn session(runner: &Runner, user: &str, id: &str) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", user, id)))
        .await
        .unwrap()
        .unwrap()
}

async fn collect(stream: adkit::agent::EventStream) -> Vec<Result<Event>> {
    stream.collect().await
}

#[tokio::test]
async fn text_only_turn() {
    let model = MockModel::new("mock").reply_text("Hello, Ada!");
    let agent = LlmAgent::builder("assistant")
        .model(model.clone())
        .instruction("Greet {user:name?} warmly.")
        .generate_config(GenerateConfig::default().temperature(0.3))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();

    let reply = runner.ask("u1", "s1", "Hi").await.unwrap();
    assert_eq!(reply, "Hello, Ada!");

    let req = &model.requests()[0];
    assert_eq!(
        req.system_instruction.as_ref().unwrap().text(),
        "Greet  warmly."
    );
    assert_eq!(req.contents, vec![Content::user("Hi")]);
    assert_eq!(req.config.temperature, Some(0.3));
    assert!(!req.stream);

    let s = session(&runner, "u1", "s1").await;
    assert_eq!(s.events.len(), 2);
    assert_eq!(s.events[0].author, "user");
    assert_eq!(s.events[1].author, "assistant");
    assert_eq!(s.events[0].invocation_id, s.events[1].invocation_id);
}

#[tokio::test]
async fn tool_call_then_final_answer() {
    let calls = Arc::new(AtomicUsize::new(0));
    let model = MockModel::new("mock")
        .reply_function_call("get_weather", obj(json!({"city": "Paris"})))
        .reply_text("It is 21°C in Paris.");
    let agent = LlmAgent::builder("weather")
        .model(model.clone())
        .tool(weather_tool(calls.clone()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();

    let events: Vec<Event> = collect(runner.run("u1", "s1", Content::user("Weather in Paris?")))
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(events.len(), 3, "call, response, answer");
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let call = events[0].function_calls().next().unwrap();
    let call_id = call.id.clone().unwrap();
    assert!(call_id.starts_with("adk-"), "{call_id}");
    assert!(!events[0].is_final_response());

    let response = events[1].function_responses().next().unwrap();
    assert_eq!(response.id.as_deref(), Some(call_id.as_str()));
    assert_eq!(response.response["temp_c"], 21);
    assert_eq!(events[1].content.as_ref().unwrap().role, Some(Role::User));
    assert_eq!(events[1].actions.state_delta["last_city"], "Paris");
    assert!(events[2].is_final_response());

    // The second model call saw the call and its result, paired by id.
    let second = &model.requests()[1];
    assert_eq!(second.contents.len(), 3);
    assert_eq!(
        second.contents[1].function_calls().next().unwrap().id,
        Some(call_id.clone())
    );
    assert_eq!(
        second.contents[2].function_responses().next().unwrap().id,
        Some(call_id)
    );
    assert_eq!(second.tools[0].name, "get_weather");

    let s = session(&runner, "u1", "s1").await;
    assert_eq!(s.events.len(), 4);
    assert_eq!(s.state["last_city"], "Paris");
}

#[tokio::test]
async fn parallel_tool_calls_merge_into_one_event() {
    let calls = Arc::new(AtomicUsize::new(0));
    let both = Content::new(
        Role::Model,
        [
            Part::function_call(FunctionCall::new(
                "get_weather",
                obj(json!({"city": "Oslo"})),
            )),
            Part::function_call(FunctionCall::new("count", JsonObject::new())),
        ],
    );
    let count = FunctionTool::new(
        "count",
        "Counts",
        |_: JsonObject, ctx: ToolContext| async move {
            ctx.set_state("user:counted", true);
            Ok(42)
        },
    )
    .unwrap();
    let model = MockModel::new("m")
        .reply(LlmResponse::from_content(both))
        .reply_text("done");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .tool(weather_tool(calls.clone()))
        .tool(count)
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    assert_eq!(runner.ask("u", "s", "go").await.unwrap(), "done");

    let s = session(&runner, "u", "s").await;
    let responses: Vec<_> = s.events[2].function_responses().collect();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0].name, "get_weather");
    assert_eq!(responses[1].name, "count");
    assert_eq!(
        Value::Object(responses[1].response.clone()),
        json!({"result": 42})
    );
    assert_eq!(s.state["last_city"], "Oslo");
    assert_eq!(s.state["user:counted"], true);
}

#[tokio::test]
async fn tool_failures_are_reported_to_the_model() {
    let failing = FunctionTool::new("fail", "Always fails", |_: JsonObject, _| async move {
        Err::<Value, _>(Error::other("database unavailable"))
    })
    .unwrap();
    let three_calls = Content::new(
        Role::Model,
        [
            Part::function_call(FunctionCall::new("fail", JsonObject::new())),
            Part::function_call(FunctionCall::new("get_weather", obj(json!({"town": "x"})))),
            Part::function_call(FunctionCall::new("nope", JsonObject::new())),
        ],
    );
    let model = MockModel::new("m")
        .reply(LlmResponse::from_content(three_calls))
        .reply_text("sorry");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .tool(failing)
        .tool(weather_tool(Arc::default()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    assert_eq!(runner.ask("u", "s", "go").await.unwrap(), "sorry");

    let s = session(&runner, "u", "s").await;
    let r: Vec<_> = s.events[2]
        .function_responses()
        .map(|r| r.response["error"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(r[0], "database unavailable");
    assert!(r[1].contains("missing field `city`"), "{}", r[1]);
    assert!(
        r[2].contains("no tool with that name") && r[2].contains("fail, get_weather"),
        "{}",
        r[2]
    );
}

#[tokio::test]
async fn history_carries_across_turns() {
    let model = MockModel::new("m").reply_text("one").reply_text("two");
    let agent = LlmAgent::builder("a").model(model.clone()).build().unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    runner.ask("u", "s", "first").await.unwrap();
    runner.ask("u", "s", "second").await.unwrap();
    let texts: Vec<String> = model.requests()[1]
        .contents
        .iter()
        .map(Content::text)
        .collect();
    assert_eq!(texts, ["first", "one", "second"]);

    // A different session starts fresh.
    let model2 = MockModel::new("m").reply_text("x");
    let runner2 = Runner::builder(
        "app",
        LlmAgent::builder("a")
            .model(model2.clone())
            .build()
            .unwrap(),
    )
    .build()
    .unwrap();
    runner2.ask("u", "other", "hello").await.unwrap();
    assert_eq!(model2.requests()[0].contents.len(), 1);
}

#[tokio::test]
async fn output_key_and_instruction_state() {
    let model = MockModel::new("m").reply_text("Paris").reply_text("ok");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .instruction("Last answer: {capital?}")
        .output_key("capital")
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    runner.ask("u", "s", "Capital of France?").await.unwrap();
    assert_eq!(session(&runner, "u", "s").await.state["capital"], "Paris");
    runner.ask("u", "s", "Again").await.unwrap();
    let reqs = model.requests();
    assert_eq!(
        reqs[0].system_instruction.as_ref().unwrap().text(),
        "Last answer: "
    );
    assert_eq!(
        reqs[1].system_instruction.as_ref().unwrap().text(),
        "Last answer: Paris"
    );
}

#[tokio::test]
async fn missing_required_state_fails_the_run() {
    let model = MockModel::new("m").reply_text("unused");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .instruction("Hi {name}")
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let err = runner.ask("u", "s", "x").await.unwrap_err();
    assert!(matches!(err, Error::Configuration(_)), "{err}");
    assert!(model.requests().is_empty());
}

#[tokio::test]
async fn instruction_fn_is_used_verbatim() {
    let model = MockModel::new("m").reply_text("ok");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .instruction_fn(|ctx: InvocationContext| async move {
            Ok(format!("{{not_a_var}} for {}", ctx.agent_name()))
        })
        .build()
        .unwrap();
    Runner::builder("app", agent)
        .build()
        .unwrap()
        .ask("u", "s", "x")
        .await
        .unwrap();
    assert_eq!(
        model.requests()[0]
            .system_instruction
            .as_ref()
            .unwrap()
            .text(),
        "{not_a_var} for a"
    );
}

#[tokio::test]
async fn before_agent_short_circuit_ends_invocation() {
    let model = MockModel::new("m").reply_text("never");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .before_agent(|ctx: CallbackContext| async move {
            ctx.set_state("blocked", true);
            Ok(Some(Content::model("Service closed.")))
        })
        .after_agent(|_| async { panic!("after_agent must not run after the invocation ended") })
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "Service closed.");
    assert!(model.requests().is_empty());
    assert_eq!(session(&runner, "u", "s").await.state["blocked"], true);
}

#[tokio::test]
async fn before_and_after_agent_state_only() {
    let model = MockModel::new("m").reply_text("answer");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .before_agent(|ctx: CallbackContext| async move {
            ctx.set_state("started", true);
            Ok(None)
        })
        .after_agent(|_| async { Ok(Some(Content::model("(signed)"))) })
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let events: Vec<Event> = collect(runner.run("u", "s", Content::user("x")))
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(events.len(), 3);
    assert!(events[0].content.is_none());
    assert_eq!(events[0].actions.state_delta["started"], true);
    assert_eq!(events[1].text(), "answer");
    assert_eq!(events[2].text(), "(signed)");
    assert_eq!(
        runner.ask("u", "s2", "y").await.unwrap_err().to_string(),
        "invalid response: MockModel has no scripted turn left"
    );
}

#[tokio::test]
async fn model_callbacks() {
    let model = MockModel::new("m").reply_text("raw answer");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .before_model(
            |ctx: CallbackContext, mut req: adkit::model::LlmRequest| async move {
                req.contents.push(Content::user("(injected)"));
                ctx.set_state("before_model", true);
                Ok(BeforeModel::Continue(req))
            },
        )
        .after_model(|ctx: CallbackContext, mut resp: LlmResponse| async move {
            resp.content = Some(Content::model(resp.text_content().to_uppercase()));
            ctx.set_state("after_model", true);
            Ok(resp)
        })
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "RAW ANSWER");
    assert_eq!(
        model.requests()[0].contents.last().unwrap().text(),
        "(injected)"
    );
    let s = session(&runner, "u", "s").await;
    assert_eq!(s.events[1].actions.state_delta["before_model"], true);
    assert_eq!(s.events[1].actions.state_delta["after_model"], true);

    // Respond skips the model entirely.
    let model = MockModel::new("m");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .before_model(|_, _| async { Ok(BeforeModel::Respond(LlmResponse::text("cached"))) })
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "cached");
    assert!(model.requests().is_empty());
}

#[tokio::test]
async fn tool_callbacks() {
    let calls = Arc::new(AtomicUsize::new(0));
    let two = Content::new(
        Role::Model,
        [
            Part::function_call(FunctionCall::new(
                "get_weather",
                obj(json!({"city": "Rome"})),
            )),
            Part::function_call(FunctionCall::new(
                "get_weather",
                obj(json!({"city": "blocked"})),
            )),
        ],
    );
    let model = MockModel::new("m")
        .reply(LlmResponse::from_content(two))
        .reply_text("done");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .tool(weather_tool(calls.clone()))
        .before_tool(|_ctx: ToolContext, mut call: ToolCall| async move {
            if call.args["city"] == "blocked" {
                return Ok(BeforeTool::Respond(json!({"error": "not allowed"})));
            }
            call.args.insert("city".into(), json!("Milan"));
            Ok(BeforeTool::Continue(call))
        })
        .after_tool(
            |ctx: ToolContext, call: ToolCall, mut result: Value| async move {
                result["checked_by"] = json!(ctx.agent_name());
                result["call"] = json!(call.name);
                Ok(result)
            },
        )
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    runner.ask("u", "s", "go").await.unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the blocked call never ran"
    );
    let s = session(&runner, "u", "s").await;
    let r: Vec<_> = s.events[2]
        .function_responses()
        .map(|r| Value::Object(r.response.clone()))
        .collect();
    assert_eq!(r[0]["city"], "Milan", "before_tool changed the arguments");
    assert_eq!(r[0]["checked_by"], "a");
    assert_eq!(r[1]["error"], "not allowed");
    assert_eq!(
        r[1]["call"], "get_weather",
        "after_tool also sees short-circuited calls"
    );
}

#[tokio::test]
async fn callback_error_fails_the_run() {
    let model = MockModel::new("m").reply_text("x");
    let agent = LlmAgent::builder("a")
        .model(model)
        .before_model(|_, _| async { Err(Error::other("guardrail tripped")) })
        .build()
        .unwrap();
    let err = Runner::builder("app", agent)
        .build()
        .unwrap()
        .ask("u", "s", "x")
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "guardrail tripped");
}

#[tokio::test]
async fn dropping_the_stream_cancels_running_tools() {
    struct Flag(Arc<AtomicBool>);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let dropped = Arc::new(AtomicBool::new(false));
    let started = Arc::new(AtomicBool::new(false));
    let (d, st) = (dropped.clone(), started.clone());
    let slow = FunctionTool::new("slow", "Never finishes", move |_: JsonObject, _| {
        let flag = Flag(d.clone());
        let started = st.clone();
        async move {
            started.store(true, Ordering::SeqCst);
            let _flag = flag;
            std::future::pending::<()>().await;
            Ok(json!({}))
        }
    })
    .unwrap();
    let model = MockModel::new("m").reply_function_call("slow", JsonObject::new());
    let agent = LlmAgent::builder("a")
        .model(model)
        .tool(slow)
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();

    let mut stream = runner.run("u", "s", Content::user("go"));
    let call_event = stream.next().await.unwrap().unwrap();
    assert_eq!(call_event.function_calls().count(), 1);
    let waited = tokio::time::timeout(Duration::from_millis(100), stream.next()).await;
    assert!(waited.is_err(), "tool is still running");
    assert!(started.load(Ordering::SeqCst));
    assert!(!dropped.load(Ordering::SeqCst));
    drop(stream);
    assert!(
        dropped.load(Ordering::SeqCst),
        "dropping the stream dropped the tool future"
    );

    // What was yielded before cancelling is stored; nothing after it.
    let s = session(&runner, "u", "s").await;
    assert_eq!(s.events.len(), 2);
}

#[tokio::test]
async fn streaming_partials_are_yielded_but_not_stored() {
    let model = MockModel::new("m").reply_streamed_text(["Hel", "lo"]);
    let agent = LlmAgent::builder("a").model(model.clone()).build().unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let events: Vec<Event> = collect(runner.run_with_config(
        "u",
        "s",
        Content::user("x"),
        RunConfig::default().streaming(StreamingMode::Sse),
    ))
    .await
    .into_iter()
    .map(Result::unwrap)
    .collect();
    assert!(model.requests()[0].stream);
    assert_eq!(events.len(), 3);
    assert!(events[0].partial && events[1].partial && !events[2].partial);
    assert_eq!(events[2].text(), "Hello");
    let s = session(&runner, "u", "s").await;
    assert_eq!(s.events.len(), 2);
    assert_eq!(s.events[1].text(), "Hello");
}

#[tokio::test]
async fn model_call_limit_stops_tool_loops() {
    let mut model = MockModel::new("m");
    for _ in 0..10 {
        model = model.reply_function_call("get_weather", obj(json!({"city": "Loop"})));
    }
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .tool(weather_tool(Arc::default()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let out = collect(runner.run_with_config(
        "u",
        "s",
        Content::user("x"),
        RunConfig::default().max_llm_calls(3),
    ))
    .await;
    assert!(matches!(out.last().unwrap(), Err(Error::LimitExceeded(_))));
    assert_eq!(model.requests().len(), 3);
}

#[tokio::test]
async fn model_error_response_is_reported_by_ask() {
    let mut blocked = LlmResponse::default();
    blocked.error_code = Some("SAFETY".into());
    blocked.error_message = Some("blocked".into());
    let model = MockModel::new("m").reply(blocked);
    let agent = LlmAgent::builder("a").model(model).build().unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let err = runner.ask("u", "s", "x").await.unwrap_err();
    assert!(
        matches!(&err, Error::ModelError { code, .. } if code == "SAFETY"),
        "{err}"
    );
    let s = session(&runner, "u", "s").await;
    assert_eq!(s.events[1].error_code.as_deref(), Some("SAFETY"));
}

#[tokio::test]
async fn model_transport_error_fails_the_stream() {
    let model = MockModel::new("m").reply_error(Error::InvalidResponse("boom".into()));
    let agent = LlmAgent::builder("a").model(model).build().unwrap();
    let runner = Runner::builder("app", agent).build().unwrap();
    let out = collect(runner.run("u", "s", Content::user("x"))).await;
    assert!(matches!(
        out.last().unwrap(),
        Err(Error::InvalidResponse(_))
    ));
}

#[tokio::test]
async fn session_creation_rules() {
    let agent = LlmAgent::builder("a")
        .model(MockModel::new("m").reply_text("x"))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent.clone())
        .auto_create_session(false)
        .build()
        .unwrap();
    let err = runner.ask("u", "missing", "x").await.unwrap_err();
    assert!(matches!(err, Error::SessionNotFound { .. }), "{err}");

    let service = Arc::new(InMemorySessionService::new());
    service
        .create_session(
            CreateSessionRequest::new("app", "u")
                .with_session_id("s")
                .with_state("user:name", "Ada"),
        )
        .await
        .unwrap();
    let model = MockModel::new("m").reply_text("hi");
    let agent = LlmAgent::builder("a")
        .model(model.clone())
        .instruction("Name: {user:name}")
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .shared_session_service(service.clone())
        .auto_create_session(false)
        .build()
        .unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    assert_eq!(
        model.requests()[0]
            .system_instruction
            .as_ref()
            .unwrap()
            .text(),
        "Name: Ada"
    );
}

#[test]
fn builder_validation() {
    assert!(matches!(
        LlmAgent::builder("a").build(),
        Err(Error::Configuration(_))
    ));
    assert!(
        LlmAgent::builder("user")
            .model(MockModel::new("m"))
            .build()
            .is_err()
    );
    assert!(
        LlmAgent::builder("has space")
            .model(MockModel::new("m"))
            .build()
            .is_err()
    );
    let dup = LlmAgent::builder("a")
        .model(MockModel::new("m"))
        .tool(weather_tool(Arc::default()))
        .tool(weather_tool(Arc::default()))
        .build();
    assert!(matches!(dup, Err(Error::InvalidArgument(_))));
    let agent = LlmAgent::builder("a")
        .model(MockModel::new("m"))
        .build()
        .unwrap();
    assert!(Runner::builder(" ", agent).build().is_err());
}

#[tokio::test]
async fn deterministic_ids_with_platform() {
    use adkit::platform::{ManualClock, SequentialIds};
    let platform = Platform::new(
        ManualClock::new(Timestamp::from_secs_f64(5.0)),
        SequentialIds::new("id"),
    );
    let model = MockModel::new("m")
        .reply_function_call("get_weather", obj(json!({"city": "A"})))
        .reply_text("x");
    let agent = LlmAgent::builder("a")
        .model(model)
        .tool(weather_tool(Arc::default()))
        .build()
        .unwrap();
    let runner = Runner::builder("app", agent)
        .platform(platform)
        .build()
        .unwrap();
    let events: Vec<Event> = collect(runner.run("u", "s", Content::user("x")))
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    let s = session(&runner, "u", "s").await;
    let ids: Vec<_> = s.events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["id-2", "id-3", "id-5", "id-6"]);
    assert_eq!(events[0].invocation_id, "e-id-1");
    let call_id = events[0]
        .function_calls()
        .next()
        .unwrap()
        .id
        .clone()
        .unwrap();
    assert_eq!(call_id, "adk-id-4");
    assert!(s.events.iter().all(|e| e.timestamp.as_secs_f64() == 5.0));
    assert!(matches!(
        &s.events[2].content.as_ref().unwrap().parts[0].data,
        PartData::FunctionResponse(r) if r.id.as_deref() == Some("adk-id-4")
    ));
}
