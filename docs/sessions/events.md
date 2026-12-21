# Events and messages

An **event** is one thing that happened in a session. Everything an agent does
reaches your application, the session and the other agents as events, so this
page is the reference for reading a turn and for writing agents and nodes.

## The events of a turn

A question that needs one tool call produces this history:

| # | `author` | Carries | Yielded to the caller |
|---|---|---|---|
| 1 | `user` | the message | no; the caller sent it |
| 2 | `assistant` | the model's function call | yes |
| 3 | `assistant` | the tool's function response | yes |
| 4 | `assistant` | the final text | yes |

All four are stored, and share one `invocation_id`. This function turns them
into a readable trace:

```rust
--8<-- "tests/snippets/events.rs:describe"
```

```text
assistant calls get_weather
assistant got a result from get_weather
assistant answers: It is 4 °C.
```

## What an event holds

| Field | Meaning |
|---|---|
| `id`, `timestamp` | unique id and time, from the runner's `Platform` |
| `invocation_id` | the turn it belongs to |
| `author` | `"user"` or the agent that produced it |
| `branch` | the [branch](../get-started/concepts.md#branch) it ran on, for concurrent agents |
| `content` | the message: text, files, function calls and responses |
| `partial` | a [streaming](../runtime/streaming.md) fragment; passed to the caller, never stored |
| `actions` | what the event changes or asks for; see [below](#actions) |
| `finish_reason`, `usage_metadata`, `model_version` | what the model reported |
| `error_code`, `error_message` | the model answered with an error, such as a safety block |
| `long_running_tool_ids` | calls that wait for an answer: an [approval](../tools/confirmation.md), a [long-running tool](../tools/confirmation.md#work-that-outlives-the-turn), a [graph's question](../graphs/human-input.md) |
| `output`, `routes`, `node_info` | a [graph node's](../graphs/index.md) output and route choice |
| `custom_metadata` | JSON of your own |

## Is this the answer?

`event.is_final_response()` is `true` when an agent has nothing left to do for
this turn. An event is final when it

- has no function calls or responses, is not a fragment, and does not end in a
  code execution result, or
- reports a model error, or
- waits for a long-running call, or skips summarization.

With several agents in one turn, each may produce a final response: a
`SequentialAgent` with three LLM agents yields three. `Runner::ask` returns
the last one.

## Actions

`event.actions` is an `EventActions`, the only way anything changes:

| Field | Effect when the event is stored or seen |
|---|---|
| `state_delta` | the session service writes these keys to [state](state.md) |
| `artifact_delta` | records which [artifact](artifacts.md) versions this event saved |
| `transfer_to_agent` | the named agent [takes over](../agents/multi-agent.md#transfer) |
| `escalate` | the enclosing [loop](../agents/workflow-agents.md#loop) stops |
| `skip_summarization` | the model is not called again to comment on a tool's result |
| `requested_tool_confirmations` | tool calls that wait for [approval](../tools/confirmation.md) |
| `compaction` | this event is a [summary](compaction.md) of earlier ones |
| `route` | a graph node's route, in ADK Python's form |

Tools and callbacks reach the pending actions with `ctx.actions(|a| ...)`, and
state with `ctx.set_state(key, value)`.

## Content and parts

A message is a `Content`: a role (`User` or `Model`) and a list of `Part`s.

```rust
--8<-- "tests/snippets/events.rs:content"
```

`Content::user(text)` and `Content::model(text)` are the short forms. To read a
message, use `text()`, `function_calls()` and `function_responses()`, or match
the parts:

```rust
--8<-- "tests/snippets/events.rs:parts"
```

| `PartData` | Holds |
|---|---|
| `Text` | text; a model's reasoning when `part.thought` is set, which `text()` leaves out |
| `InlineData` | bytes with a media type |
| `FileData` | the URI of a file the provider can read |
| `FunctionCall`, `FunctionResponse` | a call and its result, matched by `id` |
| `ExecutableCode`, `CodeExecutionResult` | code a provider ran, and its output |

Which media types work depends on the [model](../models/index.md): each client
rejects what its API cannot take.

## Creating events

An agent makes events from its context, which fills in the author, turn and
branch:

```rust
--8<-- "tests/snippets/events.rs:emit"
```

`Event::new(&platform, invocation_id, author)` is for code outside a turn, such
as importing old conversations.

## JSON

Events serialize to ADK's JSON, which is also what the SQL session service
stores. An event like the one above, without its metadata:

```json
{
  "id": "event-1",
  "invocationId": "e-1",
  "author": "packer",
  "timestamp": 1767225600.0,
  "content": { "role": "model", "parts": [{ "text": "Packed." }] },
  "actions": { "stateDelta": { "status": "packed" }, "artifactDelta": {} }
}
```

ADK Python reads events written by adkit, and the other way round; CI tests
both.

## Related

- [Sessions](index.md): storing events and reading them back.
- [Custom agents](../agents/custom-agents.md): the rules for producing them.
- [`session`](../reference/api/session.md) and
  [`types`](../reference/api/types.md) in the API reference.
