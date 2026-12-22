# OpenAI-compatible APIs

<div class="requires" markdown><span>Feature `openai`</span></div>

`OpenAi` calls any server that implements OpenAI's
`POST /chat/completions`: OpenAI itself, and Ollama, vLLM, LM Studio,
llama.cpp, OpenRouter, Groq, Together and others.

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["openai"] }
```

```rust
--8<-- "tests/snippets/models.rs:openai"
```

`from_env` reads `OPENAI_API_KEY` and, if set, `OPENAI_BASE_URL`. Local
servers usually need no key.

## Tools on OpenAI's own models

OpenAI's reasoning models accept tools on this API only with
`reasoning_effort` set to `none`. Without it they answer a request that has
tools with HTTP 400. Set it for an agent that has any:

```rust
--8<-- "tests/snippets/models.rs:openai-tools"
```

GPT-6 Luna and GPT-6 Sol work this way. OpenAI offers tools on some models, such
as GPT-6.1 Sol and GPT-6 Astra, only through its Responses API, which adkit does
not support yet. Other servers are not affected.

## Builder options

| Method | Purpose |
|---|---|
| `api_key(key)` | Sent as `Authorization: Bearer <key>`. |
| `base_url(url)` | The server's `/v1` URL (default `https://api.openai.com/v1`). |
| `header(name, value)` | An extra header on every request; redacted in `Debug` output. |
| `timeout(d)` | A limit for each whole request, including reading a stream. Not used with `http_client`. |
| `retry(policy)` | When a failed request is [sent again](index.md#retries); default two retries. |
| `http_client(client)` | A preconfigured `reqwest` client, for proxies or custom TLS. |

`build` fails if the model name is empty.

## Mapping

- The system instruction becomes a `system` message; function calls become
  `tool_calls` and function responses `tool` messages.
- Images, PDFs and WAV or MP3 audio are sent as data URLs or `input_audio`.
- `reasoning_content` in responses (DeepSeek, vLLM, Ollama) becomes thought
  parts.
- Thinking settings have no standard field: set the server's own, such as
  `reasoning_effort`, in `extra_body`.
- `max_output_tokens` is sent as `max_completion_tokens` to OpenAI and as
  `max_tokens` to any other `base_url`.
- `top_k` is sent as `top_k`: several local servers accept it, OpenAI does not.
- Streaming asks for token counts with `stream_options.include_usage`, so
  `usage_metadata` is set on the final event if the server reports them.

## Server fields

Anything the server accepts beyond the common settings goes in `extra_body`,
here from a callback:

```rust
let agent = LlmAgent::builder("thinker")
    .model(model)
    .before_model(|_ctx, mut request| async move {
        request.extra_body.insert("reasoning_effort".into(), "high".into());
        Ok(BeforeModel::Continue(request))
    })
    .build()?;
```

Compatible servers differ in what they support. If tool calls or JSON output do
not work, check that the server and the model you loaded offer them.

Not supported yet: the Responses API and audio output.
