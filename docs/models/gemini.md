# Gemini

<div class="requires" markdown><span>Feature `gemini` (default)</span><span>Vertex AI: feature `vertex`, Rust 1.93</span></div>

`Gemini` calls Gemini models through the Gemini Developer API with an API
key, or through Vertex AI with Google credentials. It speaks the REST API
directly, with server-sent events for streaming.

## Gemini API

```rust
--8<-- "tests/snippets/models.rs:gemini"
```

Get a key from [Google AI Studio](https://aistudio.google.com/apikey). The
key is sent in the `x-goog-api-key` header, never in the URL, and is
redacted from `Debug` output.

## Vertex AI

```toml
adkit = { git = "https://github.com/obstinix/adk-rust", features = ["vertex"] }
```

```rust
--8<-- "tests/snippets/models.rs:vertex"
```

`vertex_from_env` uses [Application Default Credentials](https://cloud.google.com/docs/authentication/application-default-credentials):
`gcloud auth application-default login` on a workstation, a service account
key in `GOOGLE_APPLICATION_CREDENTIALS`, or the metadata server on Google
Cloud. To supply tokens another way, use `Gemini::builder(model).vertex(project, location).access_token_source(source)`.

The location is part of the endpoint: `global`, or a region that
[serves the model](https://docs.cloud.google.com/gemini-enterprise-agent-platform/resources/locations).
The `us` and `eu` multi-regions have endpoints of their own, which you set with
`base_url`.

## Builder options

| Method | Purpose |
|---|---|
| `api_key(key)` | The Gemini API key. |
| `vertex(project, location)` | Use Vertex AI instead of the Gemini API. |
| `access_token_source(source)` | Where Vertex AI tokens come from. |
| `base_url(url)`, `api_version(v)` | Another endpoint or API version. |
| `timeout(d)` | A timeout for each whole request, including a stream. |
| `retry(policy)` | When to send a failed request again; see [retries](index.md#retries). |
| `http_client(client)` | A preconfigured `reqwest` client. |

## Notes

- Gemini 3 models take a `thinking_level` in `ThinkingConfig` (`"LOW"`,
  `"MEDIUM"`, `"HIGH"`) and deprecate `thinking_budget`, `temperature`, `top_p`
  and `top_k`. Leave those unset. Google's
  [model list](https://ai.google.dev/gemini-api/docs/models) has the current
  names.
- Function declarations are sent as `parametersJsonSchema`, as ADK Go does.
- Thought parts are returned when `thinking_config.include_thoughts` is set.

- Thought signatures are stored with the events and sent back, as Gemini 3
  requires for tool calls. State that belongs to another provider is left out,
  so a session can move to Gemini between turns. Not in the middle of one:
  Gemini 3 refuses a call without its own signature in the current turn.
- To use a context cache you created, set `cachedContent` in `extra_body`.

adkit calls `generateContent`, which Google supports in full while it
recommends its newer Interactions API for new projects. The Interactions API,
Google's built-in tools and streamed function-call arguments are not
supported.
