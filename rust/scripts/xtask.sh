#!/bin/bash
# Run clawban-xtask. Uses CLAWBAN_XTASK when already built (check.sh and tests), otherwise builds it once.
set -euo pipefail
if [ -n "${CLAWBAN_XTASK:-}" ] && [ -x "$CLAWBAN_XTASK" ]; then
  exec "$CLAWBAN_XTASK" "$@"
fi
RUST_DIR="$(cd "$(dirname "$0")/.." && pwd)"
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  case "$CARGO_TARGET_DIR" in
    /*) TARGET_DIR="$CARGO_TARGET_DIR" ;;
    *) TARGET_DIR="$PWD/$CARGO_TARGET_DIR" ;;
  esac
else
  TARGET_DIR="$RUST_DIR/target"
fi
cargo build --locked --quiet --manifest-path "$RUST_DIR/Cargo.toml" --bin clawban-xtask
exec "$TARGET_DIR/debug/clawban-xtask" "$@"
