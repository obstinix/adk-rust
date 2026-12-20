# Routing

When a node finishes, the workflow decides which of its outgoing edges to
follow. The rules are ADK's:

| Edge | Builder | Followed when |
|---|---|---|
| plain | `.edge(from, to)` | always |
| routed | `.route(from, value, to)` | the node chose route `value` |
| default | `.default_route(from, to)` | no routed edge of the node matched |

A plain edge does not count as a match, so a node with a plain edge and a
default edge follows both. If every edge is routed and none matches, that
path of the workflow simply stops; this is a decision, not an error.

## Choosing routes

A node chooses routes with `NodeOutput::route`. Route values may be strings,
numbers or booleans; they are compared as text, so `.route(from, true, to)`
matches `.route("true")`:

```rust
--8<-- "tests/snippets/graphs.rs:triage"
```

A node may choose several routes; every matching edge is followed and those
targets run concurrently.

## Loops

Edges may point backwards. A loop ends when the node stops choosing the
route that leads back:

```rust
let count = FnNode::new("count", |ctx: NodeContext, _input| async move {
    let n = ctx.state("n").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
    Ok(NodeOutput::value(n).state("n", n).route(if n < 3 { "again" } else { "done" }))
});
let workflow = Workflow::builder("counter")
    .node(count)
    .node(finish)
    .edge(START, "count")
    .route("count", "again", "count")
    .route("count", "done", "finish")
    .build()?;
```

## Stored route choices

The event that carries a node's route choice records it in both forms ADK
uses: `routes` (ADK Go) and `actions.route` (ADK Python). adkit reads either,
so route choices recorded by ADK Python are followed too.
