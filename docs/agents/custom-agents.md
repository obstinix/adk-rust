# Custom agents

When no built-in agent fits, write your own: logic that decides which agent
runs next, a step that calls a service, a deterministic transformation. A
custom agent is an ordinary `Agent`, so it works in workflows, as a sub-agent
and as a graph node.

## With a closure

`FnAgent` turns a function that returns an event stream into an agent:

```rust
--8<-- "tests/snippets/agents.rs:fn-agent"
```

## With the trait

Implement `Agent` for a type. `run` returns a stream of events;
`async_stream::try_stream!` is a convenient way to write one:

```rust
--8<-- "tests/snippets/agents.rs:agent-trait"
```

## Choosing between agents

An agent that runs others lists them in `sub_agents`, and hands on a context
made for the chosen one:

```rust
--8<-- "tests/snippets/agents.rs:router"
```

The user's plan decides, so a model is neither asked nor able to change it.

## Rules for events

- Create events with `ctx.new_event()`: it fills in the invocation id, the
  author (the agent's name) and the branch.
- Change state with `.with_state(key, value)` on an event, not anywhere else:
  the runner applies it when it stores the event.
- The runner stores each event before polling your stream again, so code
  after a `yield` sees the state that event set.
- To run another agent, call `sub.run(ctx.with_agent(sub.clone()))` and yield
  its events.
- Return `Err` to fail the turn; dropping your stream cancels your work.

## Related

- [Key concepts](../get-started/concepts.md): events, state, branches.
- [Graph workflows](../graphs/index.md), whose `Node` trait is a lighter
  alternative for steps inside a process.
