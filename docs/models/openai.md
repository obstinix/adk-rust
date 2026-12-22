# OpenAI and compatible APIs

<div class="requires" markdown><span>Feature `openai`</span></div>

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["openai"] }
```

The feature has two clients, for the two APIs a model can be reached
through:

| Client | API | Use it for |
|---|---|---|
| `OpenAiResponses` | `POST /responses` | OpenAI's own models |
| `OpenAi` | `POST /chat/completions` | Ollama, vLLM, LM Studio, llama.cpp, OpenRouter, Groq, Together and other servers that copy this API |

## OpenAI's models

```rust
--8<-- "tests/snippets/models.rs:openai-responses"
```

OpenAI's reasoning models keep their reasoning between tool calls only on the
Responses API, and some of them, such as GPT-6 Astra and GPT-6.1 Sol, call
tools nowhere else.

### Conversation state

Requests are sent with `store: false`: OpenAI keeps no conversation, the
[session](../sessions/index.md) does. Everything the model returned
(encrypted reasoning, message ids and phases, tool calls) is stored with the
event it belongs to and sent back unchanged and in order, as the API requires.
Sessions can be saved, restored and moved between machines, and an agent on
another provider can continue one: its client leaves out what only OpenAI can
read.

`previous_response_id` and OpenAI's conversation objects are not used.

### Reasoning

```rust
--8<-- "tests/snippets/models.rs:thinking"
```

`thinking_level` becomes `reasoning.effort` (`none` to `max`, depending on the
model). `include_thoughts` asks for summaries, which arrive as thought parts.
Progress notes the model writes before its answer (`commentary`) are thought
parts as well, so `event.content.text()` is the answer alone.

### Tools and structured output

A tool's schema, and an agent's response schema, is enforced by OpenAI
(`strict`) when OpenAI's subset of JSON Schema can express it with the same
meaning. That needs every property to be required and rules out free-form
maps. Any other schema is sent as guidance, so optional arguments stay
optional; adkit checks the arguments when it deserializes them.

The model may call several tools at once. Set `parallel_tool_calls` to `false`
in `extra_body` to get one at a time, or `tool_choice` to require one.

### What else is mapped

- Images and files (PDF, text, CSV, JSON, HTML, Markdown, or any type with a
  `display_name` that has an extension) are sent inline or by URL.
- An answer cut off by the token limit keeps its text, with the finish
  reason `MAX_TOKENS`. A refusal has the error code `SAFETY` and the model's
  explanation as its message.
- `top_k`, `seed`, `stop_sequences` and a thinking budget are rejected: the
  API has no such settings. `temperature` and `top_p` are sent, but OpenAI's
  reasoning models refuse them.
- Items of OpenAI's own tools are kept in the history, but adkit has no API to
  turn those tools on.

Not supported: audio, background responses, OpenAI's hosted tools, citations
as structured data.

## Compatible servers

```rust
--8<-- "tests/snippets/models.rs:openai"
```

`from_env` reads `OPENAI_API_KEY` and, if set, `OPENAI_BASE_URL`; so does
`OpenAiResponses::from_env`. Local servers usually need no key.

- The system instruction becomes a `system` message; function calls become
  `tool_calls` and function responses `tool` messages.
- Images, PDFs and WAV or MP3 audio are sent as data URLs or `input_audio`.
- `reasoning_content` in responses (DeepSeek, vLLM, Ollama) becomes thought
  parts, which are not sent back.
- `thinking_level` is sent as `reasoning_effort`. A thinking budget and
  `include_thoughts` have no common field and are rejected.
- `max_output_tokens` is sent as `max_completion_tokens` to OpenAI and as
  `max_tokens` to any other `base_url`.
- `top_k` is sent as `top_k`: several local servers accept it, OpenAI does not.
- Streaming asks for token counts with `stream_options.include_usage`, so
  `usage_metadata` is set on the final event if the server reports them.

Servers differ in what they support. If tool calls or JSON output do not work,
check that the server and the model you loaded offer them.

### OpenAI's models on this API

They accept tools here only without reasoning, and answer other requests that
have tools with HTTP 400:

```rust
--8<-- "tests/snippets/models.rs:openai-tools"
```

## Server fields

Anything a server accepts beyond the common settings goes in `extra_body`,
here from a callback:

```rust
let agent = LlmAgent::builder("assistant")
    .model(model)
    .before_model(|_ctx, mut request| async move {
        request.extra_body.insert("service_tier".into(), "flex".into());
        Ok(BeforeModel::Continue(request))
    })
    .build()?;
```

## Builder options

`OpenAi::builder(model)` configures both clients; finish it with `build()` or
`build_responses()`.

| Method | Purpose |
|---|---|
| `api_key(key)` | Sent as `Authorization: Bearer <key>`. |
| `base_url(url)` | The server's `/v1` URL (default `https://api.openai.com/v1`). |
| `header(name, value)` | An extra header on every request; redacted in `Debug` output. |
| `timeout(d)` | A limit for each whole request, including reading a stream. Not used with `http_client`. |
| `retry(policy)` | When a failed request is [sent again](index.md#retries); default two retries. |
| `http_client(client)` | A preconfigured `reqwest` client, for proxies or custom TLS. |

`build` fails if the model name is empty.
