//! The engine behind [`Workflow`](super::Workflow): runs node activations
//! concurrently inside one event stream, follows edges, and saves and restores
//! a paused run.
//!
//! Nodes are not spawned: every running activation is a stream in one
//! [`SelectAll`], so dropping the workflow's stream cancels them all, and the
//! runner persists each event before the stream is polled again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use async_stream::{stream, try_stream};
use futures::future::{Either, select};
use futures::stream::{BoxStream, SelectAll};
use futures::{StreamExt, stream as fstream};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::workflow::{Graph, Route};
use super::{Node, NodeContext, START};
use crate::agent::{EventStream, InvocationContext, OpenCalls};
use crate::session::{Event, NodeInfo};
use crate::types::Content;
use crate::{Error, Result};

/// Where an activation is in its life. Failed activations are not recorded:
/// a failure ends the run without saving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    /// Waiting for a concurrency slot or a retry.
    #[default]
    Pending,
    Running,
    Completed,
    /// Paused on open requests for input.
    Waiting,
}

/// What the run knows about one node: its latest activation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeState {
    pub(crate) status: Status,
    #[serde(default)]
    pub(crate) input: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) output: Option<Value>,
    #[serde(default)]
    pub(crate) triggered_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) branch: Option<String>,
    /// Open request ids.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) interrupts: BTreeSet<String>,
    /// Answers received so far, by request id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) resumed_inputs: BTreeMap<String, Value>,
    /// Failed attempts of the current activation.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) failed_attempts: u32,
    /// Index of the first session event of the current activation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) history_start: Option<usize>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The saved form of a run, keyed by node name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct RunState {
    #[serde(default)]
    pub(crate) nodes: BTreeMap<String, NodeState>,
}

/// A request to run a node.
#[derive(Clone, Debug)]
struct Activation {
    node: usize,
    input: Value,
    triggered_by: String,
    branch: Option<String>,
    resumed: BTreeMap<String, Value>,
}

/// An activation that is running or waiting to be retried.
struct Live {
    activation: Activation,
    output: Option<Value>,
    routes: Option<Vec<String>>,
    interrupts: OpenCalls,
    /// A broken rule, reported when the activation ends.
    broken: Option<String>,
    retrying: bool,
}

enum Msg {
    Event(usize, Box<Event>),
    Done(usize, Result<()>),
    Retry(usize),
}

/// One run (or resumed run) of a workflow.
pub(crate) struct Run {
    graph: Arc<Graph>,
    ctx: InvocationContext,
    state_key: String,
    resumed: bool,
    state: RunState,
    active: SelectAll<BoxStream<'static, Msg>>,
    live: HashMap<usize, Live>,
    running: usize,
    queued: VecDeque<Activation>,
    deferred: HashMap<usize, VecDeque<Activation>>,
}

impl Run {
    pub(crate) fn new(graph: Arc<Graph>, ctx: InvocationContext, state_key: String) -> Self {
        Run {
            graph,
            ctx,
            state_key,
            resumed: false,
            state: RunState::default(),
            active: SelectAll::new(),
            live: HashMap::new(),
            running: 0,
            queued: VecDeque::new(),
            deferred: HashMap::new(),
        }
    }

    /// Starts a fresh run with `input` as `START`'s output.
    pub(crate) fn start(&mut self, input: Value) {
        let branch = self.ctx.branch().map(str::to_owned);
        self.follow_edges(None, &input, &[], &branch, &mut HashSet::new());
    }

