# Key concepts

adkit uses ADK's vocabulary. This page explains the parts that every other
page builds on.

<figure class="diagram" markdown>
![The runner runs the agent, stores each event in the session service and streams it back to the application; the agent calls models and tools; plugins hook into every step.](../assets/architecture.svg)
<figcaption>One turn. The order matters: an event is stored before the agent continues.</figcaption>
</figure>

## Agent

An agent is anything that implements the `Agent`
trait: it has a name and, given an invocation context, returns a stream of
events. adkit provides:

- [`LlmAgent`](../agents/llm-agents.md): a model with instructions and tools.
- [Workflow agents](../agents/workflow-agents.md): `SequentialAgent`,
  `ParallelAgent` and `LoopAgent` run other agents in a fixed pattern.
- [`graph::Workflow`](../graphs/index.md): an agent made of nodes and edges.
- [`RemoteA2aAgent`](../integrations/a2a.md): an agent served elsewhere.
- Your own, with [`FnAgent` or the trait](../agents/custom-agents.md).

Agents form a tree: an agent's sub-agents are the agents it can run or hand
the conversation to. Names must be unique within the tree.

## Runner and invocation

The [`Runner`](../runtime/index.md) runs one **invocation**, also called a
turn, per user message:

1. Load the session, or create it.
2. Store the user's message as an event.
3. Run the agent and, for each event it yields, store it (applying its state
   changes) and pass it to the caller **before** asking the agent for the next
   one. The next step therefore always sees the state the previous one left.
4. Stop when the agent's stream ends.

## Event

An [`Event`](../sessions/events.md) records one thing that happened:
the user's message, a model response, a tool call and its result, or a
control signal (a transfer, an escalation, a state change). Events carry
their author, the invocation they belong to, and **actions**: the state
changes, artifact versions and control signals they cause.

Agents never write to the session directly. Every change travels inside an
event, which is why a session's history is also a complete log of how its
state came to be.

## Session and state

A session is one conversation: its events and its state, a key-value map.
State keys are scoped by prefix:

| Prefix | Shared by | Stored |
|---|---|---|
| `app:` | every user and session of the application | yes |
| `user:` | every session of one user | yes |
| none | this session only | yes |
| `temp:` | this invocation only | no |

[State](../sessions/state.md) shows how to read and write it from
instructions, tools and callbacks.

## Context

Agents, tools and callbacks receive a context:

- `InvocationContext`: the session, the current agent, the run settings.
- `CallbackContext` (also `ToolContext`): adds state changes and artifact
  operations that are recorded on the next event.

## Branch

When agents run concurrently (in a `ParallelAgent`, or graph nodes that fan
out), each runs on its own branch, such as `trip.flights`. An LLM agent sees
only the history of its own branch and its ancestors, so concurrent agents do
not read each other's intermediate messages.

## Streams and cancellation

Everything that runs is a stream of events. Dropping the stream returned by
the runner cancels the turn, including running tools, model calls and graph
nodes. See [Streaming and cancellation](../runtime/streaming.md).

## Next

- [Architecture](architecture.md): the modules, and a turn step by step.
- [LLM agents](../agents/llm-agents.md): the agent most programs start with.
- [Events and messages](../sessions/events.md): reading what a turn did.
