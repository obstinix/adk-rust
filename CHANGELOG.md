# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/) once published.

## [Unreleased]

### Added

- `model`: the `Model` trait (`generate` returns a stream; non-streaming
  yields one response, streaming yields partial fragments then one
  aggregated final response), `LlmRequest`, `LlmResponse`,
  `FunctionDeclaration` (JSON Schema parameters), `GenerateConfig`,
  `ThinkingConfig`, `FinishReason`, `UsageMetadata` and `StreamAggregator`.
- `model::Gemini` (feature `gemini`, default): Gemini Developer API client
  over REST with SSE streaming, API key in the `x-goog-api-key` header,
  model-name validation, request timeout and size limits.
- `testing::MockModel` (feature `testing`): scripted responses and request
  recording.
- `Event`: `finish_reason`, `usage_metadata`, `model_version` and
  `Event::with_llm_response`.
- `Error`: `Configuration`, `Api`, `Transport` and `InvalidResponse`.

- `types`: `Content`, `Part`, `PartData`, `Role`, `FunctionCall`,
  `FunctionResponse`, `Blob`, `FileData`, `ExecutableCode`,
  `CodeExecutionResult`, with Gemini/ADK camelCase JSON and base64 binary data.
- `session`: `Event`, `EventActions`, `Event::is_final_response`, state scopes
  (`app:`, `user:`, `temp:`), `apply_event`, the `SessionService` trait and
  `InMemorySessionService`.
- `platform`: `Timestamp`, `Clock`, `IdGenerator`, `Platform`, and the test
  helpers `ManualClock` and `SequentialIds`.
- `Error` and `Result`.
- CI: fmt, clippy, tests on Linux/Windows/macOS, MSRV 1.85, docs, cargo-deny.
