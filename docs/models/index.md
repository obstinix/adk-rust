# Models

A model client turns a request (system instruction, conversation, tool
declarations, generation settings) into a response. Agents take any type that
implements the `Model`
trait.

| Client | Feature | Reaches | Page |
|---|---|---|---|
| `Gemini` | `gemini` (default) | the Gemini API with an API key | [Gemini](gemini.md) |
| `Gemini` | `vertex` | Gemini on Vertex AI with Google credentials | [Gemini](gemini.md#vertex-ai) |
| `model::openai::OpenAiResponses` | `openai` | OpenAI's models, through the Responses API | [OpenAI](openai.md) |
| `model::openai::OpenAi` | `openai` | chat completions servers (Ollama, vLLM, OpenRouter, ...) | [Compatible servers](openai.md#compatible-servers) |
| `model::anthropic::Claude` | `anthropic` | the Claude API, through Anthropic's Rust SDK | [Claude](claude.md) |
| `testing::MockModel` | `testing` | scripted responses, for tests | [Testing](../testing/index.md) |
| your type | none | anything | [Custom models](custom.md) |

## One agent, any model

Agents depend only on the trait, so changing the provider changes one line:

```rust
let agent = LlmAgent::builder("assistant")
    .model(OpenAiResponses::from_env("gpt-6-luna")?)   // or Gemini::from_env(...), Claude::from_env(...)
    .instruction("Answer briefly.")
    .build()?;
```

Each agent has its own model, so one system can mix providers: a cheap model
for routing, a stronger one for the hard step. What each client supports, and
how far it has been tested, is in the
[provider matrix](../reference/compatibility.md#model-providers).

## Generation settings

`GenerateConfig` holds the settings shared by providers. Each client maps
what its API supports and **rejects** what it cannot honor, rather than
dropping it silently:

| Setting | Gemini | OpenAI Responses | Chat completions | Claude |
|---|---|---|---|---|
| `temperature`, `top_p` | sent; Gemini 3 models ignore or refuse them | sent; reasoning models refuse them | sent; OpenAI's reasoning models refuse them | rejected |
| `top_k` | sent; Gemini 3 models ignore or refuse it | rejected | sent as `top_k` | rejected |
| `max_output_tokens` | yes | yes | `max_completion_tokens` for OpenAI, `max_tokens` for other servers | `max_tokens` (default 16 000, 64 000 streaming) |
| `stop_sequences` | yes | rejected | yes | yes |
| `seed` | yes | rejected | yes | rejected |
| `response_json_schema` | yes | `text.format` | `response_format`, as guidance | `output_config.format` |
| `thinking_level` | `thinkingLevel` (Gemini 3 and later) | `reasoning.effort` | `reasoning_effort` | `output_config.effort` |
| `include_thoughts` | yes | reasoning summaries | rejected | summarized thinking |
| `thinking_budget` | older models | rejected | rejected | rejected |

Set them on the agent. This one answers in JSON of a fixed shape:

```rust
--8<-- "tests/snippets/models.rs:settings"
```

Provider fields with no common setting go in `LlmRequest::extra_body`, for
example from a [`before_model` callback](../agents/callbacks.md); they are
merged into the request body as they are.

## Streaming

With `StreamingMode::Sse`, clients yield partial fragments as they arrive,
then one complete response. See [Streaming](../runtime/streaming.md).

## Errors

| Error | Meaning |
|---|---|
| `Error::Configuration` | A missing key or credentials. |
| `Error::InvalidArgument` | A setting the provider cannot honor, such as `temperature` for Claude. |
| `Error::Api { provider, status, code, message }` | The provider answered with an HTTP error. |
| `Error::Transport` | The request could not be sent or the response read. |
| `Error::ModelError` | The model answered with an error instead of content, such as a safety block. In the event stream this is an event with `error_code` set. |

`Error::is_transient()` tells whether the same request may succeed later.

## Retries

A request that fails in passing (HTTP 408, 429, 500, 502, 503, 504 or 529, or a
broken connection) is sent again, up to three times in all, after about 0.5 and
1 second. When the provider says how long to wait, adkit waits that long, or
gives up at once if it is more than 30 seconds. An OpenAI account that is out of
credit or over a spend limit is reported at once. A response that has begun to
stream is never requested again, so no text appears twice.

`.retry(RetryPolicy)` on the Gemini and OpenAI builders changes this, and
`RetryPolicy::none()` turns it off. The Claude client uses the retries of
Anthropic's SDK.

```rust
--8<-- "tests/snippets/models.rs:model-retry"
```

To answer in place of a model that stays unreachable, use a plugin's
[`on_model_error`](../reference/errors.md#answering-in-place-of-a-failed-model).
