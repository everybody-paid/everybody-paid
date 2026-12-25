#!/usr/bin/env bash
# Builds the two contracts the same way every time and prints their hashes.
# Pinned: the compiler (rust-toolchain.toml) and every dependency (Cargo.lock, --locked). Paths of
# this machine are cut out of the wasm by the stellar tool; the name of this machine is replaced (rustc-host.sh)
# and the tool's version stamp made whole (tool_stamp.py), so that macOS and Linux give the same bytes.
set -euo pipefail
cd "$(dirname "$0")/../.."
export RUSTC_WRAPPER="$PWD/contracts/scripts/rustc-host.sh"
mkdir -p target/contracts
for name in site factory; do
  CARGO_INCREMENTAL=0 stellar contract build --locked --package "holdback-$name"
  cp "target/wasm32v1-none/release/holdback_$name.wasm" target/contracts/
done
python3 contracts/scripts/tool_stamp.py target/contracts/*.wasm
(cd target/contracts && shasum -a 256 holdback_site.wasm holdback_factory.wasm)
