# Claude

<div class="requires" markdown><span>Feature `anthropic`</span><span>Rust 1.94.1</span></div>

`Claude` calls Claude models through Anthropic's official Rust SDK, which
sends the requests, retries the failures it can retry and assembles streamed
messages.

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["anthropic"] }
```

```rust
--8<-- "tests/snippets/models.rs:claude"
```

`from_env` uses the SDK's credentials: `ANTHROPIC_API_KEY`,
`ANTHROPIC_AUTH_TOKEN`, or a profile saved by `ant auth login`. To configure
the SDK client yourself (base URL, timeouts, retries, a cloud platform), pass
it to `Claude::new(model, client)`.

## Mapping

- The system instruction becomes `system`; consecutive contents with the
  same role are merged into one message.
- Function calls become `tool_use` blocks and function responses
  `tool_result` blocks.
- Thinking blocks are sent back unchanged, redacted ones included, so thinking
  survives tool use.
- `thinking_level` sets `output_config.effort` (`low`, `medium`, `high`,
  `xhigh`, `max`). `include_thoughts` asks for adaptive thinking with
  summarized thoughts.
- Images (JPEG, PNG, GIF, WebP) and PDFs are sent base64 encoded, or by URL as
  file data.
- A JSON response schema becomes `output_config.format`. Claude enforces a
  subset of JSON Schema: objects are closed, and limits such as `minimum` move
  into the description, as a hint.
- A refusal has the error code `SAFETY` and Claude's explanation, if it gives
  one, as its message.

## Prompt caching

Claude caches the unchanged start of a conversation when the request asks for
it. The cached tokens are counted in `usage_metadata`.

```rust
--8<-- "tests/snippets/models.rs:prompt-caching"
```

## Keep the history unchanged

Current Claude models check that the system prompt, the tools and the earlier
messages are still what they were when a thinking block was written, and may
answer HTTP 400 if not. An instruction with a `{placeholder}` whose value
changes during a conversation is such a change: put the changing value in the
user's message or a tool result instead.

## Rejected settings

Current Claude models refuse `temperature`, `top_p`, `top_k`, a seed and a
fixed thinking budget. The client returns `Error::InvalidArgument` for these
instead of sending a request that would fail. Set other API fields through
`extra_body`.

Not supported: cache breakpoints on single blocks, citations and Claude's
server tools.
