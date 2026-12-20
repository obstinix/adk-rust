# Multi-agent systems

Two ways let a model involve other agents, as in ADK:

- **Transfer:** the model hands the conversation to another agent, which
  answers the user directly and keeps the conversation for later turns.
- **Agent as a tool:** the model calls another agent like a function and
  uses its answer.

## Transfer

An `LlmAgent` with sub-agents gets a `transfer_to_agent` tool. Its
description lists the agents it can transfer to, with their descriptions,
so write those descriptions for the model.

```rust
--8<-- "tests/snippets/agents.rs:transfer"
```

When the coordinator calls `transfer_to_agent("billing")`, the billing agent
takes over the rest of the turn and answers. On the next message the runner
sends the turn straight to billing, as long as billing (and its ancestors)
can transfer back; otherwise to the root agent.

Which agents a model may transfer to follows ADK:

- its sub-agents, always;
- its parent, unless `disallow_transfer_to_parent(true)`;
- its peers (the parent's other sub-agents), unless
  `disallow_transfer_to_peers(true)`. Parent and peers are only offered when
  the parent is an LLM agent.

A transfer to a name outside that set is reported to the model as an error.

## Agent as a tool

`AgentTool` wraps an agent as a tool. The model calls it with a request; the
agent runs in a temporary session seeded with the caller's state, and its
final reply becomes the tool's result.

```rust
--8<-- "tests/snippets/agents.rs:agent-tool"
```

State changes made inside the called agent are copied back to the caller's
session. Use `skip_summarization(true)` when the agent's answer should be
the caller's final reply without another model call.

## Transfer or tool

| | Transfer | Agent as a tool |
|---|---|---|
| Who answers the user | the target agent | the calling agent |
| Conversation afterwards | stays with the target | stays with the caller |
| History the other agent sees | the whole session | only the request |
| Good for | routing to specialists | delegating a subtask |

Remote agents served over [A2A](../integrations/a2a.md) work in both roles.
