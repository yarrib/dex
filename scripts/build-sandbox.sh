#!/usr/bin/env bash
# Build the program behind the docs sandbox (docs/sandbox.md) as WebAssembly.
# Needs: rustup target add wasm32-wasip1
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p espal-sandbox --profile sandbox --target wasm32-wasip1
cp "${CARGO_TARGET_DIR:-target}/wasm32-wasip1/sandbox/espal-sandbox.wasm" docs/sandbox/espal.wasm
