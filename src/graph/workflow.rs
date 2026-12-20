//! [`Workflow`] and its builder: graph construction and validation.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_stream::try_stream;
use futures::StreamExt;

use super::scheduler::{Run, RunState};
use super::{AgentNode, Node, RetryPolicy, START};
use crate::agent::{Agent, EventStream, InvocationContext, validate_agent_name};
use crate::{Error, Result};

/// When an edge is followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// Always.
    Always,
    /// When the source node chose this route value.
    Value(String),
    /// When no routed edge of the source node matched.
    Default,
}

#[derive(Clone, Debug)]
pub(crate) struct EdgeSpec {
    pub(crate) to: usize,
    pub(crate) route: Route,
}

/// A node of a built graph.
pub(crate) struct NodeSpec {
    pub(crate) name: String,
    /// `None` for a join.
    pub(crate) node: Option<Arc<dyn Node>>,
    pub(crate) out: Vec<EdgeSpec>,
    /// Indices of the nodes with an edge into this one, without duplicates.
    pub(crate) preds: Vec<usize>,
    pub(crate) retry: Option<RetryPolicy>,
    pub(crate) timeout: Option<Duration>,
    pub(crate) rerun_on_resume: bool,
}

/// A validated graph.
pub(crate) struct Graph {
    pub(crate) name: String,
    pub(crate) nodes: Vec<NodeSpec>,
    pub(crate) start: Vec<EdgeSpec>,
    pub(crate) max_concurrency: usize,
}

impl Graph {
    pub(crate) fn is_terminal(&self, i: usize) -> bool {
        self.nodes[i].out.is_empty()
    }
}

/// A graph workflow agent; see the [module documentation](super).
///
/// Build one with [`Workflow::builder`]. Nested workflows are not supported
/// as nodes; run another agent with [`AgentNode`] instead.
pub struct Workflow {
    description: String,
    graph: Arc<Graph>,
}

