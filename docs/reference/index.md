# Reference

- **[API reference](api/index.md):** every public module, type, trait and
  function with its signature, fields and variants, searchable with these
  guides. The same in [rustdoc's
  form](https://obstinix.github.io/adk-rust/api/adkit/), with the source.
- [Cargo features](cargo-features.md): what each feature adds, depends on and
  needs.
- [Errors](errors.md): the `Error` type and what each variant means.
- [ADK compatibility](compatibility.md): how adkit maps to ADK, where it
  differs, and what it does not have yet.
- [Examples](examples.md): runnable programs in the repository.
- [Troubleshooting](troubleshooting.md): common errors and their causes.

## Versions

This documentation describes adkit 0.2. The crate follows
[semantic versioning](https://semver.org/):

- Before 1.0, a release that breaks the public API bumps the minor version
  (0.2 to 0.3); patch releases are compatible. `cargo-semver-checks` compares
  every change with the last release in CI.
- **Minimum Rust:** 1.85 for the core; some features need newer compilers
  (see [Cargo features](cargo-features.md)). Raising a minimum is done in a
  minor release.
- **Other crates' types:** the `a2a`, `otel` and `mcp` features expose types
  of other 0.x crates. Moving to an incompatible version of those is done in
  a minor release.

Every change is listed in the
[changelog](https://github.com/obstinix/adk-rust/blob/main/CHANGELOG.md).
