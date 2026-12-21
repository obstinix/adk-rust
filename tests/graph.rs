//! Graph workflows: scenarios adapted from ADK Go's `workflow/*_test.go`
//! (routing, joins, retries, timeouts, human input), driven through a Runner.
#![cfg(feature = "testing")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adkit::graph::{FnNode, NodeContext, NodeOutput, RequestInput, RetryPolicy, START, Workflow};
use adkit::prelude::*;
use adkit::session::GetSessionRequest;
use adkit::testing::MockModel;
use futures::{StreamExt, TryStreamExt};
use serde_json::{Value, json};

fn runner(wf: Workflow) -> Runner {
    Runner::builder("app", wf).build().unwrap()
}

async fn turn(runner: &Runner, message: Content) -> Result<Vec<Event>> {
    runner.run("u", "s", message).try_collect().await
}

async fn say(runner: &Runner, text: &str) -> Result<Vec<Event>> {
    turn(runner, Content::user(text)).await
}

async fn session(runner: &Runner) -> Session {
    runner
        .session_service()
        .get_session(GetSessionRequest::new(SessionKey::new("app", "u", "s")))
        .await
        .unwrap()
        .unwrap()
}

/// `(node, output)` for every event carrying an output, in order.
fn outputs(events: &[Event]) -> Vec<(String, Value)> {
    events
        .iter()
        .filter_map(|e| {
            let node = e.node_info.as_ref()?.path.rsplit('/').next()?.to_owned();
            Some((node, e.output.clone()?))
        })
        .collect()
}

fn output_of(events: &[Event], node: &str) -> Option<Value> {
    outputs(events)
        .into_iter()
        .find(|(n, _)| n == node)
        .map(|(_, v)| v)
}

/// A node that outputs `f(input)`.
fn map(name: &str, f: impl Fn(Value) -> Value + Send + Sync + 'static) -> FnNode {
    let f = Arc::new(f);
    FnNode::new(name, move |_ctx, input| {
        let f = f.clone();
        async move { Ok(NodeOutput::value(f(input))) }
    })
}

fn append(name: &str, suffix: &'static str) -> FnNode {
    map(name, move |v| {
        json!(format!("{}{suffix}", v.as_str().unwrap_or_default()))
    })
}

/// The workflow's saved progress, if any.
async fn saved_state(runner: &Runner, wf: &str) -> Option<Value> {
    session(runner)
        .await
        .state
        .get(&format!("_adkit_workflow:/{wf}"))
        .cloned()
        .filter(|v| !v.is_null())
}

#[tokio::test]
async fn linear_chain_passes_outputs_along() {
    let wf = Workflow::builder("wf")
        .node(append("a", "+a"))
        .node(append("b", "+b"))
        .node(append("c", "+c"))
        .edge(START, "a")
        .chain(["a", "b", "c"])
        .build()
        .unwrap();
    let runner = runner(wf);
    let events = say(&runner, "in").await.unwrap();
    assert_eq!(
        outputs(&events),
        [
            ("a".into(), json!("in+a")),
            ("b".into(), json!("in+a+b")),
            ("c".into(), json!("in+a+b+c")),
        ]
    );
    let event = &events[0];
    assert_eq!(event.author, "wf");
    assert!(event.routes.is_empty() && event.actions.route.is_none());
    assert_eq!(event.node_info.as_ref().unwrap().path, "wf/a");
    assert_eq!(event.branch, None);
    // Persisted with the new fields, and no saved state for a finished run.
    let s = session(&runner).await;
    assert_eq!(outputs(&s.events).len(), 3);
    assert!(saved_state(&runner, "wf").await.is_none());
}

#[tokio::test]
async fn nodes_know_their_trigger_and_see_earlier_state() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let wf = Workflow::builder("wf")
        .node(FnNode::new("writer", |_, _| async {
            Ok(NodeOutput::value("done").state("color", "blue"))
        }))
        .node(FnNode::new("reader", move |ctx: NodeContext, _| {
            let log = log.clone();
            async move {
                log.lock().unwrap().push((
                    ctx.triggered_by().to_owned(),
                    ctx.state("color"),
                    ctx.attempt(),
                ));
                Ok(NodeOutput::new())
            }
        }))
        .edge(START, "writer")
        .edge("writer", "reader")
        .build()
        .unwrap();
    say(&runner(wf), "go").await.unwrap();
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [("writer".to_owned(), Some(json!("blue")), 1)]
    );
}

