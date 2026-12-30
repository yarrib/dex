#!/usr/bin/env bash
# Build the macOS binary on Linux and check it. Zig supplies the macOS linker, so no
# Mac is needed.
#
# Usage: scripts/build-macos.sh x86_64-apple-darwin|aarch64-apple-darwin
# Needs: pip install ziglang cargo-zigbuild; rustup target add <target>
set -euo pipefail

target="${1:?usage: scripts/build-macos.sh <target>}"
case "$target" in
  x86_64-apple-darwin) arch=x86_64 oldest=10.13 ;;
  aarch64-apple-darwin) arch=aarch64 oldest=11.0 ;;
  *) echo "error: unknown macOS target '$target'" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET="$oldest"
cargo zigbuild --release --target "$target" -p espal-cli
python3 scripts/check-macos-binary.py \
  "${CARGO_TARGET_DIR:-target}/$target/release/espal" "$arch" "$oldest"
