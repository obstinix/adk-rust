# Runner

The [`Runner`](https://obstinix.github.io/adk-rust/api/adkit/runner/struct.Runner.html)
runs an agent for your application: one call per user message.

```rust
let runner = Runner::builder("support_app", agent)
    .session_service(sessions)        // default: InMemorySessionService
    .artifact_service(artifacts)      // optional
    .memory_service(memory)           // optional
    .plugin(audit_log)                // optional, any number
    .compaction(compaction)           // optional
    .build()?;
```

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

## RunConfig

| Setting | Default | Meaning |
|---|---|---|
| `streaming(mode)` | `StreamingMode::None` | `Sse` streams partial fragments; see [Streaming](streaming.md) |
| `max_llm_calls(n)` | 500 | model calls allowed in one invocation, across all agents |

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