fn router(routes: Vec<&'static str>) -> FnNode {
    FnNode::new("router", move |_, input| {
        let routes = routes.clone();
        async move {
            let mut out = NodeOutput::value(input);
            for r in routes {
                out = out.route(r);
            }
            Ok(out)
        }
    })
}

/// A leaf node that records that it ran with a message, not an output.
fn leaf(name: &'static str) -> FnNode {
    FnNode::new(name, move |_, _| async move {
        Ok(NodeOutput::new().message(Content::model(name)))
    })
}

async fn routed(routes: Vec<&'static str>, with_default: bool, with_plain: bool) -> Vec<String> {
    let mut b = Workflow::builder("wf")
        .node(router(routes))
        .node(leaf("yes"))
        .node(leaf("no"))
        .node(leaf("seven"))
        .node(leaf("fallback"))
        .node(leaf("always"))
        .edge(START, "router")
        .route("router", true, "yes")
        .route("router", false, "no")
        .route("router", 7, "seven");
    b = if with_default {
        b.default_route("router", "fallback")
    } else {
        b.route("router", "never", "fallback")
    };
    b = if with_plain {
        b.edge("router", "always")
    } else {
        b.route("router", "never", "always")
    };
    let events = say(&runner(b.build().unwrap()), "x").await.unwrap();
    let mut ran: Vec<String> = events
        .iter()
        .map(Event::text)
        .filter(|t| !t.is_empty())
        .collect();
    ran.sort();
    ran
}

#[tokio::test]
async fn routes_choose_edges() {
    // Bool and int route values, as in Go's BoolRoute/IntRoute.
    assert_eq!(routed(vec!["true"], true, false).await, ["yes"]);
    assert_eq!(routed(vec!["false"], true, false).await, ["no"]);
    assert_eq!(routed(vec!["7"], true, false).await, ["seven"]);
    // Several route values follow several edges.
    assert_eq!(
        routed(vec!["true", "7"], true, false).await,
        ["seven", "yes"]
    );
    // No match: the default edge.
    assert_eq!(routed(vec!["other"], true, false).await, ["fallback"]);
    // No route chosen at all: the default edge too.
    assert_eq!(routed(vec![], true, false).await, ["fallback"]);
    // No match and no default: this path stops, without an error.
    assert!(routed(vec!["other"], false, false).await.is_empty());
    // A plain edge does not count as a match, so the default still fires.
    assert_eq!(routed(vec![], true, true).await, ["always", "fallback"]);
    // A matched route suppresses the default but not the plain edge.
    assert_eq!(routed(vec!["true"], true, true).await, ["always", "yes"]);
}

#[tokio::test]
async fn loops_run_until_a_route_exits() {
    let wf = Workflow::builder("wf")
        .node(FnNode::new("count", |ctx: NodeContext, _| async move {
            let n = ctx.state("n").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
            Ok(NodeOutput::value(n)
                .state("n", n)
                .route(if n < 3 { "again" } else { "done" }))
        }))
        .node(map("finish", |v| v))
        .edge(START, "count")
        .route("count", "again", "count")
        .route("count", "done", "finish")
        .build()
        .unwrap();
    let events = say(&runner(wf), "go").await.unwrap();
    assert_eq!(
        outputs(&events),
        [
            ("count".into(), json!(1)),
            ("count".into(), json!(2)),
            ("count".into(), json!(3)),
            ("finish".into(), json!(3)),
        ]
    );
}

/// A node that waits until `peer` has started, so it only finishes if both
/// run at the same time.
fn rendezvous(name: &'static str, started: Arc<AtomicUsize>) -> FnNode {
    FnNode::new(name, move |ctx: NodeContext, _| {
        let started = started.clone();
        async move {
            started.fetch_add(1, Ordering::SeqCst);
            while started.load(Ordering::SeqCst) < 2 {
                tokio::task::yield_now().await;
            }
            Ok(NodeOutput::value(json!(ctx.invocation().branch())))
        }
    })
}