    /// Restores a paused run and applies the answers in `reply`.
    pub(crate) fn resume(&mut self, state: RunState, reply: &Content) -> Result<()> {
        self.state = state;
        self.resumed = true;
        let open: BTreeSet<String> = self
            .state
            .nodes
            .values()
            .filter(|n| n.status == Status::Waiting)
            .flat_map(|n| n.interrupts.iter().cloned())
            .collect();

        let mut answers = BTreeMap::new();
        for response in reply.function_responses() {
            if let Some(id) = response.id.as_ref().filter(|id| open.contains(*id)) {
                answers.insert(id.clone(), unwrap_response(&response.response));
            }
        }
        let text = reply.text();
        if answers.is_empty()
            && open.len() == 1
            && reply.function_responses().next().is_none()
            && !text.is_empty()
        {
            answers.insert(
                open.iter().next().cloned().unwrap_or_default(),
                Value::String(text),
            );
        }
        if answers.is_empty() {
            return Err(Error::Workflow(format!(
                "workflow {:?} is waiting for input on request(s) {:?}; the reply answers none of them",
                self.graph.name, open
            )));
        }

        let mut reruns = Vec::new();
        let mut handoffs = Vec::new();
        for (i, spec) in self.graph.nodes.iter().enumerate() {
            let Some(ns) = self.state.nodes.get_mut(&spec.name) else {
                continue;
            };
            if ns.status != Status::Waiting {
                continue;
            }
            for id in &ns.interrupts {
                if let Some(answer) = answers.get(id) {
                    ns.resumed_inputs.insert(id.clone(), answer.clone());
                }
            }
            if !ns
                .interrupts
                .iter()
                .all(|id| ns.resumed_inputs.contains_key(id))
            {
                continue;
            }
            if spec.rerun_on_resume {
                ns.status = Status::Pending;
                reruns.push(Activation {
                    node: i,
                    input: ns.input.clone(),
                    triggered_by: ns.triggered_by.clone(),
                    branch: ns.branch.clone(),
                    resumed: ns.resumed_inputs.clone(),
                });
            } else {
                let answers = std::mem::take(&mut ns.resumed_inputs);
                let output = if answers.len() == 1 {
                    answers.into_values().next().unwrap_or_default()
                } else {
                    Value::Object(answers.into_iter().collect())
                };
                ns.status = Status::Completed;
                ns.output = Some(output);
                ns.interrupts.clear();
                handoffs.push(i);
            }
        }
        for activation in reruns {
            self.schedule(activation);
        }
        // Every answered node is complete before any successor is looked at,
        // so a join fed by several of them sees them all.
        let mut joins = HashSet::new();
        for i in handoffs {
            let ns = &self.state.nodes[&self.graph.nodes[i].name];
            let (output, branch) = (ns.output.clone().unwrap_or_default(), ns.branch.clone());
            self.follow_edges(Some(i), &output, &[], &branch, &mut joins);
        }
        Ok(())
    }

    /// The run's events, ending with a state event when the run pauses or
    /// a paused run finishes.
    pub(crate) fn into_stream(mut self) -> EventStream {
        Box::pin(try_stream! {
            while let Some(msg) = self.active.next().await {
                match msg {
                    Msg::Event(i, event) => {
                        if let Some(event) = self.on_event(i, *event) {
                            yield event;
                        }
                    }
                    Msg::Done(i, result) => self.on_done(i, result)?,
                    Msg::Retry(i) => self.on_retry(i),
                }
                if self.ctx.is_ended() {
                    break;
                }
            }
            if !self.ctx.is_ended() {
                if let Some(event) = self.finish()? {
                    yield event;
                }
            }
        })
    }

    fn name_of(&self, i: usize) -> &str {
        &self.graph.nodes[i].name
    }

    fn node_state(&mut self, i: usize) -> &mut NodeState {
        let name = self.graph.nodes[i].name.clone();
        self.state.nodes.entry(name).or_default()
    }

    /// Runs `activation` now, or later if the node is busy.
    fn schedule(&mut self, activation: Activation) {
        let i = activation.node;
        let busy = self.live.contains_key(&i)
            || self.queued.iter().any(|a| a.node == i)
            || self.deferred.get(&i).is_some_and(|d| !d.is_empty());
        if busy {
            self.deferred.entry(i).or_default().push_back(activation);
        } else {
            self.dispatch(activation);
        }
    }

    /// Starts `activation`, or queues it when the concurrency limit is
    /// reached.
    fn dispatch(&mut self, activation: Activation) {
        let limit = self.graph.max_concurrency;
        if limit > 0 && self.running >= limit {
            let ns = self.node_state(activation.node);
            ns.status = Status::Pending;
            ns.input = activation.input.clone();
            self.queued.push_back(activation);
        } else {
            self.launch(activation);
        }
    }

