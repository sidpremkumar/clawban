#!/bin/bash
# The guard beside an app without a window (trial/), in a folder in /tmp: it opens the app again after a bug and after a crash, and not after somebody ended it.
# Every wait is for something that is written or gone, so a busy Mac only makes it slower. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
scripts/facts.py build ${1:+"$1"} recover || exit 1
T="$(cd "$(mktemp -d "${LAB_ON:-/tmp}/clawban-recover.XXXXXX")" && pwd -P)" && [ -n "$T" ] || exit 1
export HOME="$T/home" CLAWBAN_HOME="$T/data" CLAWBAN_REOPEN="$T/opens" app="$T/Lab.app/Contents/MacOS/clawban"
failed=0
no() { echo "FAIL  $1"; failed=1; }
# until_so WHAT...: a minute at most.
until_so() { for _ in $(seq 1200); do "$@" && return; sleep 0.05; done; no "a minute went by without: $*"; }
none() { ! pgrep -f "^$app$1" >/dev/null; }
# Without its folder no guard opens anything any more.
ended() { for one in $(pgrep -f "^$app$"); do kill -9 "$one"; done; none ""; }
clears() { rm -rf "$CLAWBAN_HOME"; until_so ended; }
trap 'clears; rm -rf "$T"' EXIT
mkdir -p "$HOME" "${app%/*}" && cp build/recover-trial "$app" || exit 1
printf '<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>dev.clawban.blood.lab</string><key>CFBundleExecutable</key><string>clawban</string></dict></plist>\n' >"$T/Lab.app/Contents/Info.plist"
codesign --force --options runtime --sign - "$T/Lab.app" 2>/dev/null || exit 1
# macOS opens it again in the real one. The guard waits for this, so once the guard is gone the log tells whether it was asked.
printf '#!/bin/bash\necho again >>"$HOME/log"; echo "$NEXT" >"$HOME/does"\n"${@: -1}/Contents/MacOS/clawban" &\n' >"$T/opens"; chmod +x "$T/opens"
log() { tr '\n' ';' <"$HOME/log"; }
says() { [[ "$(log)" == *"$1" ]]; }
ends() { if [ "$(log)" = "$2" ]; then echo "ok    $1"; else no "$1: $(log) instead of $2"; fi; }
begins() { clears; mkdir -m 700 "$CLAWBAN_HOME" "$CLAWBAN_HOME/recovery"; : >"$HOME/log"; echo "$1" >"$HOME/does"; "$app" 2>"$T/bug" & one=$!; }

NEXT=up; export NEXT; begins traps; wait $one 2>/dev/null
until_so says "is up;"; until_so none ""; [ -s "$T/bug" ] || no "it has no bug"; ends "a bug: its guard opens it again" "opens;again;opens;is up;"
# By a signal as a bug in native code sends it.
for signal in SEGV BUS ABRT TRAP; do
    NEXT="traps stands"; begins "$NEXT"; until_so says "stands;"; kill -$signal $one; wait $one 2>/dev/null
    until_so says "again;opens;stands;"; until_so none " guard .* $one$"; ends "a crash with SIG$signal: its guard opens it again, once" "opens;stands;again;opens;stands;"
done
# By force and as macOS does it, after its engine had a bug: only once the guard passed that on, so that it sees the end.
for signal in KILL TERM; do
    begins "traps stands forced"; until_so says "stands;"; until_so test -s "$T/bug"; kill -$signal $one; wait $one 2>/dev/null
    until_so none " guard .* $one$"; ends "ended with SIG$signal after a bug of its engine's: nobody opens it again" "opens;stands;"
done
echo "      exit $failed"
exit $failed
