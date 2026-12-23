#!/bin/bash
# Compiles rust/scripts/ed25519.swift once per content hash and runs the native binary (~5 ms instead of ~1.5 s per call).
# Set CLAWBAN_ED25519_CACHE to share the compiled binary across clean-TMPDIR test runs.
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
SRC="$DIR/ed25519.swift"

if [ -n "${CLAWBAN_ED25519_BIN:-}" ] && [ -x "$CLAWBAN_ED25519_BIN" ]; then
  exec "$CLAWBAN_ED25519_BIN" "$@"
fi

HASH=$(shasum -a 256 "$SRC" | cut -c1-16)
CACHE="${CLAWBAN_ED25519_CACHE:-${TMPDIR:-/tmp}/clawban-ed25519}"
BIN="$CACHE/ed25519-$HASH"

if [ ! -x "$BIN" ]; then
  mkdir -p "$CACHE"
  TMP="$CACHE/.ed25519-$HASH.$$"
  trap 'rm -f "$TMP"' EXIT
  swiftc -O "$SRC" -o "$TMP"
  mv -f "$TMP" "$BIN"
  trap - EXIT
fi

exec "$BIN" "$@"
