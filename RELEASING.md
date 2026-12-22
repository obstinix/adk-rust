# Releasing

Releases are made by a maintainer, by hand. Nothing publishes automatically.

1. **Check `main`.** CI is green on the commit to release, including the
   `semver` job (`cargo-semver-checks` against the last release on
   crates.io). Choose the version from the changes and the
   [versioning policy](https://obstinix.github.io/adk-rust/reference/#versions): before 1.0, a breaking change
   bumps the minor version.

   Run the **Live providers** workflow, or `tests/live.rs` with keys of your
   own, and bring the table under
   [Tested against the real services](https://obstinix.github.io/adk-rust/reference/compatibility/#tested-against-the-real-services)
   up to date with what passed.

2. **Prepare the release commit.**
   - Set `version` in `Cargo.toml`.
   - In `CHANGELOG.md`, give the release's section its date
     (`## [0.2.0] - 2026-12-31`) and leave an empty `## [Unreleased]` above
     it.
   - Until the first publish, the README, the guides and the landing page
     install adkit from GitHub (`--git https://github.com/obstinix/adk-rust`).
     For a crates.io release, switch them to the version form
     (`cargo add adkit`, `adkit = "0.2"`):
     `grep -rn 'obstinix/adk-rust"\|--git https' README.md docs`.

3. **Check the package.**

   ```sh
   cargo fmt --all --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test --all-features
   cargo test --no-default-features
   RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
   cargo deny check
   cargo package --list          # only src, examples, tests and top-level docs
   cargo publish --dry-run       # builds the packaged crate from scratch
   ```

4. **Commit, tag and push.**

   ```sh
   git commit -am "release: 0.2.0"
   git tag -a v0.2.0 -m "adkit 0.2.0"
   git push origin main v0.2.0
   ```

5. **Publish** (needs a crates.io token of an owner, from `cargo login`):

   ```sh
   cargo publish
   ```

   A published version cannot be deleted, only yanked. Every push to
   `main` republishes the documentation site, including the API reference.

6. **Announce.** Create a GitHub release from the tag with the changelog
   section as its notes. docs.rs builds the documentation (all features,
   with feature badges) on its own.
