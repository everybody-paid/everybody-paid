#!/usr/bin/env bash
# Builds the contracts from this source and compares them, byte for byte, with what runs on testnet:
# the factory's code as the network holds it, and the site code the factory deploys.
# Needs Rust and the stellar tool (the versions are in README.md). Reads only, signs nothing.
set -euo pipefail
cd "$(dirname "$0")/../.."
./contracts/scripts/build.sh >/dev/null 2>&1 || ./contracts/scripts/build.sh
factory=$(python3 -c 'import json; print(json.load(open("deployments/testnet.json"))["factory"])')
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
stellar contract fetch --id "$factory" --network testnet --out-file "$tmp/factory.wasm"
hash() { shasum -a 256 "$1" | cut -d' ' -f1; }
# Any source account may ask; this one is the public all-zero address and signs nothing.
site_on_chain=$(stellar contract invoke --id "$factory" --network testnet --send=no \
  --source-account GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF -- site_wasm | tr -d '"')
status=0
check() {
  if [ "$2" = "$3" ]; then echo "same     $1  $2"; else echo "DIFFERS  $1  built $2, on testnet $3"; status=1; fi
}
check factory "$(hash target/contracts/holdback_factory.wasm)" "$(hash "$tmp/factory.wasm")"
check "site   " "$(hash target/contracts/holdback_site.wasm)" "$site_on_chain"
exit $status
