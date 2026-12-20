# Security

## Reporting a vulnerability

Please report vulnerabilities privately, not in a public issue: use
**Report a vulnerability** on the repository's Security tab
(<https://github.com/obstinix/adk-rust/security>). If that option is not
available, open an issue asking for a private contact, without details.
Include the version, the affected feature and, if you can, a way to
reproduce it.

Fixes go into the latest release. Before 1.0 only the latest minor version
(currently 0.2) receives fixes.

## What the crate guarantees

- **No `unsafe` code** (`unsafe_code = "forbid"`).
- **Credentials stay out of logs and `Debug` output.** API keys, access
  tokens and MCP bearer tokens are redacted in `Debug`; `mcp::StdioServer`
  shows environment variable names but not their values. Tracing spans never
  record prompts, responses or tool arguments.
- **Bounded responses from model APIs.** The Gemini and OpenAI-compatible
  clients cap response body and streamed event sizes, and validate model
  names before putting them in URLs.
- **MCP child processes get a minimal environment.** A stdio MCP server
  inherits only a short allowlist of variables (such as `PATH`), plus those
  you set explicitly.
- **File artifacts cannot escape their root directory.** Every app, user,
  session and file name is encoded as a single safe path component, so names
  such as `..`, `CON` or absolute paths cannot address other files.
- **SQL sessions use bound parameters** for all values; table names are
  fixed.
- **A2A failures do not leak internals.** When an agent run fails, a remote
  caller sees only "agent run failed"; details go to the `tracing` log. Model
  error responses, which the model provider chose to send, are passed on.
- **Dependencies are checked** in CI with `cargo-deny` for advisories,
  licenses and sources. One advisory is accepted:
  [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)
  (`chrono` is unmaintained, not vulnerable), required by the official A2A
  SDK and only with the `a2a` feature.

## What is your responsibility

- **Model output is untrusted input.** Tools run with the arguments a model
  chooses, and a model can be steered by content it reads (prompt
  injection). Validate tool arguments and limit what tools can do.
- **`A2aServer` has no authentication.** Anyone who can reach it can run the
  agent. Put it behind authentication, for example `axum` middleware or the
  `a2a-server` crate's interceptors, and serve it over TLS.
- **`RemoteA2aAgent` trusts its agent card.** It sends the conversation to
  the interfaces the card lists, which may be on other hosts than the card
  itself. Fetch cards only from servers you trust, over HTTPS.
- **MCP servers are code you run.** A stdio server is a local program with
  your user's permissions; an HTTP server receives the tool arguments.
- **Session data is stored as given.** Session state, events and artifacts
  can contain personal data from conversations. The SQL and file backends do
  not encrypt it.
- **The OTLP exporter sends to the endpoint you configure**, by default
  without TLS to `localhost`.
