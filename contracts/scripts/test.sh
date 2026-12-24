#!/usr/bin/env bash
# Builds the wasm, then runs all tests of the contracts. Tests are built with the release profile without
# link-time optimisation: the host of the network is slow and large unoptimised.
set -euo pipefail
cd "$(dirname "$0")/../.."
./contracts/scripts/build.sh
export CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_PANIC=unwind \
  CARGO_PROFILE_RELEASE_OPT_LEVEL=1 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo test --release --locked -p holdback-books -p holdback-site "$@"
