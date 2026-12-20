# Graph workflows

A graph workflow describes a process as **nodes** connected by **edges**,
the model of ADK 2.0's graph-based workflows. Code decides the structure;
models do the work inside the nodes that need them.

Use a graph when the next step depends on a result, when steps run in
parallel and meet again, when a step may fail and be retried, or when the
process waits for a person. For a fixed sequence or a simple loop of agents,
[workflow agents](../agents/workflow-agents.md) are simpler.

## A first graph

```rust
--8<-- "tests/snippets/graphs.rs:triage"
```

Sent "Total outage in eu-west", the workflow replies "Paging the on-call
engineer."; sent "Typo on the pricing page", it replies "Ticket filed.".

## How it runs

- A run starts at the implicit `START` node, with the user's message text as
  its output.
- When a node finishes, its **output** becomes the input of the nodes its
  edges lead to. Which edges are followed is decided by [routing](routing.md).
- Nodes that become ready at the same time run concurrently, each on its own
  branch. A node never runs twice at once: a second activation waits.
- Every event a node yields is stored before the scheduler continues, so a
  node sees the state changes of the nodes before it.
- The run ends when no node is running or waiting to run.

A `Workflow` is an [`Agent`](../agents/index.md), so it runs under a
`Runner`, can be a sub-agent, and stores its events in the session like any
other agent.

## Nodes

| Node | Use |
|---|---|
| `FnNode` | An async function: input in, `NodeOutput` out. |
| `AgentNode` (or `.agent(a)` on the builder) | Runs an agent; its output is the agent's final reply. |
| a join (`.join(name)`) | Waits for all its predecessors; see [fan-out and joins](fan-out-and-joins.md). |
| your type implementing `Node` | Anything that yields events. |

A `NodeOutput` carries the node's output value, its route choices, an
optional message for the conversation, state changes, or a
[request for input](human-input.md).

## Agents as nodes

An agent node runs its agent in a **single turn**, as in ADK: the agent's
model request holds the node's input as the user's message and what the
agent did in this activation, not the whole session history. The input is
not stored as a user message.

```rust
--8<-- "tests/snippets/graphs.rs:agent-node"
```

The editor's model sees exactly one message: the drafter's reply.

## Rules the workflow enforces

`build()` checks the graph: node names are unique identifiers, edges name
existing nodes, at least one edge leaves `START`, every node is reachable,
and a node has at most one default edge.

At run time, a node may produce **one** output and **one** routing event per
activation, and a run may end with at most one terminal node producing an
output. Breaking these rules fails the run with `Error::Workflow`.

## In this section

- [Routing](routing.md): routed, default and plain edges, loops.
- [Fan-out and joins](fan-out-and-joins.md): concurrency and merging.
- [Retries and timeouts](retries-and-timeouts.md).
- [Human input](human-input.md): pausing, resuming and persistence.
