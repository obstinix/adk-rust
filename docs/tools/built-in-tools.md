# Built-in tools

| Tool | The model calls | What it does |
|---|---|---|
| `ExitLoopTool::new()` | `exit_loop()` | Ends the enclosing [`LoopAgent`](../agents/workflow-agents.md#loop) by escalating. |
| `LoadArtifactsTool::new()` | `load_artifacts(artifact_names)` | Lists the session's [artifacts](../sessions/artifacts.md) in each request and loads the ones the model names. |
| `LoadMemoryTool::new()` | `load_memory(query)` | Searches the user's [memory](../sessions/memory.md). |
| `PreloadMemoryTool::new()` | (not called) | Searches memory with the user's message before every request and adds the results in front of it. |
| `AgentTool::new(agent)?` | the agent's name | Runs another agent; see [agent as a tool](../agents/multi-agent.md#agent-as-a-tool). |

An `LlmAgent` with sub-agents also gets `transfer_to_agent` automatically;
see [transfer](../agents/multi-agent.md#transfer).

## Ending a loop

`ExitLoopTool` lets a model decide that a `LoopAgent` is done. The instruction
has to say when to call it:

```rust
--8<-- "tests/snippets/tools.rs:exit-loop"
```

Calling it escalates and skips the model call that would comment on the result,
so the loop ends with the critic's call.

## Memory and artifacts

```rust
--8<-- "tests/snippets/tools.rs:preload"
```

These tools use the services of the runner:

| Tool | Needs on the runner | Without it |
|---|---|---|
| `LoadMemoryTool` | `.memory_service(...)` | the model receives an error |
| `PreloadMemoryTool` | `.memory_service(...)` | nothing is added |
| `LoadArtifactsTool` | `.artifact_service(...)` | no artifacts are listed to the model |

[Memory](../sessions/memory.md) and [Artifacts](../sessions/artifacts.md) show
them in a whole program.

## Not included

ADK's tools that call Google services, such as Google Search grounding,
Vertex AI Search and code execution, are not included. A provider's own tools
can be switched on through [`extra_body`](../models/index.md#generation-settings)
when its API takes them as request fields.
