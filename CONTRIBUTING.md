# Contributing to adkit

Thanks for your interest. [docs/design.md](docs/design.md) explains how the
crate works and where it follows or departs from Google's ADK; read it before
larger changes, and open an issue to discuss them before writing code.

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
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
cargo deny check
```

Public API changes are checked against the last release with
`cargo semver-checks`; a breaking change needs a minor version bump before
1.0 (see the versioning policy in the README). Releases follow
[RELEASING.md](RELEASING.md); security reports follow
[SECURITY.md](SECURITY.md).

## Tests

- Unit tests sit next to the code (`#[cfg(test)]`).
- `tests/session_service.rs` holds behavior every `SessionService` must have;
  new implementations should run it.
- Use `ManualClock` and `SequentialIds` instead of real time and random ids.

## License

By contributing you agree that your contributions are licensed under the
Apache License, Version 2.0.
