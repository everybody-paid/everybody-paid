#!/usr/bin/env bash
# Builds the two contracts the same way every time and prints their hashes.
# Pinned: the compiler (rust-toolchain.toml) and every dependency (Cargo.lock, --locked). Paths of
# this machine are cut out of the wasm by the stellar tool.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p target/contracts
for name in site factory; do
  CARGO_INCREMENTAL=0 stellar contract build --locked --package "holdback-$name"
  cp "target/wasm32v1-none/release/holdback_$name.wasm" target/contracts/
done
(cd target/contracts && shasum -a 256 holdback_site.wasm holdback_factory.wasm)