    fn launch(&mut self, activation: Activation) {
        let i = activation.node;
        let graph = self.graph.clone();
        let spec = &graph.nodes[i];
        let Some(node) = spec.node.clone() else {
            // A join completes at once with its input.
            let ns = self.node_state(i);
            ns.status = Status::Completed;
            ns.output = Some(activation.input.clone());
            ns.input = activation.input.clone();
            ns.triggered_by = activation.triggered_by;
            ns.branch = activation.branch.clone();
            self.follow_edges(
                Some(i),
                &activation.input,
                &[],
                &activation.branch,
                &mut HashSet::new(),
            );
            return;
        };
        let timeout = spec.timeout;
        let name: Arc<str> = Arc::from(spec.name.as_str());
        let events_now = self.ctx.with_session(|s| s.events.len());
        let ns = self.node_state(i);
        ns.status = Status::Running;
        ns.input = activation.input.clone();
        ns.triggered_by.clone_from(&activation.triggered_by);
        ns.branch.clone_from(&activation.branch);
        let attempt = ns.failed_attempts + 1;
        // A rerun after a pause continues the paused activation's history.
        let history_start = match ns.history_start {
            Some(start) if !activation.resumed.is_empty() => start,
            _ => events_now,
        };
        ns.history_start = Some(history_start);

        let invocation = match &activation.branch {
            Some(b) => self.ctx.with_branch(b.clone()),
            None => self.ctx.clone(),
        };
        let ctx = NodeContext {
            invocation,
            workflow: Arc::from(self.graph.name.as_str()),
            node: name,
            triggered_by: Arc::from(activation.triggered_by.as_str()),
            attempt,
            resumed: Arc::new(activation.resumed.clone()),
            history_start,
        };
        let platform = self.ctx.platform().clone();
        let events = node_stream(i, node, ctx, activation.input.clone(), timeout, platform);
        self.active.push(events);
        self.running += 1;
        self.live.insert(
            i,
            Live {
                activation,
                output: None,
                routes: None,
                interrupts: OpenCalls::default(),
                broken: None,
                retrying: false,
            },
        );
    }

    /// Records what `event` says about its node and fills in its author,
    /// branch and node info.
    fn on_event(&mut self, i: usize, mut event: Event) -> Option<Event> {
        let workflow = self.graph.name.clone();
        let path = format!("{workflow}/{}", self.name_of(i));
        let live = self.live.get_mut(&i)?;
        if event.author.is_empty() {
            event.author = workflow;
        }
        if event.branch.is_none() {
            event.branch.clone_from(&live.activation.branch);
        }
        if event.node_info.is_none() {
            event.node_info = Some(NodeInfo::new(path));
        }
        if !event.partial {
            if let Some(output) = &event.output {
                if live.output.is_some() {
                    live.broken
                        .get_or_insert_with(|| "produced more than one output".into());
                } else {
                    live.output = Some(output.clone());
                }
            }
            let routes = event.route_values();
            if !routes.is_empty() {
                // Record the choice in both runtimes' forms: ADK Go reads
                // `routes`, ADK Python `actions.route`.
                if event.routes.is_empty() {
                    event.routes.clone_from(&routes);
                }
                if event.actions.route.is_none() {
                    event.actions.route = Some(Value::Array(
                        routes.iter().cloned().map(Value::String).collect(),
                    ));
                }
                if live.routes.is_some() {
                    live.broken
                        .get_or_insert_with(|| "produced more than one routing event".into());
                } else {
                    live.routes = Some(routes);
                }
            }
            live.interrupts.observe(&event);
        }
        Some(event)
    }

    fn on_done(&mut self, i: usize, result: Result<()>) -> Result<()> {
        let Some(live) = self.live.remove(&i) else {
            return Ok(());
        };
        self.running -= 1;
        let name = self.name_of(i).to_owned();
        if let Some(rule) = live.broken {
            return Err(Error::Node {
                node: name,
                source: Box::new(Error::Workflow(format!("node {rule}"))),
            });
        }
        if let Err(error) = result {
            let failed = self.node_state(i).failed_attempts + 1;
            let retry = self.graph.nodes[i]
                .retry
                .as_ref()
                .filter(|p| p.should_retry(&error, failed, |e| !matches!(e, Error::Workflow(_))))
                .map(|p| p.delay(failed));
            let Some(delay) = retry else {
                return Err(Error::Node {
                    node: name,
                    source: Box::new(error),
                });
            };
            tracing::warn!(node = %name, attempt = failed, error = %error, ?delay, "workflow node failed; retrying");
            let ns = self.node_state(i);
            ns.failed_attempts = failed;
            ns.status = Status::Pending;
            let sleep = self.ctx.platform().sleep(delay);
            self.active
                .push(Box::pin(fstream::once(sleep).map(move |()| Msg::Retry(i))));
            self.live.insert(
                i,
                Live {
                    retrying: true,
                    ..live
                },
            );
            self.dispatch_queued();
            return Ok(());
        }

        let branch = live.activation.branch.clone();
        if !live.interrupts.is_empty() {
            let ns = self.node_state(i);
            ns.status = Status::Waiting;
            ns.interrupts = live.interrupts.into_ids();
            ns.failed_attempts = 0;
        } else {
            let ns = self.node_state(i);
            ns.status = Status::Completed;
            ns.output.clone_from(&live.output);
            ns.interrupts.clear();
            ns.resumed_inputs.clear();
            ns.failed_attempts = 0;
            let output = live.output.unwrap_or_default();
            let routes = live.routes.unwrap_or_default();
            self.follow_edges(Some(i), &output, &routes, &branch, &mut HashSet::new());
        }
        self.release_deferred(i);
        self.dispatch_queued();
        Ok(())
    }

