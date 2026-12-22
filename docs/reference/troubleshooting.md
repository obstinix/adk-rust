# Troubleshooting

These are the messages as `{error}` prints them. A `main` that returns the
error prints Rust's debug form instead, such as
`Error: Configuration("set GOOGLE_API_KEY or GEMINI_API_KEY")`.

## Setup

**`configuration error: set GOOGLE_API_KEY or GEMINI_API_KEY`**
: `Gemini::from_env` found no key. Export one, or pass it with
  `Gemini::builder(model).api_key(key)`.

**`configuration error: set OPENAI_API_KEY`**
: `OpenAi::from_env` found no key. A local server that needs none can use
  `OpenAi::builder(model).base_url(url).build()`.

**An unresolved import such as `adkit::model::openai`**
: Turn the feature on in `Cargo.toml`; see [Cargo features](cargo-features.md).

**`rustc 1.xx is not supported by the following package`**
: A feature needs a newer compiler than yours: `mcp` 1.88, `vertex` 1.93,
  `sqlite` and `postgres` 1.94, `anthropic` 1.94.1.

## Building agents

**`invalid agent name "...": use letters, digits and '_'`**
: Agent and node names are identifiers. `user` is reserved.

**`invalid tool name "..."`**
: Tool names are 1 to 64 characters from `a-z A-Z 0-9 _ -`.

**`agent name "..." is used more than once in the agent tree`**
: Every agent in a tree needs its own name; transfers address agents by name.

**`configuration error: context variable not found: `key` in agent '...'`**
: The instruction has a `{key}` placeholder and state has no such key. Seed
  it, or write `{key?}` to make it optional.

## Running

**`limit exceeded: ...`**
: The invocation reached `RunConfig::max_llm_calls` (500 by default),
  usually a loop without an exit. Set `max_iterations` on `LoopAgent`s.

**`gemini API error (HTTP 400 ...)` or `(HTTP 404 ...)`**
: The model name is wrong or not available to your key or region.

**`openai API error (HTTP 400 ...)` that names `reasoning_effort`**
: Over chat completions, OpenAI's reasoning models take tools only without
  reasoning. Use [`OpenAiResponses`](../models/openai.md#openais-models), or
  set the [level to `none`](../models/openai.md#openais-models-on-this-api).

**`openai API error (HTTP 429, ...)` with `insufficient_quota`, `credit_balance_exhausted` or a spend limit**
: The account has no credit left or reached a limit. Waiting does not help, so
  adkit does not retry it.

**`gemini API error (HTTP 429 ...)`**
: Rate limited, and [retries](../models/index.md#retries) did not help or the
  provider asked for a longer wait than the policy's `max_delay`. Raise it, or
  run the turn again later.

**`session "..." is busy with another turn`**
: A second message arrived before the first turn ended. See [one turn at a
  time](../runtime/index.md#one-turn-per-session-at-a-time).

**`model returned an error: SAFETY`**
: The provider blocked the response. `Runner::ask` reports it as
  `Error::ModelError`; with `run`, it is an event with `error_code` set.

**`invalid argument: current Claude models do not accept temperature, top_p or top_k`**
: Current Claude models refuse sampling settings. Remove them from the
  agent's `GenerateConfig`.

## Graph workflows

**`workflow "..." is waiting for input on request(s) ...; the reply answers none of them`**
: The workflow is paused on more than one request, or the reply
  answers a request that is already closed. Answer each request with a function
  response whose id is the request's interrupt id.

**`... produced more than one output`**
: A node may produce one output and one route choice per activation.

**A paused workflow is gone after a restart**
: The run is stored in session state; use a [persistent session
  service](../sessions/persistence.md).

## Still stuck

Search or open an issue on
[GitHub](https://github.com/obstinix/adk-rust/issues), with the adkit
version, the features you use and the full error.
