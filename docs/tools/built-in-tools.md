# Built-in tools

| Tool | The model calls | What it does |
|---|---|---|
| `ExitLoopTool::new()` | `exit_loop()` | Ends the enclosing [`LoopAgent`](../agents/workflow-agents.md#loop) by escalating. |
| `LoadArtifactsTool::new()` | `load_artifacts(artifact_names)` | Lists the session's [artifacts](../sessions/artifacts.md) in each request and loads the ones the model names. |
| `LoadMemoryTool::new()` | `load_memory(query)` | Searches the user's [memory](../sessions/memory.md). |
| `PreloadMemoryTool::new()` | (not called) | Searches memory with the user's message before every request and adds the results to the system instruction. |
| `AgentTool::new(agent)?` | the agent's name | Runs another agent; see [agent as a tool](../agents/multi-agent.md#agent-as-a-tool). |

An `LlmAgent` with sub-agents also gets `transfer_to_agent` automatically;
see [transfer](../agents/multi-agent.md#transfer).

ADK's tools that call Google services, such as Google Search grounding,
Vertex AI Search and code execution, are not included.