    fn on_retry(&mut self, i: usize) {
        if let Some(live) = self.live.remove(&i) {
            if live.retrying {
                self.dispatch(live.activation);
            }
        }
    }

    fn release_deferred(&mut self, i: usize) {
        if self.live.contains_key(&i) {
            return;
        }
        if let Some(next) = self.deferred.get_mut(&i).and_then(VecDeque::pop_front) {
            self.dispatch(next);
        }
    }

    fn dispatch_queued(&mut self) {
        let limit = self.graph.max_concurrency;
        while limit == 0 || self.running < limit {
            let Some(next) = self.queued.pop_front() else {
                break;
            };
            self.launch(next);
        }
    }

    /// Schedules the nodes that `from` (or `START`) leads to after producing
    /// `output` with `routes`. `joins` holds joins already scheduled by this
    /// round of completions, so each runs once.
    fn follow_edges(
        &mut self,
        from: Option<usize>,
        output: &Value,
        routes: &[String],
        branch: &Option<String>,
        joins: &mut HashSet<usize>,
    ) {
        let graph = self.graph.clone();
        let edges = match from {
            Some(i) => &graph.nodes[i].out,
            None => &graph.start,
        };
        let mut targets: Vec<usize> = Vec::new();
        let mut matched = false;
        let mut default = None;
        for edge in edges {
            match &edge.route {
                Route::Always => {
                    if !targets.contains(&edge.to) {
                        targets.push(edge.to);
                    }
                }
                Route::Value(v) if routes.contains(v) => {
                    matched = true;
                    if !targets.contains(&edge.to) {
                        targets.push(edge.to);
                    }
                }
                Route::Value(_) => {}
                Route::Default => default = Some(edge.to),
            }
        }
        if let Some(d) = default.filter(|d| !matched && !targets.contains(d)) {
            targets.push(d);
        }
        let fan_out = targets.len() > 1;
        let triggered_by = from
            .map_or(START, |i| graph.nodes[i].name.as_str())
            .to_owned();
        for to in targets {
            let spec = &graph.nodes[to];
            if spec.node.is_none() {
                if joins.contains(&to) {
                    continue;
                }
                if let Some((input, branch)) = self.join_ready(to) {
                    joins.insert(to);
                    self.schedule(Activation {
                        node: to,
                        input,
                        triggered_by: triggered_by.clone(),
                        branch,
                        resumed: BTreeMap::new(),
                    });
                }
                continue;
            }
            let branch = if fan_out {
                Some(match branch {
                    Some(b) => format!("{b}.{}", spec.name),
                    None => format!("{}.{}", graph.name, spec.name),
                })
            } else {
                branch.clone()
            };
            self.schedule(Activation {
                node: to,
                input: output.clone(),
                triggered_by: triggered_by.clone(),
                branch,
                resumed: BTreeMap::new(),
            });
        }
    }

    /// The input and branch of join `j` if all its predecessors have
    /// completed.
    fn join_ready(&self, j: usize) -> Option<(Value, Option<String>)> {
        let mut outputs = serde_json::Map::new();
        let mut branches = Vec::new();
        for &p in &self.graph.nodes[j].preds {
            let name = self.name_of(p);
            let ns = self.state.nodes.get(name)?;
            if ns.status != Status::Completed {
                return None;
            }
            outputs.insert(name.to_owned(), ns.output.clone().unwrap_or_default());
            branches.push(ns.branch.clone());
        }
        Some((Value::Object(outputs), common_branch(&branches)))
    }

