# Fan-out and joins

## Fan-out

When a node leads to several nodes, they run concurrently. Each runs on its
own branch named after it (for example `quote.flights`), so an LLM agent on
one branch does not see the others' messages. All their events are stored as
they are produced.

`.max_concurrency(n)` on the builder limits how many nodes run at once; the
others wait their turn in the order they became ready.

## Joins

A join waits until **every** node with an edge into it has completed, then
passes on their outputs as one JSON object keyed by node name:

```rust
--8<-- "tests/snippets/graphs.rs:join"
```

The `total` node receives `{"flights": {"price": 420}, "hotel": {"price": 310}}`
and replies "Total: 730 EUR".

- A predecessor that completed without an output contributes `null`.
- The join runs on the common branch of its predecessors.
- If a predecessor's path stops (no route matched), the join never runs.

## Joining agents

Agents as nodes fan out the same way. A join after them receives each agent's
final text, and an agent after the join gets that object as JSON in its user
message. For agents without further graph logic, a
[`ParallelAgent`](../agents/workflow-agents.md) inside a sequence is shorter.

## Failures

When a node fails, after any [retries](retries-and-timeouts.md), the run
fails with `Error::Node` and the nodes still running are cancelled.