impl fmt::Debug for Workflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Workflow")
            .field("name", &self.graph.name)
            .field(
                "nodes",
                &self
                    .graph
                    .nodes
                    .iter()
                    .map(|n| n.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl Workflow {
    /// Starts building a workflow agent named `name`.
    pub fn builder(name: impl Into<String>) -> WorkflowBuilder {
        WorkflowBuilder {
            name: name.into(),
            description: String::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            retries: Vec::new(),
            timeouts: Vec::new(),
            reruns: Vec::new(),
            max_concurrency: 0,
        }
    }

    /// The session state key under which a paused run on `branch` is saved.
    fn state_key(&self, branch: Option<&str>) -> String {
        format!(
            "_adkit_workflow:{}/{}",
            branch.unwrap_or_default(),
            self.graph.name
        )
    }
}

impl Agent for Workflow {
    fn name(&self) -> &str {
        &self.graph.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn run(&self, ctx: InvocationContext) -> EventStream {
        let graph = self.graph.clone();
        let key = self.state_key(ctx.branch());
        Box::pin(try_stream! {
            let saved = ctx.state(&key).filter(|v| !v.is_null());
            let mut run = Run::new(graph, ctx.clone(), key);
            match saved {
                None => {
                    let input = ctx
                        .user_content()
                        .map(|c| serde_json::Value::String(c.text()))
                        .unwrap_or_default();
                    run.start(input);
                }
                Some(saved) => {
                    let state: RunState = serde_json::from_value(saved)?;
                    let reply = ctx.user_content().cloned().unwrap_or_default();
                    run.resume(state, &reply)?;
                }
            }
            let mut events = run.into_stream();
            while let Some(event) = events.next().await {
                yield event?;
            }
        })
    }
}

/// Builder for [`Workflow`]. Nodes and edges may be added in any order;
/// everything is checked by [`build`](Self::build).
#[must_use = "call build() to create the workflow"]
pub struct WorkflowBuilder {
    name: String,
    description: String,
    nodes: Vec<(String, Option<Arc<dyn Node>>)>,
    edges: Vec<(String, String, Route)>,
    retries: Vec<(String, RetryPolicy)>,
    timeouts: Vec<(String, Duration)>,
    reruns: Vec<String>,
    max_concurrency: usize,
}

impl fmt::Debug for WorkflowBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkflowBuilder")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl WorkflowBuilder {
    /// Describes the workflow agent.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Adds a node.
    pub fn node(self, node: impl Node) -> Self {
        self.shared_node(Arc::new(node))
    }

    /// Adds a node that is already shared.
    pub fn shared_node(mut self, node: Arc<dyn Node>) -> Self {
        self.nodes.push((node.name().to_owned(), Some(node)));
        self
    }

    /// Adds a node that runs `agent`; shorthand for
    /// `node(AgentNode::new(agent))`.
    pub fn agent(self, agent: impl Agent) -> Self {
        self.node(AgentNode::new(agent))
    }

    /// Adds a join node named `name`: it runs once every node with an edge
    /// into it has completed, and outputs their outputs as a JSON object
    /// keyed by node name (`null` for a node that produced none).
    pub fn join(mut self, name: impl Into<String>) -> Self {
        self.nodes.push((name.into(), None));
        self
    }

    /// Adds an edge that is always followed when `from` completes. `from`
    /// may be [`START`].
    pub fn edge(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.edges.push((from.into(), to.into(), Route::Always));
        self
    }

    /// Adds edges `nodes[0] → nodes[1] → …`.
    pub fn chain<I, S>(mut self, nodes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let names: Vec<String> = nodes.into_iter().map(Into::into).collect();
        for pair in names.windows(2) {
            self = self.edge(pair[0].clone(), pair[1].clone());
        }
        self
    }

    /// Adds an edge that is followed when `from` chooses the route `value`.
    pub fn route(
        mut self,
        from: impl Into<String>,
        value: impl ToString,
        to: impl Into<String>,
    ) -> Self {
        self.edges
            .push((from.into(), to.into(), Route::Value(value.to_string())));
        self
    }

    /// Adds an edge that is followed when none of `from`'s routed edges
    /// matched. A node may have one.
    pub fn default_route(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.edges.push((from.into(), to.into(), Route::Default));
        self
    }

    /// Reruns node `node` when it fails, as `policy` allows.
    pub fn retry(mut self, node: impl Into<String>, policy: RetryPolicy) -> Self {
        self.retries.push((node.into(), policy));
        self
    }

    /// Fails an activation of node `node` that runs longer than `timeout`,
    /// with [`Error::Timeout`]. Combine with [`retry`](Self::retry) to try
    /// again.
    pub fn timeout(mut self, node: impl Into<String>, timeout: Duration) -> Self {
        self.timeouts.push((node.into(), timeout));
        self
    }

    /// Reruns node `node` when the user answers its request for input,
    /// instead of handing the answer on as its output.
    pub fn rerun_on_resume(mut self, node: impl Into<String>) -> Self {
        self.reruns.push(node.into());
        self
    }

    /// Runs at most `n` nodes at the same time (0, the default, for no
    /// limit). Others wait their turn, in the order they became ready.
    pub fn max_concurrency(mut self, n: usize) -> Self {
        self.max_concurrency = n;
        self
    }

    /// Checks the graph and builds the workflow.
    ///
    /// Fails with [`Error::InvalidArgument`] when the workflow or a node has
    /// an invalid or duplicate name, an edge or setting names an unknown
    /// node, no edge leaves [`START`], an edge from `START` has a route value
    /// (`START` chooses none), a node has two default edges, a join has no
    /// incoming edge or one from `START`, or a node cannot be reached from
    /// `START`.
    pub fn build(self) -> Result<Workflow> {
        let invalid = |msg: String| Err(Error::InvalidArgument(msg));
        validate_agent_name(&self.name)?;

        let mut index = HashMap::new();
        let mut nodes = Vec::with_capacity(self.nodes.len());
        for (name, node) in self.nodes {
            validate_agent_name(&name)
                .map_err(|_| Error::InvalidArgument(format!("invalid node name {name:?}")))?;
            if name == START {
                return invalid(format!("node name {START:?} is reserved"));
            }
            if index.insert(name.clone(), nodes.len()).is_some() {
                return invalid(format!("node name {name:?} is used more than once"));
            }
            let rerun_on_resume = node.as_ref().is_some_and(|n| n.rerun_on_resume());
            nodes.push(NodeSpec {
                name,
                node,
                out: Vec::new(),
                preds: Vec::new(),
                retry: None,
                timeout: None,
                rerun_on_resume,
            });
        }
        let lookup = |name: &str, what: &str| -> Result<usize> {
            index.get(name).copied().ok_or_else(|| {
                Error::InvalidArgument(format!("{what} names unknown node {name:?}"))
            })
        };

        let mut start = Vec::new();
        for (from, to, route) in self.edges {
            let to = lookup(&to, "an edge")?;
            let edge = EdgeSpec { to, route };
            if from == START {
                if matches!(edge.route, Route::Value(_)) {
                    return invalid(format!(
                        "the edge from {START:?} to {:?} has a route value; {START:?} chooses no route",
                        nodes[to].name
                    ));
                }
                if nodes[to].node.is_none() {
                    return invalid(format!(
                        "join {:?} cannot have an edge from {START:?}",
                        nodes[to].name
                    ));
                }
                start.push(edge);
                continue;
            }
            let from = lookup(&from, "an edge")?;
            if edge.route == Route::Default
                && nodes[from].out.iter().any(|e| e.route == Route::Default)
            {
                return invalid(format!(
                    "node {:?} has more than one default edge",
                    nodes[from].name
                ));
            }
            if !nodes[to].preds.contains(&from) {
                nodes[to].preds.push(from);
            }
            nodes[from].out.push(edge);
        }
        if start.is_empty() {
            return invalid(format!("no edge leaves {START:?}"));
        }
        for (name, policy) in self.retries {
            let i = lookup(&name, "a retry policy")?;
            nodes[i].retry = Some(policy);
        }
        for (name, timeout) in self.timeouts {
            let i = lookup(&name, "a timeout")?;
            nodes[i].timeout = Some(timeout);
        }
        for name in self.reruns {
            let i = lookup(&name, "rerun_on_resume")?;
            nodes[i].rerun_on_resume = true;
        }
        for node in &nodes {
            if node.node.is_none() && node.preds.is_empty() {
                return invalid(format!("join {:?} has no incoming edge", node.name));
            }
        }

        // Every node must be reachable from START.
        let mut seen = HashSet::new();
        let mut queue: VecDeque<usize> = start.iter().map(|e| e.to).collect();
        while let Some(i) = queue.pop_front() {
            if seen.insert(i) {
                queue.extend(nodes[i].out.iter().map(|e| e.to));
            }
        }
        if let Some(lost) = nodes.iter().enumerate().find(|(i, _)| !seen.contains(i)) {
            return invalid(format!(
                "node {:?} cannot be reached from {START:?}",
                lost.1.name
            ));
        }

        Ok(Workflow {
            description: self.description,
            graph: Arc::new(Graph {
                name: self.name,
                nodes,
                start,
                max_concurrency: self.max_concurrency,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{FnNode, NodeOutput};

    fn noop(name: &str) -> FnNode {
        FnNode::new(name, |_, _| async { Ok(NodeOutput::new()) })
    }

    fn err(b: WorkflowBuilder) -> String {
        match b.build() {
            Err(Error::InvalidArgument(m)) => m,
            other => panic!("expected InvalidArgument, got {other:?}"),
        }
    }

    #[test]
    fn valid_graph_builds() {
        let wf = Workflow::builder("wf")
            .node(noop("a"))
            .node(noop("b"))
            .node(noop("c"))
            .join("both")
            .edge(START, "a")
            .route("a", "x", "b")
            .default_route("a", "c")
            .edge("b", "both")
            .edge("c", "both")
            .edge("both", "a")
            .retry("a", RetryPolicy::new())
            .build()
            .unwrap();
        assert_eq!(wf.name(), "wf");
        assert!(!wf.graph.is_terminal(0));
        assert_eq!(wf.graph.nodes[3].preds, [1, 2]);
    }

    #[test]
    fn invalid_graphs_are_rejected() {
        let base = || Workflow::builder("wf").node(noop("a")).edge(START, "a");
        assert!(err(base().node(noop("a"))).contains("more than once"));
        assert!(err(base().node(noop("START")).edge("a", "START")).contains("reserved"));
        assert!(err(base().node(noop("bad.name"))).contains("invalid node name"));
        assert!(err(base().edge("a", "nowhere")).contains("unknown node"));
        assert!(err(base().retry("ghost", RetryPolicy::new())).contains("unknown node"));
        assert!(err(Workflow::builder("wf").node(noop("a"))).contains("no edge leaves"));
        assert!(
            err(Workflow::builder("wf")
                .node(noop("a"))
                .route(START, "x", "a"))
            .contains("chooses no route")
        );
        assert!(
            err(base()
                .node(noop("b"))
                .node(noop("c"))
                .default_route("a", "b")
                .default_route("a", "c"))
            .contains("more than one default edge")
        );
        assert!(err(base().join("j").edge(START, "j")).contains("join"));
        assert!(err(base().node(noop("island"))).contains("cannot be reached"));
        assert!(err(base().join("j")).contains("no incoming edge"));
        assert!(
            Workflow::builder("bad name")
                .node(noop("a"))
                .edge(START, "a")
                .build()
                .is_err()
        );
    }
}
