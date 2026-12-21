# Runner

The `Runner`
runs an agent for your application: one call per user message.

```rust
--8<-- "tests/snippets/runtime.rs:runner"
```

| Builder method | Default |
|---|---|
| `session_service(s)` | `InMemorySessionService`: lost when the process ends |
| `artifact_service(s)`, `memory_service(s)` | none |
| `plugin(p)`, any number | none; see [Plugins](plugins.md) |
| `compaction(config)` | none; see [Compaction](../sessions/compaction.md) |
| `auto_create_session(bool)` | `true` |
| `busy_session(policy)` | `BusySession::Reject`; see [below](#one-turn-per-session-at-a-time) |
| `platform(p)` | system clock and random ids; see [below](#deterministic-runs) |

`build` fails if the application name is empty or two agents in the tree
share a name.

## Running a turn

| Method | Returns |
|---|---|
| `run(user, session, content)` | the stream of the turn's events |
| `run_with_config(user, session, content, config)` | the same, with a `RunConfig` |
| `ask(user, session, text)` | the text of the final reply |

A turn:

1. Loads the session, creating it if it does not exist (unless
   `auto_create_session(false)`).
2. Stores the user's message as an event.
3. Chooses the agent: the root agent, or the agent that last answered if it
   can still transfer back.
4. Runs it, storing each event and applying its state changes before asking
   the agent for the next one, and yields each event to you.

`ask` fails with `Error::ModelError` if the final reply is a model error
(such as a safety block) and with `Error::InvalidResponse` if no agent
answered.

Read the stream to its end. `after_run` plugins and compaction run after the
last event, and [dropping the stream](streaming.md#cancellation) cancels the
turn.

## RunConfig

| Setting | Default | Meaning |
|---|---|---|
| `streaming(mode)` | `StreamingMode::None` | `Sse` streams partial fragments; see [Streaming](streaming.md) |
| `max_llm_calls(n)` | 500 | model calls allowed in one invocation, across all agents |

```rust
--8<-- "tests/snippets/runtime.rs:run-config"
```

The limit guards against a model that keeps calling tools. Choose it well above
what a normal turn needs.

## Sharing a runner

A `Runner` is cheap to clone and safe to share between tasks. Turns for
different sessions run independently.

## One turn per session at a time

Two turns at once in one session would each miss what the other adds. The
runner and its clones prevent it:

| `.busy_session(...)` | A turn that starts while another is running |
|---|---|
| `BusySession::Reject` (default) | fails with `Error::SessionBusy`; its message is not stored |
| `BusySession::Wait` | starts when the turns before it have ended, in order |

A turn runs until its stream ends or is dropped, so drop a stream you have
stopped reading. Runners in other processes are [up to
you](deployment.md#several-processes).

## Deterministic runs

`Runner::builder(...).platform(platform)` replaces the clock and id
generator, for example with `ManualClock` and `SequentialIds` in tests, so
event logs are identical between runs.

## Related

- [Architecture](../get-started/architecture.md#one-turn-step-by-step): the
  same turn in more detail.
- [Events and messages](../sessions/events.md): reading the stream.
- [Errors](../reference/errors.md#handling-them): what to do when a turn fails.
- [`runner`](../reference/api/runner.md) in the API reference.
