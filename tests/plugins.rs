//! Plugin hooks: ordering, early exit and coverage, driven by MockModel.
#![cfg(feature = "testing")]

use std::sync::{Arc, Mutex};

use adkit::model::{LlmRequest, LlmResponse};
use adkit::plugin::Plugin;
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use adkit::types::JsonObject;
use futures::StreamExt;
use futures::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

type Log = Arc<Mutex<Vec<String>>>;

fn log(l: &Log, s: impl Into<String>) {
    l.lock().unwrap().push(s.into());
}

fn entries(l: &Log) -> Vec<String> {
    l.lock().unwrap().clone()
}

/// A plugin whose behavior is chosen per hook.
#[derive(Default)]
struct TestPlugin {
    name: String,
    log: Log,
    replace_user_message: Option<String>,
    halt_run: Option<String>,
    tag_events: bool,
    block_agent: Option<String>,
    respond_model: Option<String>,
    rewrite_request: bool,
    replace_model_response: Option<String>,
    recover_model_error: bool,
    respond_tool: Option<Value>,
    recover_tool_error: bool,
    replace_tool_result: Option<Value>,
    fail_before_model: bool,
}

impl Plugin for TestPlugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn on_user_message(
        &self,
        _ctx: InvocationContext,
        message: Content,
    ) -> BoxFuture<'_, Result<Option<Content>>> {
        log(
            &self.log,
            format!("{}:on_user_message:{}", self.name, message.text()),
        );
        let r = self.replace_user_message.clone().map(Content::user);
        Box::pin(async move { Ok(r) })
    }

    fn before_run(&self, ctx: InvocationContext) -> BoxFuture<'_, Result<Option<Content>>> {
        let user = ctx.user_content().map(Content::text).unwrap_or_default();
        log(&self.log, format!("{}:before_run:{user}", self.name));
        let r = self.halt_run.clone().map(Content::model);
        Box::pin(async move { Ok(r) })
    }

    fn on_event(
        &self,
        _ctx: InvocationContext,
        mut event: Event,
    ) -> BoxFuture<'_, Result<Option<Event>>> {
        let tag = self.tag_events;
        Box::pin(async move {
            if tag {
                let mut meta = JsonObject::new();
                meta.insert("tagged".into(), json!(true));
                event.custom_metadata = Some(meta);
                Ok(Some(event))
            } else {
                Ok(None)
            }
        })
    }

    fn after_run(&self, _ctx: InvocationContext) -> BoxFuture<'_, Result<()>> {
        log(&self.log, format!("{}:after_run", self.name));
        Box::pin(async { Ok(()) })
    }

    fn before_agent(&self, ctx: CallbackContext) -> BoxFuture<'_, Result<Option<Content>>> {
        log(
            &self.log,
            format!("{}:before_agent:{}", self.name, ctx.agent_name()),
        );
        let r = self.block_agent.clone().map(Content::model);
        Box::pin(async move { Ok(r) })
    }

    fn before_model(
        &self,
        _ctx: CallbackContext,
        mut request: LlmRequest,
    ) -> BoxFuture<'_, Result<BeforeModel>> {
        log(&self.log, format!("{}:before_model", self.name));
        let respond = self.respond_model.clone();
        let rewrite = self.rewrite_request;
        let fail = self.fail_before_model;
        Box::pin(async move {
            if fail {
                return Err(Error::other("plugin refused"));
            }
            if rewrite {
                request.contents.push(Content::user("(plugin)"));
            }
            Ok(match respond {
                Some(text) => BeforeModel::Respond(LlmResponse::text(text)),
                None => BeforeModel::Continue(request),
            })
        })
    }

    fn after_model(
        &self,
        _ctx: CallbackContext,
        _response: LlmResponse,
    ) -> BoxFuture<'_, Result<Option<LlmResponse>>> {
        log(&self.log, format!("{}:after_model", self.name));
        let r = self.replace_model_response.clone().map(LlmResponse::text);
        Box::pin(async move { Ok(r) })
    }

    fn on_model_error<'a>(
        &'a self,
        _ctx: CallbackContext,
        error: &'a Error,
    ) -> BoxFuture<'a, Result<Option<LlmResponse>>> {
        log(&self.log, format!("{}:on_model_error:{error}", self.name));
        let r = self
            .recover_model_error
            .then(|| LlmResponse::text("fallback answer"));
        Box::pin(async move { Ok(r) })
    }

    fn before_tool(&self, _ctx: ToolContext, call: ToolCall) -> BoxFuture<'_, Result<BeforeTool>> {
        log(
            &self.log,
            format!("{}:before_tool:{}", self.name, call.name),
        );
        let r = self.respond_tool.clone();
        Box::pin(async move {
            Ok(match r {
                Some(v) => BeforeTool::Respond(v),
                None => BeforeTool::Continue(call),
            })
        })
    }

    fn after_tool(
        &self,
        _ctx: ToolContext,
        _call: ToolCall,
        result: Value,
    ) -> BoxFuture<'_, Result<Option<Value>>> {
        log(&self.log, format!("{}:after_tool:{result}", self.name));
        let r = self.replace_tool_result.clone();
        Box::pin(async move { Ok(r) })
    }

    fn on_tool_error<'a>(
        &'a self,
        _ctx: ToolContext,
        _call: ToolCall,
        error: &'a Error,
    ) -> BoxFuture<'a, Result<Option<Value>>> {
        log(&self.log, format!("{}:on_tool_error:{error}", self.name));
        let r = self.recover_tool_error.then(|| json!({"recovered": true}));
        Box::pin(async move { Ok(r) })
    }
}

