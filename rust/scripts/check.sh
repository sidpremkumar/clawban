#!/bin/bash
# Everything CI checks. Run it before you push: `cd rust && scripts/check.sh`.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings

# Layout, test-map and release script checks are independent of cargo test; run them alongside it and print cleanly after.
export CLAWBAN_ED25519_CACHE="${CLAWBAN_ED25519_CACHE:-${CARGO_TARGET_DIR:-$PWD/target}/ed25519-cache}"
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
/usr/bin/python3 -I scripts/tests/run_tests.py >"$LOGS/scripts" 2>&1 &
SCRIPTS=$!
PIDS=("$LAYOUT" "$MAP" "$SCRIPTS")

# --lib --bins --tests runs every unit, integration and bin test without building examples or empty doc-tests.
cargo test --locked --workspace --lib --bins --tests

status=0
for pair in "layout:$LAYOUT" "map:$MAP" "scripts:$SCRIPTS"; do
  name=${pair%%:*}
  pid=${pair#*:}
  wait "$pid" || status=$?
  cat "$LOGS/$name"
done
PIDS=()
exit "$status"
