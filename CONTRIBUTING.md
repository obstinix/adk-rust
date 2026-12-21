# Contributing to adkit

Thanks for your interest. [ADK compatibility](https://obstinix.github.io/adk-rust/reference/compatibility/) explains how the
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
1.0 (see the [versioning policy](https://obstinix.github.io/adk-rust/reference/#versions)). Releases follow
[RELEASING.md](RELEASING.md); security reports follow
[SECURITY.md](SECURITY.md).

## Tests

- Unit tests sit next to the code (`#[cfg(test)]`).
- `tests/session_service.rs` holds behavior every `SessionService` must have;
  new implementations should run it.
- Use `ManualClock` and `SequentialIds` instead of real time and random ids.

## Documentation

The guides at <https://obstinix.github.io/adk-rust/> are built from `docs/`
with MkDocs and Material for MkDocs:

```sh
pip install -r docs/requirements.txt
mkdocs serve          # preview at http://127.0.0.1:8000/adk-rust/
mkdocs build --strict # what CI runs
```

Rust examples in the guides are not written in the Markdown. They live in
`tests/snippets/`, between `// --8<-- [start:name]` and `// --8<-- [end:name]`
markers, and pages include them with `--8<-- "tests/snippets/file.rs:name"`.
`cargo test --all-features --test doc_snippets` compiles and runs them, so a
change that breaks an example fails CI. Document only what is implemented,
and say plainly what is not.

The landing page's event ledger shows a real turn: `docs/assets/landing/turn.json`
holds the events `tests/snippets/landing.rs` records, and the test fails if the
file or the rows quoted in `docs/index.md` drift from what adkit stores. After an
intended change, regenerate the file with
`ADKIT_BLESS=1 cargo test --all-features --test doc_snippets landing`.

## License

By contributing you agree that your contributions are licensed under the
Apache License, Version 2.0.