#[tokio::test]
async fn fan_out_runs_concurrently_on_branches_and_join_collects() {
    let started = Arc::new(AtomicUsize::new(0));
    let wf = Workflow::builder("wf")
        .node(append("split", ""))
        .node(rendezvous("left", started.clone()))
        .node(rendezvous("right", started.clone()))
        .node(map("after", |v| v))
        .join("merge")
        .edge(START, "split")
        .edge("split", "left")
        .edge("split", "right")
        .edge("left", "merge")
        .edge("right", "merge")
        .edge("merge", "after")
        .build()
        .unwrap();
    let events = tokio::time::timeout(Duration::from_secs(5), say(&runner(wf), "x"))
        .await
        .expect("branches did not run concurrently")
        .unwrap();
    let merged = json!({"left": "wf.left", "right": "wf.right"});
    assert_eq!(output_of(&events, "after"), Some(merged));
    // The join and its successor run on the branches' common prefix.
    let after = events
        .iter()
        .find(|e| e.node_info.as_ref().unwrap().path == "wf/after")
        .unwrap();
    assert_eq!(after.branch.as_deref(), Some("wf"));
}

#[tokio::test]
async fn join_waits_for_every_predecessor_and_keeps_missing_outputs() {
    let wf = Workflow::builder("wf")
        .node(append("a", "a"))
        .node(append("b", "b"))
        .node(FnNode::new("silent", |_, _| async {
            Ok(NodeOutput::new())
        }))
        .node(append("slow", "slow"))
        .node(map("after", |v| v))
        .join("merge")
        .edge(START, "a")
        .edge(START, "b")
        .edge(START, "silent")
        .edge("b", "slow")
        .edge("a", "merge")
        .edge("slow", "merge")
        .edge("silent", "merge")
        .edge("merge", "after")
        .build()
        .unwrap();
    let events = say(&runner(wf), "").await.unwrap();
    let after: Vec<_> = outputs(&events)
        .into_iter()
        .filter(|(n, _)| n == "after")
        .collect();
    assert_eq!(
        after,
        [(
            "after".into(),
            json!({"a": "a", "slow": "bslow", "silent": null})
        )]
    );
}

