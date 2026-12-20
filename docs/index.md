---
title: adkit, the Agent Development Kit for Rust
hide:
  - navigation
  - toc
---

# adkit

<p class="home-lead">The architecture of Google's Agent Development Kit (ADK), implemented in Rust. Build LLM agents with tools, multi-agent systems and graph workflows that pause for a person, with sessions, state and events that behave as they do in ADK.</p>

<div class="home-actions" markdown>
[Get started](get-started/quickstart.md){ .md-button .md-button--primary }
[Read the concepts](get-started/concepts.md){ .md-button }
[API reference](https://obstinix.github.io/adk-rust/api/adkit/){ .md-button }
</div>

ADK is Google's open-source framework for building agents, with official SDKs for Python, Go, Java, Kotlin and TypeScript. adkit brings the same model to Rust as one crate: the same agents, runner, events and state scopes, and the same JSON for events, sessions and eval sets, checked against ADK Python in CI. It is an independent community project, not an official ADK SDK.

<div class="home-columns" markdown>
<div markdown>

## Install

```sh
cargo add adkit
cargo add tokio --features macros,rt-multi-thread
```

Gemini is included by default. Everything else is a Cargo feature you
turn on when you need it, such as `openai`, `mcp` or `sqlite`. The core
builds on Rust 1.85; [Cargo features](reference/cargo-features.md) lists
what each feature adds and needs.

</div>
<div markdown>

## Where to start

1. [Quickstart](get-started/quickstart.md): an agent with a tool, run and
   tested in ten minutes.
2. [Key concepts](get-started/concepts.md): agents, the runner, events and
   state.
3. [LLM agents](agents/llm-agents.md) and [function tools](tools/function-tools.md).
4. [Graph workflows](graphs/index.md) for processes with routes, retries and
   approvals.

</div>
</div>

## How a turn runs

<figure class="diagram" markdown>
![Your application sends a message to the Runner, which runs the agent. The agent calls models and tools and yields events; the Runner stores each event and its state changes before the agent continues, and streams the events back.](assets/architecture.svg)
<figcaption>The runner stores every event, and the state it changes, before the agent takes its next step, so each step sees what the last one did. Plugins hook into every step. <a href="get-started/concepts/">Key concepts</a> explains each part.</figcaption>
</figure>

## A first agent

```rust
--8<-- "tests/snippets/quickstart.rs:first-agent"
```

The [quickstart](get-started/quickstart.md) runs this agent, shows the events
of a turn, and tests it without an API key.

## What you can build

| You want to | Use | Guide |
|---|---|---|
| Answer with a model and call your functions | `LlmAgent`, `FunctionTool` | [LLM agents](agents/llm-agents.md), [function tools](tools/function-tools.md) |
| Run steps in order, at once, or until done | `SequentialAgent`, `ParallelAgent`, `LoopAgent` | [Workflow agents](agents/workflow-agents.md) |
| Let a coordinator hand off to specialists | sub-agents, `AgentTool` | [Multi-agent systems](agents/multi-agent.md) |
| Model a process with routes, joins and approvals | `graph::Workflow` | [Graph workflows](graphs/index.md) |
| Use Gemini, OpenAI-compatible APIs or Claude | `Gemini`, `OpenAi`, `Claude` | [Models](models/index.md) |
| Keep conversations across restarts | `SqlSessionService` | [Persistent sessions](sessions/persistence.md) |
| Use tools from MCP servers | `McpToolset` | [MCP tools](tools/mcp.md) |
| Talk to agents in other languages | `A2aServer`, `RemoteA2aAgent` | [A2A](integrations/a2a.md) |
| Trace and evaluate agents | spans and OTLP, `AgentEvaluator` | [Observability](runtime/observability.md), [evaluation](testing/evaluation.md) |
| Test without calling a model | `MockModel` | [Testing](testing/index.md) |

## How adkit relates to ADK

- **Same architecture.** Agents yield events; the runner persists them;
  state changes travel inside events. ADK's documentation for these concepts
  applies to adkit.
- **Rust-shaped API.** Builders instead of keyword arguments, async streams
  instead of generators, Cargo features instead of optional packages.
- **Checked, not assumed.** Event fixtures written by ADK Python are read by
  adkit, adkit's sessions and eval sets are loaded by ADK Python's own models,
  and A2A is tested against ADK Python in both directions.

Every place adkit differs from the official SDKs, and every ADK feature it
does not have yet, is listed under [ADK compatibility](reference/compatibility.md).
