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
3. If the tool [needs approval](confirmation.md), the turn ends here and the
   call waits for the user's answer.
4. The tool runs. Calls from one response run concurrently.
5. `after_tool` callbacks may change the result.
6. All results go back to the model in one message, and the model is called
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

Implement `Tool` when the schema does not come from a Rust type, for example
when its choices are known only at run time:

```rust
--8<-- "tests/snippets/tools.rs:tool-trait"
```

`run` gets the arguments as JSON and has to check them itself; a `FunctionTool`
does that from its argument type. Other methods have defaults:

| Method | Override it to |
|---|---|
| `is_long_running` | start work that [ends after the turn](confirmation.md#work-that-outlives-the-turn) |
| `requires_confirmation` | [ask the user](confirmation.md) before some calls |
| `process_request` | add instructions or context to each model request |
| `is_declared` | hide a tool from the model that only adjusts requests |

## Choosing tools per request

A `Toolset` is asked for its tools before every model call, so it can offer
different ones as state changes. `McpToolset` is one.

```rust
--8<-- "tests/snippets/tools.rs:toolset"
```

Add it with `.toolset(...)`. Leaving a tool out is a convenience for the model,
not a permission check: verify permissions inside the tool as well.

## Designing tools

- **Describe when to use it,** not only what it does. The model chooses by the
  name and description.
- **Return what the model needs** to continue, as a small JSON object. Save
  large results as [artifacts](../sessions/artifacts.md) and return their name.
- **Return errors as `Err`** with a message that says what to do differently.
- **Make repeats harmless.** A model may call a tool twice; use an id from the
  arguments, or `ctx.function_call_id()`, to recognize the same request.
- **Set a `timeout`** on tools that wait for other systems.
