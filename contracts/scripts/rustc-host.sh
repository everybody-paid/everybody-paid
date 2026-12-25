#!/bin/sh
# Makes the contracts come out the same on every machine. Cargo asks "rustc -vV" for the name of the machine it
# runs on and mixes it into every symbol name, which changes the order of the functions in the wasm. The code on
# testnet was built on Linux arm64, so cargo is told that name; everything else goes to rustc unchanged.
rustc="$1"
shift
if [ "$*" = "-vV" ]; then
  "$rustc" -vV | sed 's/^host: .*/host: aarch64-unknown-linux-gnu/'
else
  exec "$rustc" "$@"
fi
