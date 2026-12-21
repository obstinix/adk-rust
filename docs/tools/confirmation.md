# Approval and long-running tools

Some calls should not run just because a model asked for them, and some take
longer than a turn. In both cases the turn ends, the open call stays in the
session, and a later message from the user picks it up. Nothing waits in
memory, so the answer may arrive a week later, in another process.

## Ask before a tool runs

```rust
--8<-- "tests/snippets/tools.rs:confirm-tool"
```

`require_confirmation()` asks every time. `require_confirmation_if` looks at
the arguments first; arguments that do not parse are asked about too.

When the model makes such a call, the tool does not run. The turn ends with an
event that carries the question:

```rust
--8<-- "tests/snippets/tools.rs:confirm-run"
```

| The user | What happens |
|---|---|
| approves | The tool runs with the arguments the model gave, and the agent continues. |
| rejects | The tool never runs. The model reads `This tool call is rejected.` and answers. |
| says something else | The call stays open. The model sees the message and that the call still needs approval. |
| answers twice | The second answer does nothing. |

The answer only says yes or no: the call that runs is the one stored in the
session, so nothing in the user's message can change its name or arguments.
Check in your application who may approve; adkit does not know your users.

`Runner::ask` returns text, so it fails with `Error::InputRequired` when the
agent stops to ask. To show open questions again, for example after a restart,
load the session and call `Session::confirmation_requests()`.

### One rule for all of an agent's tools

`confirm_tools` covers tools you did not write, such as those of an
[MCP server](mcp.md):

```rust
--8<-- "tests/snippets/tools.rs:confirm-agent"
```

### Ask from inside a tool

When the question depends on work the tool does first, such as a price lookup,
call `ctx.request_confirmation(...)` in the tool and return. After the user
approves, the tool runs again and `ctx.tool_confirmation()` holds the answer
with its payload:

```rust
--8<-- "tests/snippets/tools.rs:confirm-inside"
```

## Work that outlives the turn

A long-running tool starts a job and returns at once: a first status, or
`null` when there is nothing to say yet. The model is told not to call it
again while it waits.

```rust
--8<-- "tests/snippets/tools.rs:long-running"
```

When the job is done, send its result as a function response with the id of
the call:

```rust
--8<-- "tests/snippets/tools.rs:long-running-done"
```

The agent that made the call continues, whichever agent spoke last. Until
then the user can keep talking to it; the model sees the call as pending.

## In workflows

A `SequentialAgent` or `LoopAgent` stops at the sub-agent that waits, and
continues from it after the answer: earlier steps do not run again. A
`ParallelAgent` lets its other branches finish and continues only the one that
waits. An agent in a [graph](../graphs/human-input.md) pauses the graph.

An agent used through `AgentTool` cannot ask, because its session ends with
the call. Make it a sub-agent instead.
