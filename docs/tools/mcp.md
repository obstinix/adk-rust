# MCP tools

<div class="requires" markdown><span>Feature `mcp`</span><span>Rust 1.88</span></div>

[Model Context Protocol](https://modelcontextprotocol.io) servers provide
tools over a standard protocol. `McpToolset` connects to one server, through
the official `rmcp` SDK, and offers its tools to an agent.

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["mcp"] }
```

## A local server over stdio

```rust
--8<-- "tests/snippets/mcp.rs:stdio"
```

## A remote server over HTTP

Streamable HTTP, the protocol's current HTTP transport:

```rust
--8<-- "tests/snippets/mcp.rs:http"
```

## Behavior

- The toolset connects on first use and lists the server's tools before each
  model call, as ADK does, so tools the server adds or removes take effect on
  the next call.
- If the connection fails, the next use connects again.
- `tool_filter` limits the tools offered to the model; `tool_name_prefix`
  avoids name clashes between servers.
- A tool result marked as an error by the server reaches the model as an
  error, like a [function tool](index.md#errors)'s.

## Security

A stdio server is a program that runs with your privileges: run only servers
you trust. It receives a small set of environment variables (`PATH`, `HOME`
and similar), not your whole environment; pass what it needs with
`StdioServer::env`, or `inherit_env` for a variable of yours.

Tool descriptions and results come from the server and reach the model
unchanged. A server you do not control can put instructions in them.

## Not supported yet

MCP resources, prompts, sampling, elicitation, OAuth sign-in for HTTP servers
and progress notifications.