fn plugin(name: &str, log: &Log) -> TestPlugin {
    TestPlugin {
        name: name.into(),
        log: log.clone(),
        ..Default::default()
    }
}

#[derive(Deserialize, JsonSchema)]
struct Args {
    ok: bool,
}

fn checker() -> FunctionTool {
    FunctionTool::new("check", "Checks", |args: Args, _| async move {
        if args.ok {
            Ok(json!({"status": "fine"}))
        } else {
            Err(Error::other("check failed"))
        }
    })
    .unwrap()
}

fn agent_with_log(model: &MockModel, l: &Log) -> LlmAgent {
    let (l1, l2, l3, l4) = (l.clone(), l.clone(), l.clone(), l.clone());
    LlmAgent::builder("assistant")
        .model(model.clone())
        .tool(checker())
        .before_agent(move |_| {
            log(&l1, "agent:before_agent");
            async { Ok(None) }
        })
        .before_model(move |_, req: LlmRequest| {
            log(&l2, format!("agent:before_model:{}", req.contents.len()));
            async move { Ok(BeforeModel::Continue(req)) }
        })
        .after_model(move |_, resp: LlmResponse| {
            log(&l3, "agent:after_model");
            async move { Ok(resp) }
        })
        .after_tool(move |_, _, result: Value| {
            log(&l4, format!("agent:after_tool:{result}"));
            async move { Ok(result) }
        })
        .build()
        .unwrap()
}

async fn stored(runner: &Runner) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "s")))
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn plugins_run_before_agent_callbacks_in_order() {
    let l = Log::default();
    let model = MockModel::new("m").reply_text("hi");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            rewrite_request: true,
            ..plugin("p1", &l)
        })
        .plugin(plugin("p2", &l))
        .build()
        .unwrap();
    assert_eq!(runner.ask("u", "s", "hello").await.unwrap(), "hi");
    assert_eq!(
        entries(&l),
        [
            "p1:on_user_message:hello",
            "p2:on_user_message:hello",
            "p1:before_run:hello",
            "p2:before_run:hello",
            "p1:before_agent:assistant",
            "p2:before_agent:assistant",
            "agent:before_agent",
            "p1:before_model",
            "p2:before_model",
            "agent:before_model:2",
            "p1:after_model",
            "p2:after_model",
            "agent:after_model",
            "p1:after_run",
            "p2:after_run",
        ]
    );
    assert_eq!(
        model.requests()[0].contents.last().unwrap().text(),
        "(plugin)"
    );
}

#[tokio::test]
async fn first_plugin_answer_wins_and_skips_the_rest() {
    let l = Log::default();
    let model = MockModel::new("m");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            respond_model: Some("from plugin".into()),
            ..plugin("p1", &l)
        })
        .plugin(plugin("p2", &l))
        .build()
        .unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "from plugin");
    let e = entries(&l);
    assert!(e.contains(&"p1:before_model".to_owned()));
    assert!(!e.contains(&"p2:before_model".to_owned()), "{e:?}");
    assert!(
        !e.iter().any(|x| x.starts_with("agent:before_model")),
        "{e:?}"
    );
    assert!(model.requests().is_empty());
}

#[tokio::test]
async fn plugin_can_block_an_agent() {
    let l = Log::default();
    let model = MockModel::new("m");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            block_agent: Some("maintenance".into()),
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "maintenance");
    assert!(!entries(&l).contains(&"agent:before_agent".to_owned()));
    assert!(model.requests().is_empty());
}

#[tokio::test]
async fn after_model_replacement_skips_agent_callback() {
    let l = Log::default();
    let model = MockModel::new("m").reply_text("original");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            replace_model_response: Some("redacted".into()),
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "redacted");
    assert!(!entries(&l).contains(&"agent:after_model".to_owned()));
}

#[tokio::test]
async fn model_errors_can_be_recovered() {
    let l = Log::default();
    let model = MockModel::new("m").reply_error(Error::InvalidResponse("upstream broke".into()));
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            recover_model_error: true,
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    assert_eq!(runner.ask("u", "s", "x").await.unwrap(), "fallback answer");
    assert!(entries(&l).contains(&"p:on_model_error:invalid response: upstream broke".to_owned()));

    // Without recovery the error fails the run, and after_run is not called.
    let l = Log::default();
    let model = MockModel::new("m").reply_error(Error::InvalidResponse("upstream broke".into()));
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(plugin("p", &l))
        .build()
        .unwrap();
    assert!(runner.ask("u", "s", "x").await.is_err());
    assert!(!entries(&l).contains(&"p:after_run".to_owned()));
}

