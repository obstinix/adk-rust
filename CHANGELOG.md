# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/) once published.

## [Unreleased]

### Added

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
