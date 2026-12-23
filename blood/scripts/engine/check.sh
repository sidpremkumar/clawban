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
export TMP; TMP="$(mktemp -d /tmp/clawban-engine.XXXXXX)" && [ -n "$TMP" ] || exit 1
trap 'rm -rf "$TMP"' EXIT
failed=0
check() { local what="$1"; shift; if "$@" >"$TMP/last" 2>"$TMP/err"; then echo "ok    $what: $(tail -1 "$TMP/last")"; else echo "FAIL  $what: $(grep -v watching "$TMP/err" | tail -1)"; failed=1; fi; }
# A program and an engine beside it, as in the app's bundle, signed as told.
bundle() { mkdir "$TMP/$1" && for name in Clawban clawban-engine; do cp "$ROUNDS" "$TMP/$1/$name" && codesign --force "${@:2}" --sign - "$TMP/$1/$name" 2>/dev/null || exit 1; done; }
no() { ! "$@" 2>"$TMP/why" && grep -q "$WHY" "$TMP/why"; }
bundle app --options runtime
bundle open
# Another app, as well signed, with a link to the first one's engine beside it.
bundle link --options runtime --identifier other && ln -sf "$TMP/app/clawban-engine" "$TMP/link/clawban-engine"
APP="$TMP/app/Clawban"
CLAWBAN_HOME="$TMP/killed" check "killed while it saves" "$APP" kill "${1:-100}"
CLAWBAN_HOME="$TMP/quit" check "quits while somebody outside never answers" "$APP" quit
grep -q watching "$TMP/err" && echo "ok    it was asking somebody then" || { echo "FAIL  nobody was asked"; failed=1; }
export CLAWBAN_HOME="$TMP/who"
WHY="take that from this program" check "an app without the hardened runtime is told no" no "$TMP/open/Clawban" kill 1
ENGINE="$TMP/link/clawban-engine" CLAWBAN_HOME="$TMP/linked" check "started by a link, the engine still knows its own app" "$APP" kill 1
ENGINE="$TMP/link/clawban-engine" WHY="take that from this program" check "and not the one beside the link" no "$TMP/link/Clawban" kill 1
check "what a program was started with is closed" "$APP" begins 99</dev/null
# Whoever listens has to be there still, or macOS doesn't say where the connection leads.
WHY="started with a connection" check "one started with a connection to the engine ends" no perl -MIO::Socket::UNIX -e '
    my $path = "$ENV{TMP}/engine.sock"; my $l = IO::Socket::UNIX->new(Local => $path, Listen => 1) or die; my $s = IO::Socket::UNIX->new(Peer => $path) or die;
    if (!fork) { open(STDIN, "<&", $s) or die; exec(@ARGV) } wait; exit($? != 0)' "$APP" begins
exit $failed
