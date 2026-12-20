# Agents

An agent turns a user's message into events. Every agent implements the
[`Agent`](https://obstinix.github.io/adk-rust/api/adkit/agent/trait.Agent.html)
trait, so agents of every kind compose: a workflow runs LLM agents, an LLM
agent hands off to a remote agent, a graph node runs a workflow.

| Agent | What it does | Page |
|---|---|---|
| `LlmAgent` | Calls a model with instructions and tools until it can answer | [LLM agents](llm-agents.md) |
| `SequentialAgent` | Runs sub-agents one after another | [Workflow agents](workflow-agents.md) |
| `ParallelAgent` | Runs sub-agents at the same time, each on its own branch | [Workflow agents](workflow-agents.md) |
| `LoopAgent` | Repeats sub-agents until one escalates or a limit is reached | [Workflow agents](workflow-agents.md) |
| `graph::Workflow` | Runs nodes connected by routed edges | [Graph workflows](../graphs/index.md) |
| `a2a::RemoteA2aAgent` | Forwards the conversation to an agent served over A2A | [A2A](../integrations/a2a.md) |
| `FnAgent`, your own type | Anything you write | [Custom agents](custom-agents.md) |

## Choosing

- **One model with tools** covers most single-purpose agents: start with an
  [`LlmAgent`](llm-agents.md).
- **A fixed order of steps** is a [workflow agent](workflow-agents.md); the
  order is decided by code, not by a model.
- **Specialists behind a coordinator** is a [multi-agent system](multi-agent.md):
  the model decides who answers.
- **A process with branches, joins, retries or approvals** is a
  [graph workflow](../graphs/index.md).

## Callbacks

Agents, model calls and tool calls each have before and after hooks that can
inspect, change or replace what happens. See [Callbacks](callbacks.md), and
[Plugins](../runtime/plugins.md) for hooks that apply to every agent.
