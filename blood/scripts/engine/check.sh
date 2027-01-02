#!/bin/bash
# Kills the engine while it works (25 times by default; override with CLAWBAN_KILL_ROUNDS or ROUNDS arg), sees whom it lets in, and runs trial/check.py. It is the program of trial/ with nothing outside, in a
# temporary folder with made-up boards. Usage: check.sh [--built] [ROUNDS]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
built=""
if [ "${1:-}" = --built ]; then built=--built; shift; elif ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
scripts/facts.py build $built engine || exit 1
BUILT="$PWD/build"
# Not in TMPDIR: macOS takes no path to a socket longer than 103 letters.
export TMP; TMP="$(mktemp -d /tmp/clawban-engine.XXXXXX)" && [ -n "$TMP" ] || exit 1
trap 'rm -rf "$TMP"' EXIT
# A development build starts with no HOME but one made for it.
mkdir "$TMP/home" && export HOME="$TMP/home" || exit 1
failed=0
check() { local what="$1"; shift; if "$@" >"$TMP/last" 2>"$TMP/err"; then echo "ok    $what: $(tail -1 "$TMP/last")"; else echo "FAIL  $what: $(grep -v "waiting for Linear" "$TMP/err" | tail -1)"; failed=1; fi; }
# A program and an engine beside it, as in the app's bundle, signed as told.
bundle() { mkdir "$TMP/$1" && cp "$BUILT/engine-rounds" "$TMP/$1/clawban" && cp "$BUILT/engine-trial" "$TMP/$1/clawban-engine" && codesign --force "${@:2}" --sign - "$TMP/$1/"* 2>/dev/null || exit 1; }
says_no() { ! SIGNED_IN="$1" scripts/pack/signed.sh --built >"$TMP/why" && grep -q "$WHY" "$TMP/why"; }
no() { ! "$@" 2>"$TMP/why" && grep -q "$WHY" "$TMP/why"; }
bundle app --options runtime
bundle open
# Another app, as well signed, with a link to the first one's engine beside it.
bundle link --options runtime --identifier other && ln -sf "$TMP/app/clawban-engine" "$TMP/link/clawban-engine"
# The same app with an entitlement: only the program of the app gets it, for that is whom the engine looks at.
for right in cs.disable-library-validation get-task-allow cs.allow-dyld-environment-variables; do
    bundle "$right" --options runtime
    echo "<plist version=\"1.0\"><dict><key>com.apple.security.$right</key><true/></dict></plist>" >"$TMP/right"
    codesign --force --options runtime --entitlements "$TMP/right" --sign - "$TMP/$right/clawban" 2>/dev/null || exit 1
done
APP="$TMP/app/clawban"
ROUNDS="${1:-${CLAWBAN_KILL_ROUNDS:-25}}"
CLAWBAN_HOME="$TMP/killed" check "killed while it saves" "$APP" kill "$ROUNDS"
CLAWBAN_HOME="$TMP/wf-killed" CLAWBAN_S3_TRIAL=1 check "killed mid-flight on workflow letters & gates" "$APP" wf-kill "$ROUNDS"
CLAWBAN_HOME="$TMP/wf-trial" check "workflow store invariants & restore" "$APP" wf-trial
CLAWBAN_HOME="$TMP/wf-cutover" check "S5 cutover, Schema-2, Stop, Rearm, Rollback & 16-seed cuts" "$APP" wf-cutover
export CLAWBAN_HOME="$TMP/who"
WHY="take that from this program" check "an app without the hardened runtime is told no" no "$TMP/open/clawban" kill 1
CLAWBAN_HOME="$TMP/loads" check "an engine for development takes an app that may load any library" "$TMP/cs.disable-library-validation/clawban" kill 1
for right in get-task-allow cs.allow-dyld-environment-variables; do
    WHY="take that from this program" check "an app with $right is told no" no "$TMP/$right/clawban" kill 1
done
ENGINE="$TMP/link/clawban-engine" CLAWBAN_HOME="$TMP/linked" check "started by a link, the engine still knows its own app" "$APP" kill 1
ENGINE="$TMP/link/clawban-engine" WHY="take that from this program" check "and not the one beside the link" no "$TMP/link/clawban" kill 1
MallocLargeCache=0 check "what a program was started with is closed, and what it starts isn't told how macOS keeps memory" "$APP" begins 99</dev/null
# How it begins, refuses and ends, and that it quits at once while somebody outside doesn't answer. And whom it listens to, by who signed them.
scripts/engine/trial/check.py --built || failed=1
# In the longest folder that the workflow gives it, 75 letters, its sockets have the 103 that macOS takes. With one letter more it doesn't begin.
long="$TMP/$(printf '%080d' 0)" && long="${long:0:75}" && mkdir "$long" "${long}0" || exit 1
SIGNED_IN="$long" scripts/pack/signed.sh --built || failed=1
WHY="too long for a socket" check "one letter more is too long for it" says_no "${long}0"
exit $failed
