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
- Thinking blocks with a signature are sent back, so thinking survives tool
  use. `include_thoughts` asks for adaptive thinking with summarized
  thoughts.
- Images (JPEG, PNG, GIF, WebP) and PDFs are sent base64 encoded.
- A JSON response schema becomes `output_config.format`.

## Rejected settings

Current Claude models refuse `temperature`, `top_p`, `top_k`, a seed, a
thinking level and a fixed thinking budget. The client returns `Error::InvalidArgument` for these
instead of sending a request that would fail. Set other API fields, such as
`output_config.effort`, through `extra_body`.

Not supported yet: prompt caching controls, citations, server tools, and
`redacted_thinking` blocks.
