#!/bin/bash
# Kills the real engine while it works, 100 times, and quits it while what runs beside it hangs. In a temporary folder with
# made-up boards. Usage: check.sh [--built] [ROUNDS]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
if [ "${1:-}" = --built ]; then shift; else
    if ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
    mkdir -p build/db
    nice blood --db build/db/build build engine.rounds.main -o build/engine-rounds || exit 1
fi
ROUNDS="$PWD/build/engine-rounds"
# Not in TMPDIR: macOS takes no path to a socket longer than 103 letters.
TMP="$(mktemp -d /tmp/clawban-engine.XXXXXX)" && [ -n "$TMP" ] || exit 1
trap 'rm -rf "$TMP"' EXIT
failed=0
check() { local what="$1"; shift; if "$@" >"$TMP/last" 2>"$TMP/err"; then echo "ok    $what: $(tail -1 "$TMP/last")"; else echo "FAIL  $what: $(grep -v watching "$TMP/err" | tail -1)"; failed=1; fi; }
CLAWBAN_HOME="$TMP/killed" check "killed while it saves" "$ROUNDS" kill "${1:-100}"
CLAWBAN_HOME="$TMP/quit" check "quits while somebody outside never answers" "$ROUNDS" quit
grep -q watching "$TMP/err" && echo "ok    it was asking somebody then" || { echo "FAIL  nobody was asked"; failed=1; }
exit $failed