#[tokio::test]
async fn tool_hooks() {
    // before_tool answers in the tool's place.
    let l = Log::default();
    let model = MockModel::new("m")
        .reply_function_call("check", json!({"ok": true}).as_object().cloned().unwrap())
        .reply_text("done");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            respond_tool: Some(json!({"status": "cached"})),
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    let s = stored(&runner).await;
    assert_eq!(
        s.events[2].function_responses().next().unwrap().response["status"],
        "cached"
    );

    // on_tool_error recovers a failing tool; after_tool replacement skips the agent's callback.
    let l = Log::default();
    let model = MockModel::new("m")
        .reply_function_call("check", json!({"ok": false}).as_object().cloned().unwrap())
        .reply_text("done");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            recover_tool_error: true,
            replace_tool_result: Some(json!({"final": 1})),
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    let e = entries(&l);
    assert!(
        e.contains(&"p:on_tool_error:check failed".to_owned()),
        "{e:?}"
    );
    assert!(
        e.contains(&r#"p:after_tool:{"recovered":true}"#.to_owned()),
        "{e:?}"
    );
    assert!(
        !e.iter().any(|x| x.starts_with("agent:after_tool")),
        "{e:?}"
    );
    let s = stored(&runner).await;
    assert_eq!(
        Value::Object(
            s.events[2]
                .function_responses()
                .next()
                .unwrap()
                .response
                .clone()
        ),
        json!({"final": 1})
    );
}

#[tokio::test]
async fn user_message_replacement_and_event_rewrite() {
    let l = Log::default();
    let model = MockModel::new("m").reply_text("ok");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            replace_user_message: Some("[redacted]".into()),
            tag_events: true,
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    runner.ask("u", "s", "my card is 4111").await.unwrap();
    assert_eq!(
        model.requests()[0].contents,
        vec![Content::user("[redacted]")]
    );
    assert!(
        entries(&l).contains(&"p:before_run:[redacted]".to_owned()),
        "ctx sees the replacement"
    );
    let s = stored(&runner).await;
    assert_eq!(s.events[0].text(), "[redacted]");
    assert!(
        !format!("{s:?}").contains("4111"),
        "original message never stored"
    );
    assert_eq!(
        s.events[1].custom_metadata.as_ref().unwrap()["tagged"],
        true
    );
}

#[tokio::test]
async fn before_run_can_halt_the_turn() {
    let l = Log::default();
    let model = MockModel::new("m");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            halt_run: Some("Rate limited, try later.".into()),
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    let out: Vec<Event> = runner
        .run("u", "s", Content::user("x"))
        .map(Result::unwrap)
        .collect()
        .await;
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].author, "model");
    assert_eq!(out[0].text(), "Rate limited, try later.");
    assert!(model.requests().is_empty());
    assert!(entries(&l).contains(&"p:after_run".to_owned()));
    assert_eq!(stored(&runner).await.events.len(), 2);
}

#[tokio::test]
async fn plugin_errors_fail_the_run() {
    let l = Log::default();
    let model = MockModel::new("m").reply_text("x");
    let runner = Runner::builder("app", agent_with_log(&model, &l))
        .plugin(TestPlugin {
            fail_before_model: true,
            ..plugin("p", &l)
        })
        .build()
        .unwrap();
    assert_eq!(
        runner.ask("u", "s", "x").await.unwrap_err().to_string(),
        "plugin refused"
    );
}

#[tokio::test]
async fn plugins_reach_sub_agents_and_agent_tools() {
    let l = Log::default();
    let inner_model = MockModel::new("i").reply_text("inner");
    let helper = LlmAgent::builder("helper")
        .model(inner_model)
        .build()
        .unwrap();
    let outer_model = MockModel::new("o")
        .reply_function_call(
            "helper",
            json!({"request": "go"}).as_object().cloned().unwrap(),
        )
        .reply_text("outer");
    let main = LlmAgent::builder("main")
        .model(outer_model)
        .tool(AgentTool::new(helper).unwrap())
        .build()
        .unwrap();
    let after = LlmAgent::builder("after")
        .model(MockModel::new("a").reply_text("after"))
        .build()
        .unwrap();
    let pipeline = SequentialAgent::builder("p")
        .sub_agent(main)
        .sub_agent(after)
        .build()
        .unwrap();
    let runner = Runner::builder("app", pipeline)
        .plugin(plugin("watch", &l))
        .build()
        .unwrap();
    runner.ask("u", "s", "x").await.unwrap();
    let agents: Vec<_> = entries(&l)
        .into_iter()
        .filter_map(|e| e.strip_prefix("watch:before_agent:").map(str::to_owned))
        .collect();
    assert_eq!(agents, ["p", "main", "helper", "after"]);
}