    /// Checks the finished run and returns the event that saves (or clears)
    /// its progress, if one is needed.
    fn finish(&mut self) -> Result<Option<Event>> {
        let waiting = self
            .state
            .nodes
            .values()
            .any(|n| n.status == Status::Waiting);
        if !waiting {
            let producers: Vec<&str> = (0..self.graph.nodes.len())
                .filter(|&i| self.graph.is_terminal(i))
                .map(|i| self.name_of(i))
                .filter(|name| {
                    self.state
                        .nodes
                        .get(*name)
                        .is_some_and(|n| n.status == Status::Completed && n.output.is_some())
                })
                .collect();
            if producers.len() > 1 {
                return Err(Error::Workflow(format!(
                    "workflow {:?} has more than one final output, from nodes {producers:?}",
                    self.graph.name
                )));
            }
        }
        let value = if waiting {
            serde_json::to_value(&self.state)?
        } else if self.resumed {
            Value::Null
        } else {
            return Ok(None);
        };
        Ok(Some(
            self.ctx
                .new_event()
                .with_state(self.state_key.clone(), value),
        ))
    }
}

/// The events of one activation, ending with `Done`.
fn node_stream(
    i: usize,
    node: Arc<dyn Node>,
    ctx: NodeContext,
    input: Value,
    timeout: Option<Duration>,
    platform: crate::platform::Platform,
) -> BoxStream<'static, Msg> {
    Box::pin(stream! {
        let mut events = node.run(ctx, input);
        let mut deadline = timeout.map(|d| (d, platform.sleep(d)));
        loop {
            let next = match deadline.as_mut() {
                None => events.next().await,
                Some((limit, sleep)) => match select(events.next(), sleep.as_mut()).await {
                    Either::Left((next, _)) => next,
                    Either::Right(_) => {
                        yield Msg::Done(i, Err(Error::Timeout(*limit)));
                        return;
                    }
                },
            };
            match next {
                Some(Ok(event)) => yield Msg::Event(i, Box::new(event)),
                Some(Err(e)) => {
                    yield Msg::Done(i, Err(e));
                    return;
                }
                None => break,
            }
        }
        yield Msg::Done(i, Ok(()));
    })
}

/// The longest common dot-separated prefix of `branches` (`None` if any is
/// `None` or they share nothing).
fn common_branch(branches: &[Option<String>]) -> Option<String> {
    let mut iter = branches.iter();
    let first: Vec<&str> = iter.next()?.as_deref()?.split('.').collect();
    let mut len = first.len();
    for b in iter {
        let parts: Vec<&str> = b.as_deref()?.split('.').collect();
        len = len.min(first.iter().zip(&parts).take_while(|(a, b)| a == b).count());
    }
    (len > 0).then(|| first[..len].join("."))
}

/// The answer in a function response: the value of a lone `response` or
/// `result` key, or the whole object.
fn unwrap_response(response: &crate::types::JsonObject) -> Value {
    match response.get("response").or_else(|| response.get("result")) {
        Some(v) if response.len() == 1 => v.clone(),
        _ => Value::Object(response.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn common_branch_prefix() {
        let b = |s: &str| Some(s.to_owned());
        assert_eq!(common_branch(&[b("w.a"), b("w.b")]), b("w"));
        assert_eq!(common_branch(&[b("w.a.x"), b("w.a.y")]), b("w.a"));
        assert_eq!(common_branch(&[b("w.a"), b("w.a")]), b("w.a"));
        assert_eq!(common_branch(&[b("x.a"), b("y.b")]), None);
        assert_eq!(common_branch(&[b("w.a"), None]), None);
        assert_eq!(common_branch(&[]), None);
    }

    #[test]
    fn responses_are_unwrapped() {
        let obj = |v: Value| v.as_object().unwrap().clone();
        assert_eq!(
            unwrap_response(&obj(json!({"response": "yes"}))),
            json!("yes")
        );
        assert_eq!(unwrap_response(&obj(json!({"result": 3}))), json!(3));
        assert_eq!(
            unwrap_response(&obj(json!({"approved": true, "note": "ok"}))),
            json!({"approved": true, "note": "ok"})
        );
    }

    #[test]
    fn run_state_round_trips() {
        let mut state = RunState::default();
        state.nodes.insert(
            "ask".into(),
            NodeState {
                status: Status::Waiting,
                input: json!("hi"),
                triggered_by: START.into(),
                branch: Some("wf.ask".into()),
                interrupts: ["i1".to_owned()].into(),
                ..NodeState::default()
            },
        );
        let value = serde_json::to_value(&state).unwrap();
        assert_eq!(value["nodes"]["ask"]["status"], "waiting");
        assert_eq!(value["nodes"]["ask"]["triggeredBy"], "START");
        assert_eq!(serde_json::from_value::<RunState>(value).unwrap(), state);
    }
}
