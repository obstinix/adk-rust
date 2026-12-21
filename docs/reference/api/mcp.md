---
title: adkit::mcp
description: "Tools from Model Context Protocol servers, through the official rmcp SDK (feature mcp)."
---

<!-- Written by docs/api_reference.py from the doc comments in src/. Do not edit. -->

# `adkit::mcp`

<div class="requires" markdown><span>Feature `mcp`</span></div>

Tools from [Model Context Protocol](https://modelcontextprotocol.io)
servers, through the official `rmcp` SDK (feature `mcp`).

An [`McpToolset`](#McpToolset) connects to one server and offers its tools to an
[`LlmAgent`](agent.md#LlmAgent):

```rust
use adkit::mcp::{McpToolset, StdioServer};
use adkit::prelude::*;

let files = McpToolset::stdio(
    StdioServer::new("npx").args(["-y", "@modelcontextprotocol/server-filesystem", "/tmp"]),
)
.tool_filter(["read_file", "list_directory"]);

let agent = LlmAgent::builder("assistant")
    .model(model)
    .toolset(files)
    .build()?;
```

The toolset connects on first use and lists the server's tools before
each model call, as ADK does, so tools the server adds or removes take
effect on the next call. If the connection fails, the next use connects
again.

**Security.** A stdio server is a program run with your privileges; only
run servers you trust. It gets a small set of environment variables
(`PATH`, `HOME` and similar), not your whole environment: pass secrets
with [`StdioServer::env`](#StdioServer.env). Tool descriptions and results come from the
server and reach the model unchanged.

Not supported yet: MCP resources, prompts, sampling, elicitation, OAuth
sign-in for HTTP servers, and progress notifications.

**Guides:** [MCP tools](../../tools/mcp.md)

**Uses types from:** [`tool`](tool.md), [`error`](error.md)

| Structs | |
|---|---|
| [`HttpServer`](#HttpServer) | A server reached over MCP's streamable HTTP transport. |
| [`McpToolset`](#McpToolset) | The tools of one MCP server, as a [`Toolset`](tool.md#Toolset). |
| [`StdioServer`](#StdioServer) | A server run as a child process that speaks MCP over stdin and stdout. |

## `HttpServer` { #HttpServer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> HttpServer { /* private fields */ }</code></pre>

A server reached over MCP's streamable HTTP transport.

**Methods**{ .api-part }

### `new` { #HttpServer.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(url: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

A server at `url`, e.g. `https://example.com/mcp`.

### `bearer_token` { #HttpServer.bearer_token }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> bearer_token(<b>self</b>, token: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Sends `Authorization: Bearer <token>` with every request.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/mcp/struct.HttpServer.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/mcp.rs){ .api-meta }

## `McpToolset` { #McpToolset }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> McpToolset { /* private fields */ }</code></pre>

The tools of one MCP server, as a [`Toolset`](tool.md#Toolset).

Cloning is cheap and shares the connection.

**Methods**{ .api-part }

### `stdio` { #McpToolset.stdio }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> stdio(server: <a href="#StdioServer">StdioServer</a>) -&gt; <b>Self</b></code></pre>

The tools of a server started as a child process. The process starts
on first use.

### `http` { #McpToolset.http }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> http(server: <a href="#HttpServer">HttpServer</a>) -&gt; <b>Self</b></code></pre>

The tools of a server reached over streamable HTTP. The connection is
made on first use.

### `connect` { #McpToolset.connect }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> connect&lt;T, E, A&gt;(transport: T) -&gt; <a href="../error/#Result">Result</a>&lt;<b>Self</b>&gt;
<b>where</b>
    T: IntoTransport&lt;RoleClient, E, A&gt;,
    E: Error + Send + Sync + 'static,</code></pre>

Connects now over any `rmcp` transport (for example an in-process
pipe). Such a toolset cannot reconnect if the connection ends.

### `tool_filter` { #McpToolset.tool_filter }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_filter&lt;I, S&gt;(<b>self</b>, names: I) -&gt; <b>Self</b>
<b>where</b>
    I: IntoIterator&lt;Item = S&gt;,
    S: Into&lt;String&gt;,</code></pre>

Offers only the tools with these names (as the server names them).

### `tool_name_prefix` { #McpToolset.tool_name_prefix }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> tool_name_prefix(<b>self</b>, prefix: <b>impl</b> Into&lt;String&gt;) -&gt; <b>Self</b></code></pre>

Prefixes the tool names the model sees, e.g. `"fs_"`, to avoid
clashes between servers.

### `list_tools` { #McpToolset.list_tools }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> list_tools(&amp;<b>self</b>) -&gt; <a href="../error/#Result">Result</a>&lt;Vec&lt;Arc&lt;<b>dyn</b> <a href="../tool/#Tool">Tool</a>&gt;&gt;&gt;</code></pre>

Lists the server's tools (after filtering), connecting if needed.

### `close` { #McpToolset.close }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>async</b> <b>fn</b> close(&amp;<b>self</b>)</code></pre>

Closes the connection (and stops a stdio server). The next use
connects again, unless the toolset was made with
[`connect`](#McpToolset.connect).

**Implements:** [`Toolset`](tool.md#Toolset), `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/mcp/struct.McpToolset.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/mcp.rs){ .api-meta }

## `StdioServer` { #StdioServer }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>struct</b> StdioServer { /* private fields */ }</code></pre>

A server run as a child process that speaks MCP over stdin and stdout.

Its stderr goes to this process's stderr. `Debug` output shows the names
of the environment variables set, not their values, which often hold
credentials.

**Methods**{ .api-part }

### `new` { #StdioServer.new }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> new(program: <b>impl</b> Into&lt;OsString&gt;) -&gt; <b>Self</b></code></pre>

A server started with `program` (looked up in `PATH`).

### `args` { #StdioServer.args }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> args&lt;I, S&gt;(<b>self</b>, args: I) -&gt; <b>Self</b>
<b>where</b>
    I: IntoIterator&lt;Item = S&gt;,
    S: Into&lt;OsString&gt;,</code></pre>

Adds command-line arguments.

### `env` { #StdioServer.env }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> env(<b>self</b>, key: <b>impl</b> Into&lt;OsString&gt;, value: <b>impl</b> Into&lt;OsString&gt;) -&gt; <b>Self</b></code></pre>

Sets an environment variable for the server.

### `inherit_env` { #StdioServer.inherit_env }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> inherit_env(<b>self</b>, key: <b>impl</b> Into&lt;OsString&gt;) -&gt; <b>Self</b></code></pre>

Passes this process's value of `key`, if set, to the server, in
addition to the variables inherited by default.

### `current_dir` { #StdioServer.current_dir }

<pre class="api-sig" tabindex="0"><code><b>pub</b> <b>fn</b> current_dir(<b>self</b>, dir: <b>impl</b> Into&lt;PathBuf&gt;) -&gt; <b>Self</b></code></pre>

Sets the server's working directory.

**Implements:** `Clone`, `Debug`

[In rustdoc](https://obstinix.github.io/adk-rust/api/adkit/mcp/struct.StdioServer.html){ .api-meta } [Source](https://github.com/obstinix/adk-rust/blob/main/src/mcp.rs){ .api-meta }
