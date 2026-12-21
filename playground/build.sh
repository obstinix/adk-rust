#!/bin/sh
# Builds the engine of the home page into docs/assets/engine/.
#
# Needs the wasm32-unknown-unknown target and
#   cargo install wasm-bindgen-cli --version 0.2.130 --locked
# (the same version as in Cargo.toml).
set -eu
cd "$(dirname "$0")"
cargo build --release --locked --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-name engine \
    --out-dir ../docs/assets/engine \
    "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/adkit_playground.wasm"
ls -l ../docs/assets/engine
