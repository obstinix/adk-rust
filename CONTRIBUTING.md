# Contributing to adkit

Thanks for your interest. The project is pre-release and follows the roadmap
in [docs/research/m0-research-report.md](docs/research/m0-research-report.md).
Please open an issue to discuss larger changes before writing code.

## Ground rules

- A feature counts as implemented only when it has working behavior and tests
  that exercise it. No placeholder types, `todo!()` or `unimplemented!()` in
  public code paths.
- Keep the crate small. New modules, dependencies or Cargo features need a
  short written justification in the pull request.
- Follow ADK's semantics. When behavior differs from the official SDKs, say so
  in the docs and the changelog.
- Never commit credentials, API keys or tokens.

## Before you push

```sh
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo deny check
```

## Tests

- Unit tests sit next to the code (`#[cfg(test)]`).
- `tests/session_service.rs` holds behavior every `SessionService` must have;
  new implementations should run it.
- Use `ManualClock` and `SequentialIds` instead of real time and random ids.

## License

By contributing you agree that your contributions are licensed under the
Apache License, Version 2.0.
