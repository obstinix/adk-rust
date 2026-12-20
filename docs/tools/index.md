# Tools

Tools are functions an [LLM agent](../agents/llm-agents.md) lets the model
call. The model sees each tool's name, description and argument schema;
when it asks for a call, the agent runs the tool and sends the result back
in the next request.

| Tool | Use | Page |
|---|---|---|
| `FunctionTool` | Your async Rust function, with a schema derived from its argument type | [Function tools](function-tools.md) |
| `McpToolset` | The tools of an MCP server | [MCP tools](mcp.md) |
| `AgentTool` | Another agent, called like a function | [Multi-agent systems](../agents/multi-agent.md#agent-as-a-tool) |
| `ExitLoopTool`, `LoadArtifactsTool`, `LoadMemoryTool`, `PreloadMemoryTool` | Control and storage helpers | [Built-in tools](built-in-tools.md) |
| your type implementing `Tool` or `Toolset` | Full control of the declaration and the call | [below](#writing-a-tool-by-hand) |

## How a tool call runs

1. The model answers with one or more function calls.
2. For each call, `before_tool` [callbacks and plugins](../agents/callbacks.md)
   run; they may change the arguments or answer instead of the tool.
3. The tool runs. Calls from one response run concurrently.
4. `after_tool` callbacks may change the result.
5. All results go back to the model in one message, and the model is called
   again.

## Errors

A tool that returns `Err` does not fail the turn. The error's text is sent
to the model as `{"error": "..."}`, so it can recover, for example by
retrying with other arguments or explaining the problem to the user.
Arguments that do not match a `FunctionTool`'s type are reported the same
way, without running the function.

A result that is not a JSON object is wrapped as `{"result": value}`, as ADK
does.

## Tool names

Names are 1 to 64 characters from `a-z`, `A-Z`, `0-9`, `_` and `-`, starting
with a letter or `_`. Give the tools of one agent distinct names: the model
addresses them by name.

## Writing a tool by hand

Implement [`Tool`](https://obstinix.github.io/adk-rust/api/adkit/tool/trait.Tool.html)
when the schema is not derived from a Rust type, for example when it is
loaded from a file. Implement [`Toolset`](https://obstinix.github.io/adk-rust/api/adkit/tool/trait.Toolset.html)
for a group of tools that is decided per request; `McpToolset` is one.

## Not supported yet

Long-running tools (a call whose result arrives in a later turn) and tool
confirmation (a person approving a call before it runs) are not implemented.
A [graph workflow's human input](../graphs/human-input.md) covers approval
steps that belong to a process.