#[tokio::test]
async fn a_node_triggered_twice_runs_twice_but_never_concurrently() {
    let running = Arc::new(AtomicUsize::new(0));
    let max = Arc::new(AtomicUsize::new(0));
    let runs = Arc::new(AtomicUsize::new(0));
    let (r, m, n) = (running.clone(), max.clone(), runs.clone());
    let wf = Workflow::builder("wf")
        .node(append("a", "a"))
        .node(append("b", "b"))
        .node(FnNode::new("shared", move |_, input| {
            let (r, m, n) = (r.clone(), m.clone(), n.clone());
            async move {
                let now = r.fetch_add(1, Ordering::SeqCst) + 1;
                m.fetch_max(now, Ordering::SeqCst);
                for _ in 0..5 {
                    tokio::task::yield_now().await;
                }
                r.fetch_sub(1, Ordering::SeqCst);
                n.fetch_add(1, Ordering::SeqCst);
                Ok(NodeOutput::new().message(Content::model(input.to_string())))
            }
        }))
        .edge(START, "a")
        .edge(START, "b")
        .edge("a", "shared")
        .edge("b", "shared")
        .build()
        .unwrap();
    say(&runner(wf), "").await.unwrap();
    assert_eq!(runs.load(Ordering::SeqCst), 2);
    assert_eq!(max.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn max_concurrency_limits_running_nodes() {
    let running = Arc::new(AtomicUsize::new(0));
    let max = Arc::new(AtomicUsize::new(0));
    let busy = |name: &str| {
        let (r, m) = (running.clone(), max.clone());
        FnNode::new(name, move |_, _| {
            let (r, m) = (r.clone(), m.clone());
            async move {
                let now = r.fetch_add(1, Ordering::SeqCst) + 1;
                m.fetch_max(now, Ordering::SeqCst);
                for _ in 0..5 {
                    tokio::task::yield_now().await;
                }
                r.fetch_sub(1, Ordering::SeqCst);
                Ok(NodeOutput::new())
            }
        })
    };
    let build = |limit| {
        Workflow::builder("wf")
            .node(busy("a"))
            .node(busy("b"))
            .node(busy("c"))
            .edge(START, "a")
            .edge(START, "b")
            .edge(START, "c")
            .max_concurrency(limit)
            .build()
            .unwrap()
    };
    say(&runner(build(2)), "").await.unwrap();
    assert_eq!(max.swap(0, Ordering::SeqCst), 2);
    say(&runner(build(1)), "").await.unwrap();
    assert_eq!(max.swap(0, Ordering::SeqCst), 1);
    say(&runner(build(0)), "").await.unwrap();
    assert_eq!(max.swap(0, Ordering::SeqCst), 3);
}

fn flaky(failures: usize, calls: Arc<AtomicUsize>) -> FnNode {
    FnNode::new("flaky", move |ctx: NodeContext, input| {
        let calls = calls.clone();
        async move {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            assert_eq!(ctx.attempt() as usize, n + 1);
            if n < failures {
                Err(Error::InvalidResponse(format!("attempt {}", n + 1)))
            } else {
                Ok(NodeOutput::value(input))
            }
        }
    })
}

fn quick_retry(max_attempts: u32) -> RetryPolicy {
    RetryPolicy::new()
        .max_attempts(max_attempts)
        .initial_delay(Duration::from_millis(1))
        .jitter(0.0)
}

#[tokio::test]
async fn retries_rerun_a_failed_node_with_the_same_input() {
    let calls = Arc::new(AtomicUsize::new(0));
    let wf = Workflow::builder("wf")
        .node(append("first", "!"))
        .node(flaky(2, calls.clone()))
        .node(append("last", "?"))
        .edge(START, "first")
        .chain(["first", "flaky", "last"])
        .retry("flaky", quick_retry(3))
        .build()
        .unwrap();
    let events = say(&runner(wf), "x").await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(output_of(&events, "last"), Some(json!("x!?")));
}

#[tokio::test]
async fn exhausted_retries_fail_the_workflow_with_the_node_error() {
    let calls = Arc::new(AtomicUsize::new(0));
    let wf = Workflow::builder("wf")
        .node(flaky(5, calls.clone()))
        .edge(START, "flaky")
        .retry("flaky", quick_retry(2))
        .build()
        .unwrap();
    let err = say(&runner(wf), "x").await.unwrap_err();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    match err {
        Error::Node { node, source } => {
            assert_eq!(node, "flaky");
            assert!(matches!(*source, Error::InvalidResponse(ref m) if m == "attempt 2"));
        }
        other => panic!("unexpected {other:?}"),
    }

    // A predicate can refuse to retry.
    let calls = Arc::new(AtomicUsize::new(0));
    let wf = Workflow::builder("wf")
        .node(flaky(5, calls.clone()))
        .edge(START, "flaky")
        .retry(
            "flaky",
            quick_retry(5).retry_if(|e| matches!(e, Error::Timeout(_))),
        )
        .build()
        .unwrap();
    assert!(say(&runner(wf), "x").await.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn timeouts_fail_slow_nodes_and_can_be_retried() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let slow_once = FnNode::new("slow", move |_, _| {
        let c = c.clone();
        async move {
            if c.fetch_add(1, Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
            Ok(NodeOutput::value("fast enough"))
        }
    });
    let wf = Workflow::builder("wf")
        .node(slow_once)
        .edge(START, "slow")
        .timeout("slow", Duration::from_millis(50))
        .retry("slow", quick_retry(2))
        .build()
        .unwrap();
    let events = say(&runner(wf), "").await.unwrap();
    assert_eq!(output_of(&events, "slow"), Some(json!("fast enough")));
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    let wf = Workflow::builder("wf")
        .node(FnNode::new("stuck", |_, _| async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(NodeOutput::new())
        }))
        .edge(START, "stuck")
        .timeout("stuck", Duration::from_millis(20))
        .build()
        .unwrap();
    match say(&runner(wf), "").await.unwrap_err() {
        Error::Node { node, source } => {
            assert_eq!(node, "stuck");
            assert!(matches!(*source, Error::Timeout(_)));
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn a_failing_node_cancels_its_running_siblings() {
    let finished = Arc::new(AtomicUsize::new(0));
    let f = finished.clone();
    let wf = Workflow::builder("wf")
        .node(FnNode::new("forever", move |_, _| {
            let f = f.clone();
            async move {
                futures::future::pending::<()>().await;
                f.fetch_add(1, Ordering::SeqCst);
                Ok(NodeOutput::new())
            }
        }))
        .node(FnNode::new("boom", |_, _| async {
            Err(Error::InvalidResponse("boom".into()))
        }))
        .edge(START, "forever")
        .edge(START, "boom")
        .build()
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(5), say(&runner(wf), "")).await;
    let err = result
        .expect("the failure did not stop the workflow")
        .unwrap_err();
    assert!(matches!(err, Error::Node { ref node, .. } if node == "boom"));
    assert_eq!(finished.load(Ordering::SeqCst), 0);
}

/// A node that yields the given events.
struct Emits(&'static str, Vec<Event>);

impl adkit::graph::Node for Emits {
    fn name(&self) -> &str {
        self.0
    }

    fn run(&self, ctx: NodeContext, _input: Value) -> adkit::agent::EventStream {
        let events: Vec<Result<Event>> = self
            .1
            .iter()
            .cloned()
            .map(|mut e| {
                e.id = ctx.invocation().platform().new_id();
                e.invocation_id = ctx.invocation().invocation_id().to_owned();
                Ok(e)
            })
            .collect();
        Box::pin(futures::stream::iter(events))
    }
}

#[tokio::test]
async fn route_choices_are_stored_in_both_adk_forms() {
    let wf = Workflow::builder("wf")
        .node(router(vec!["true"]))
        .node(leaf("yes"))
        .edge(START, "router")
        .route("router", true, "yes")
        .build()
        .unwrap();
    let runner = runner(wf);
    say(&runner, "x").await.unwrap();
    let stored = session(&runner).await;
    let choice = stored.events.iter().find(|e| !e.routes.is_empty()).unwrap();
    assert_eq!(choice.routes, ["true"]);
    assert_eq!(choice.actions.route, Some(json!(["true"])));
    let written = serde_json::to_value(choice).unwrap();
    assert_eq!(written["routes"], json!(["true"]));
    assert_eq!(written["actions"]["route"], json!(["true"]));
}

#[tokio::test]
async fn routes_in_adk_python_form_are_followed() {
    let mut choose = blank().with_output("x");
    choose.actions.route = Some(json!(["urgent"]));
    let wf = Workflow::builder("wf")
        .node(Emits("pick", vec![choose]))
        .node(leaf("urgent"))
        .node(leaf("normal"))
        .edge(START, "pick")
        .route("pick", "urgent", "urgent")
        .default_route("pick", "normal")
        .build()
        .unwrap();
    let events = say(&runner(wf), "").await.unwrap();
    let ran: Vec<String> = events
        .iter()
        .map(Event::text)
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(ran, ["urgent"]);
}

fn blank() -> Event {
    Event::new(&Platform::system(), "", "")
}

#[tokio::test]
async fn graph_rules_are_enforced() {
    let one_node = |events: Vec<Event>| {
        Workflow::builder("wf")
            .node(Emits("n", events))
            .edge(START, "n")
            .build()
            .unwrap()
    };
    // Progress messages followed by one output are fine.
    let ok = one_node(vec![
        blank().with_content(Content::model("working")),
        blank().with_content(Content::model("still working")),
        blank().with_output(1),
    ]);
    let events = say(&runner(ok), "").await.unwrap();
    assert_eq!(output_of(&events, "n"), Some(json!(1)));
    assert!(events.iter().all(|e| e.author == "wf"));

    for (events, rule) in [
        (
            vec![blank().with_output(1), blank().with_output(2)],
            "more than one output",
        ),
        (
            vec![blank().with_route("a"), blank().with_route("b")],
            "more than one routing event",
        ),
    ] {
        match say(&runner(one_node(events)), "").await.unwrap_err() {
            Error::Node { node, source } => {
                assert_eq!(node, "n");
                assert!(source.to_string().contains(rule), "{source}");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    // Two terminal nodes with outputs make the workflow's result ambiguous.
    let wf = Workflow::builder("wf")
        .node(append("a", ""))
        .node(append("b", ""))
        .edge(START, "a")
        .edge(START, "b")
        .build()
        .unwrap();
    let err = say(&runner(wf), "").await.unwrap_err();
    assert!(matches!(err, Error::Workflow(ref m) if m.contains("more than one final output")));
}

fn ask(name: &'static str, id: Option<&'static str>) -> FnNode {
    FnNode::new(name, move |_, input| async move {
        let mut request = RequestInput::new(format!("Approve {input}?")).payload(input);
        if let Some(id) = id {
            request = request.id(id);
        }
        Ok(NodeOutput::request_input(request))
    })
}

fn answer(id: &str, response: Value) -> Content {
    let response = match response {
        Value::Object(o) => o,
        other => [("response".to_owned(), other)].into_iter().collect(),
    };
    Content::new(
        Role::User,
        [Part::function_response(
            FunctionResponse::new(adkit::graph::REQUEST_INPUT_FUNCTION, response).with_id(id),
        )],
    )
}

#[tokio::test]
async fn human_input_pauses_and_the_answer_is_handed_on() {
    let wf = Workflow::builder("wf")
        .node(ask("approve", Some("ok-1")))
        .node(map("apply", |v| json!(format!("applied: {v}"))))
        .edge(START, "approve")
        .edge("approve", "apply")
        .build()
        .unwrap();
    let runner = runner(wf);

    let events = say(&runner, "deploy").await.unwrap();
    let request = events
        .iter()
        .find(|e| !e.long_running_tool_ids.is_empty())
        .unwrap();
    let call = request.function_calls().next().unwrap();
    assert_eq!(call.name, "adk_request_input");
    assert_eq!(call.id.as_deref(), Some("ok-1"));
    assert_eq!(call.args["message"], "Approve \"deploy\"?");
    assert_eq!(call.args["payload"], "deploy");
    assert_eq!(call.args["interruptId"], "ok-1");
    assert!(output_of(&events, "apply").is_none());
    let saved = saved_state(&runner, "wf").await.unwrap();
    assert_eq!(saved["nodes"]["approve"]["status"], "waiting");

    let events = turn(&runner, answer("ok-1", json!("yes"))).await.unwrap();
    assert_eq!(output_of(&events, "apply"), Some(json!("applied: \"yes\"")));
    assert!(saved_state(&runner, "wf").await.is_none());

    // The finished workflow starts afresh on the next message.
    let events = say(&runner, "rollback").await.unwrap();
    assert!(events.iter().any(|e| !e.long_running_tool_ids.is_empty()));
}

#[tokio::test]
async fn a_text_reply_answers_the_only_open_request() {
    let wf = Workflow::builder("wf")
        .node(ask("name", None))
        .node(map("greet", |v| {
            json!(format!("hello {}", v.as_str().unwrap()))
        }))
        .edge(START, "name")
        .edge("name", "greet")
        .build()
        .unwrap();
    let runner = runner(wf);
    say(&runner, "start").await.unwrap();
    let events = say(&runner, "Ada").await.unwrap();
    assert_eq!(output_of(&events, "greet"), Some(json!("hello Ada")));
}

#[tokio::test]
async fn a_reply_that_answers_nothing_fails_and_keeps_the_pause() {
    let wf = Workflow::builder("wf")
        .node(ask("approve", Some("ok-1")))
        .node(map("apply", |v| v))
        .edge(START, "approve")
        .edge("approve", "apply")
        .build()
        .unwrap();
    let runner = runner(wf);
    say(&runner, "deploy").await.unwrap();

    let err = turn(&runner, answer("wrong-id", json!("yes")))
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::InvalidArgument(ref m) if m.contains("wrong-id")),
        "{err}"
    );
    assert!(saved_state(&runner, "wf").await.is_some());

    let events = turn(&runner, answer("ok-1", json!({"approved": true})))
        .await
        .unwrap();
    assert_eq!(output_of(&events, "apply"), Some(json!({"approved": true})));
}

#[tokio::test]
async fn rerun_on_resume_gives_the_node_its_answer() {
    let runs = Arc::new(AtomicUsize::new(0));
    let r = runs.clone();
    let gate = FnNode::new("gate", move |ctx: NodeContext, input| {
        let r = r.clone();
        async move {
            r.fetch_add(1, Ordering::SeqCst);
            Ok(match ctx.resumed_input("approval") {
                None => NodeOutput::request_input(RequestInput::new("Approve?").id("approval")),
                Some(answer) => {
                    let approved = answer == &json!("yes");
                    NodeOutput::value(input).route(if approved { "approved" } else { "rejected" })
                }
            })
        }
    })
    .rerun_on_resume(true);
    let wf = Workflow::builder("wf")
        .node(gate)
        .node(append("ship", " shipped"))
        .node(append("drop", " dropped"))
        .edge(START, "gate")
        .route("gate", "approved", "ship")
        .route("gate", "rejected", "drop")
        .build()
        .unwrap();
    let runner = runner(wf);

    say(&runner, "v2").await.unwrap();
    let events = say(&runner, "no").await.unwrap();
    assert_eq!(runs.load(Ordering::SeqCst), 2);
    // The rerun receives the same input as the first run.
    assert_eq!(output_of(&events, "drop"), Some(json!("v2 dropped")));
    assert!(saved_state(&runner, "wf").await.is_none());
}

#[tokio::test]
async fn parallel_requests_pause_together_and_resume_into_a_join() {
    let wf = Workflow::builder("wf")
        .node(ask("legal", Some("legal-ok")))
        .node(ask("security", Some("sec-ok")))
        .node(map("release", |v| v))
        .join("both")
        .edge(START, "legal")
        .edge(START, "security")
        .edge("legal", "both")
        .edge("security", "both")
        .edge("both", "release")
        .build()
        .unwrap();
    let runner = runner(wf);

    let events = say(&runner, "v3").await.unwrap();
    let asked: Vec<_> = events
        .iter()
        .flat_map(|e| e.long_running_tool_ids.iter().cloned())
        .collect();
    assert_eq!(asked.len(), 2);

    // A text reply is ambiguous with two open requests.
    assert!(matches!(say(&runner, "yes").await, Err(Error::Workflow(_))));

    // Answering one keeps the workflow paused.
    let events = turn(&runner, answer("legal-ok", json!("fine")))
        .await
        .unwrap();
    assert!(output_of(&events, "release").is_none());
    let saved = saved_state(&runner, "wf").await.unwrap();
    assert_eq!(saved["nodes"]["legal"]["status"], "completed");
    assert_eq!(saved["nodes"]["security"]["status"], "waiting");

    let events = turn(&runner, answer("sec-ok", json!("ok"))).await.unwrap();
    assert_eq!(
        output_of(&events, "release"),
        Some(json!({"legal": "fine", "security": "ok"}))
    );
    assert!(saved_state(&runner, "wf").await.is_none());
}

#[tokio::test]
async fn one_reply_can_answer_several_requests() {
    let wf = Workflow::builder("wf")
        .node(ask("a", Some("ia")))
        .node(ask("b", Some("ib")))
        .node(map("after", |v| v))
        .join("both")
        .edge(START, "a")
        .edge(START, "b")
        .edge("a", "both")
        .edge("b", "both")
        .edge("both", "after")
        .build()
        .unwrap();
    let runner = runner(wf);
    say(&runner, "").await.unwrap();
    let mut reply = answer("ia", json!(1));
    reply.parts.extend(answer("ib", json!(2)).parts);
    let events = turn(&runner, reply).await.unwrap();
    // The join runs once, with both answers.
    let afters: Vec<_> = outputs(&events)
        .into_iter()
        .filter(|(n, _)| n == "after")
        .collect();
    assert_eq!(afters, [("after".into(), json!({"a": 1, "b": 2}))]);
}

#[tokio::test]
async fn a_paused_workflow_survives_a_new_runner() {
    let build = || {
        Workflow::builder("wf")
            .node(ask("approve", Some("ok")))
            .node(map("apply", |v| v))
            .edge(START, "approve")
            .edge("approve", "apply")
            .build()
            .unwrap()
    };
    let service = Arc::new(InMemorySessionService::new());
    let first = Runner::builder("app", build())
        .shared_session_service(service.clone())
        .build()
        .unwrap();
    say(&first, "go").await.unwrap();
    drop(first);
    let second = Runner::builder("app", build())
        .shared_session_service(service)
        .build()
        .unwrap();
    let events = say(&second, "approved").await.unwrap();
    assert_eq!(output_of(&events, "apply"), Some(json!("approved")));
}

#[tokio::test]
async fn agent_nodes_run_a_single_turn_on_their_input() {
    let drafter_model = MockModel::new("m").reply_text("Draft: Rust is fast.");
    let editor_model = MockModel::new("m").reply_text("Rust is fast and safe.");
    let drafter = LlmAgent::builder("drafter")
        .model(drafter_model.clone())
        .instruction("Draft a sentence.")
        .build()
        .unwrap();
    let editor = LlmAgent::builder("editor")
        .model(editor_model.clone())
        .instruction("Improve the draft.")
        .build()
        .unwrap();
    let wf = Workflow::builder("wf")
        .agent(drafter)
        .node(map("strip", |v| {
            json!(v.as_str().unwrap().trim_start_matches("Draft: "))
        }))
        .agent(editor)
        .edge(START, "drafter")
        .chain(["drafter", "strip", "editor"])
        .build()
        .unwrap();
    let runner = runner(wf);
    let reply = runner.ask("u", "s", "Write about Rust").await.unwrap();
    assert_eq!(reply, "Rust is fast and safe.");

    // As in ADK's single_turn mode, each agent sees its node's input as the
    // user's message and nothing else from the session: the editor does not
    // see the user's request or the drafter's reply.
    let drafter_req = &drafter_model.requests()[0];
    assert_eq!(drafter_req.contents, [Content::user("Write about Rust")]);
    let editor_req = &editor_model.requests()[0];
    assert_eq!(editor_req.contents, [Content::user("Rust is fast.")]);

    let s = session(&runner).await;
    assert_eq!(
        output_of(&s.events, "drafter"),
        Some(json!("Draft: Rust is fast."))
    );
    assert_eq!(
        output_of(&s.events, "editor"),
        Some(json!("Rust is fast and safe."))
    );
    // The node input is not stored: the only user message is the real one.
    let authors: Vec<_> = s.events.iter().map(|e| e.author.as_str()).collect();
    assert_eq!(authors, ["user", "drafter", "wf", "wf", "editor", "wf"]);
}

#[tokio::test]
async fn an_agent_node_sees_its_own_tool_calls_within_the_turn() {
    let model = MockModel::new("m")
        .reply_function_call("lookup", json!({"q": "rust"}).as_object().unwrap().clone())
        .reply_text("Found it.");
    let lookup = FunctionTool::new(
        "lookup",
        "Looks something up.",
        |_: Value, _ctx: ToolContext| async move { Ok(json!({"hit": true})) },
    )
    .unwrap();
    let agent = LlmAgent::builder("finder")
        .model(model.clone())
        .tool(lookup)
        .build()
        .unwrap();
    let wf = Workflow::builder("wf")
        .node(append("prep", " please"))
        .agent(agent)
        .edge(START, "prep")
        .edge("prep", "finder")
        .build()
        .unwrap();
    say(&runner(wf), "find rust").await.unwrap();
    let second = &model.requests()[1];
    // Input, the agent's call, the tool's result: the activation's history.
    assert_eq!(second.contents.len(), 3);
    assert_eq!(second.contents[0], Content::user("find rust please"));
    assert!(second.contents[1].function_calls().next().is_some());
    assert!(second.contents[2].function_responses().next().is_some());
}

#[tokio::test]
async fn dropping_the_stream_cancels_running_nodes() {
    struct Flag(Arc<AtomicUsize>);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let dropped = Arc::new(AtomicUsize::new(0));
    let d = dropped.clone();
    let wf = Workflow::builder("wf")
        .node(FnNode::new("slow", move |_, _| {
            let flag = Flag(d.clone());
            async move {
                futures::future::pending::<()>().await;
                drop(flag);
                Ok(NodeOutput::new())
            }
        }))
        .edge(START, "slow")
        .build()
        .unwrap();
    let runner = runner(wf);
    let mut events = runner.run("u", "s", Content::user("go"));
    // Let the node start, then walk away from the turn.
    let poll = tokio::time::timeout(Duration::from_millis(50), events.next()).await;
    assert!(poll.is_err(), "the node never finishes");
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
    drop(events);
    assert_eq!(
        dropped.load(Ordering::SeqCst),
        1,
        "the node's future was dropped"
    );
}

#[tokio::test]
async fn a_failed_agent_node_can_be_retried() {
    let model = MockModel::new("m")
        .reply_error(Error::InvalidResponse("overloaded".into()))
        .reply_text("ok now");
    let agent = LlmAgent::builder("helper")
        .model(model.clone())
        .build()
        .unwrap();
    let wf = Workflow::builder("wf")
        .agent(agent)
        .edge(START, "helper")
        .retry("helper", quick_retry(2))
        .build()
        .unwrap();
    let events = say(&runner(wf), "hi").await.unwrap();
    assert_eq!(output_of(&events, "helper"), Some(json!("ok now")));
    assert_eq!(model.requests().len(), 2);
}
