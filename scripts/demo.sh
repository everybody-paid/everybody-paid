#!/bin/sh
# One command: builds the app and the service, starts them and opens the first screen, where anybody can pay
# three companies with one press on Stellar testnet. No account, no key, no faucet.
# Needs Rust, a C compiler, Node 22.12 or newer and an internet connection.
#
#   scripts/demo.sh            build, serve and open http://localhost:8787 (or the next free port)
#   scripts/demo.sh --story    in the terminal only: the holdback account played from payment to release
set -eu
cd "$(dirname "$0")/.."
command -v cargo >/dev/null 2>&1 || { echo "Rust is missing: install it from https://rustup.rs" >&2; exit 1; }
command -v cc >/dev/null 2>&1 || { echo "A C compiler is missing (it builds SQLite)" >&2; exit 1; }
story=""
case "${1:-}" in
  --story | --exit) story=1 ;;
  "") ;;
  *) echo "usage: scripts/demo.sh [--story]" >&2; exit 64 ;;
esac
if [ -z "$story" ]; then
  command -v node >/dev/null 2>&1 && command -v npm >/dev/null 2>&1 &&
    node -e 'const [a, b] = process.versions.node.split(".").map(Number); process.exit(a > 22 || (a === 22 && b >= 12) ? 0 : 1)' ||
    { echo "Node 22.12 or newer is missing (the web app needs it). Without it: scripts/demo.sh --story" >&2; exit 1; }
  echo "Building the web app."
  (cd app && { [ -d node_modules ] || npm ci --no-audit --no-fund; } && npm run --silent build)
fi
echo "Building the service. The first time takes a few minutes."
CARGO_INCREMENTAL=0 cargo build --quiet --locked --profile quick --manifest-path service/Cargo.toml
[ -z "$story" ] || exec service/target/quick/holdback demo --exit

if [ -z "${CI:-}" ]; then
  # Opens the browser once the service says where it listens.
  log=$(mktemp)
  service/target/quick/holdback serve >"$log" 2>&1 &
  pid=$!
  trap 'kill $pid 2>/dev/null; rm -f "$log"' EXIT INT TERM
  url=""
  while [ -z "$url" ] && kill -0 $pid 2>/dev/null; do
    sleep 1
    url=$(sed -n 's/^Listening on //p' "$log" | head -1)
  done
  cat "$log"
  if [ -n "$url" ]; then
    url=$(echo "$url" | sed 's/127\.0\.0\.1/localhost/')
    echo "Open $url  (the payment on the first screen is ready after three to four minutes, when its contract is on the test network)"
    { command -v open >/dev/null 2>&1 && open "$url"; } || { command -v xdg-open >/dev/null 2>&1 && xdg-open "$url"; } || true
  fi
  tail -n 0 -f "$log" &
  trap 'kill $pid $! 2>/dev/null; rm -f "$log"' EXIT INT TERM
  wait $pid
else
  exec service/target/quick/holdback serve
fi
