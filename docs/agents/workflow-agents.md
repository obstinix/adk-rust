# Workflow agents

Workflow agents run other agents in a fixed pattern. The pattern is decided
by code; only the agents inside call models.

## Sequential

`SequentialAgent` runs its sub-agents in order within one turn. Each sees the
session as the previous ones left it: their messages in its history and their
state changes, such as `output_key` values, in its instruction.

```rust
--8<-- "tests/snippets/workflows.rs:sequential"
```

The writer's instruction becomes `Write one paragraph from these facts: ...`
with the researcher's reply filled in. The sequence stops early if a
sub-agent fails or ends the invocation.

## Parallel

`ParallelAgent` runs its sub-agents at the same time. Each runs on its own
[branch](../get-started/concepts.md#branch) (`search.flights`, `search.hotels`),
so they do not see each other's messages. Their events reach the runner as
they are produced, and their state changes all apply.

```rust
--8<-- "tests/snippets/workflows.rs:parallel"
```

If a sub-agent fails or escalates, the other branches are cancelled. When two
branches write the same state key, the later write wins.

## Loop

`LoopAgent` runs its sub-agents in order, again and again, until one of them
escalates, `max_iterations` passes, a sub-agent fails, or the invocation ends.
`ExitLoopTool` lets a model end the loop by calling `exit_loop`:

```rust
--8<-- "tests/snippets/workflows.rs:loop"
```

Always set `max_iterations`: a model that never calls `exit_loop` would
otherwise loop until `max_llm_calls` stops the turn.

## Waiting for the user

When a sub-agent stops for [approval or a long-running
tool](../tools/confirmation.md), a sequence or loop stops with it. The user's
answer continues from that sub-agent; the ones before it do not run again. In
a `ParallelAgent` the other branches finish first, and only the waiting one
continues. A loop counts its passes from the start again.

## Callbacks

Workflow agents accept `before_agent` and `after_agent` callbacks, with the
same meaning as on [LLM agents](callbacks.md).

## Workflow agents or graphs

Workflow agents cover fixed sequences, fan-out and loops of agents. When the
next step depends on a result (routes), steps must wait for several others
(joins), or a step is a question to a person, use a
[graph workflow](../graphs/index.md).
