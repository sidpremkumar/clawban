#!/bin/bash
# Everything CI checks. Run it before you push: `cd rust && scripts/check.sh`.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings

# Build clawban-xtask once so layout, test-map and xtask integration tests reuse the compiled binary.
cargo build --locked --bin clawban-xtask
export CLAWBAN_XTASK="${CARGO_TARGET_DIR:-$PWD/target}/debug/clawban-xtask"
export CLAWBAN_ED25519_CACHE="${CLAWBAN_ED25519_CACHE:-${CARGO_TARGET_DIR:-$PWD/target}/ed25519-cache}"

# Layout and test-map checks are independent of cargo test; run them alongside it and print cleanly after.
LOGS=$(mktemp -d "${TMPDIR:-/tmp}/clawban-check.XXXXXX")
PIDS=()
cleanup() {
  for pid in "${PIDS[@]:-}"; do
    [ -n "$pid" ] && kill "$pid" 2>/dev/null || true
  done
  rm -rf "$LOGS"
}
trap cleanup EXIT

scripts/check-layout.sh >"$LOGS/layout" 2>&1 &
LAYOUT=$!
scripts/gen-test-map.sh --check >"$LOGS/map" 2>&1 &
MAP=$!
PIDS=("$LAYOUT" "$MAP")

# --lib --bins --tests runs every unit, integration and bin test (including xtask release-script tests) without
# building examples or empty doc-tests.
cargo test --locked --workspace --lib --bins --tests

status=0
for pair in "layout:$LAYOUT" "map:$MAP"; do
  name=${pair%%:*}
  pid=${pair#*:}
  wait "$pid" || status=$?
  cat "$LOGS/$name"
done
PIDS=()
exit "$status"
