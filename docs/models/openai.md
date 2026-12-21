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

## Builder options

| Method | Purpose |
|---|---|
| `api_key(key)` | Sent as `Authorization: Bearer <key>`. |
| `base_url(url)` | The server's `/v1` URL (default `https://api.openai.com/v1`). |
| `header(name, value)` | An extra header on every request; redacted in `Debug` output. |
| `timeout(d)`, `http_client(client)` | Request timeout or a preconfigured client. |

## Mapping

- The system instruction becomes a `system` message; function calls become
  `tool_calls` and function responses `tool` messages.
- Images, PDFs and WAV or MP3 audio are sent as data URLs or `input_audio`.
- `reasoning_content` in responses (DeepSeek, vLLM, Ollama) becomes thought
  parts.
- Thinking settings have no standard field: set the server's own, such as
  `reasoning_effort`, in `extra_body`.

Not supported yet: retries, the Responses API, and audio output.
