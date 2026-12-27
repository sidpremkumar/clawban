#!/bin/bash
# The guard beside an app without a window (trial/), in a folder in /tmp: it opens the app again after a bug and after a crash, and not after somebody ended it.
# Every wait is for something that is written or gone, so a busy Mac only makes it slower. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
scripts/facts.py build ${1:+"$1"} recover || exit 1
T="$(cd "$(mktemp -d "${LAB_ON:-/tmp}/clawban-recover.XXXXXX")" && pwd -P)" && [ -n "$T" ] || exit 1
export HOME="$T/home" CLAWBAN_HOME="$T/data" CLAWBAN_REOPEN="$T/opens" in="$T/Lab.app/Contents/MacOS"
# macOS writes a report of each crash below, under this name: it says that nothing of the user's Clawban crashed.
app="$in/crash-on-purpose"
failed=0
no() { echo "FAIL  $1"; failed=1; }
# until_so WHAT...: a minute at most.
until_so() { for _ in $(seq 1200); do "$@" && return; sleep 0.05; done; no "a minute went by without: $*"; }
# none [PID]: no program of the lab runs, or with PID not the guard of that one.
none() { ! pgrep -f "^$in/${1:+clawban-guard .* $1\$}" >/dev/null; }
# Without its folder no guard opens anything any more.
ended() { for one in $(pgrep -f "^$app$"); do kill -9 "$one"; done; none; }
clears() { rm -rf "$CLAWBAN_HOME"; until_so ended; }
trap 'clears; rm -rf "$T"' EXIT
mkdir -p "$HOME" "$in" && cp build/recover-trial "$app" && cp build/clawban-guard "$in/" || exit 1
printf '<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>dev.clawban.blood.lab</string><key>CFBundleExecutable</key><string>crash-on-purpose</string></dict></plist>\n' >"$T/Lab.app/Contents/Info.plist"
codesign --force --options runtime --sign - "$in/clawban-guard" "$T/Lab.app" 2>/dev/null || exit 1
# macOS opens it again in the real one. The guard waits for this, so once the guard is gone the log tells whether it was asked. Not after this check is
# gone: ended by force (a timeout, a cancelled run), it has no trap left to clear the folder, and a trial that stands would crash and be opened for good.
export LAB_CHECK=$$
printf '#!/bin/bash\nkill -0 "$LAB_CHECK" 2>/dev/null || exit 0\necho again >>"$HOME/log"; echo "$NEXT" >"$HOME/does"\n"${@: -1}/Contents/MacOS/crash-on-purpose" &\n' >"$T/opens"; chmod +x "$T/opens"
log() { tr '\n' ';' <"$HOME/log"; }
says() { [[ "$(log)" == *"$1" ]]; }
ends() { if [ "$(log)" = "$2" ]; then echo "ok    $1"; else no "$1: $(log) instead of $2"; fi; }
begins() { clears; mkdir -m 700 "$CLAWBAN_HOME" "$CLAWBAN_HOME/recovery"; : >"$HOME/log"; echo "$1" >"$HOME/does"; "$app" 2>"$T/bug" & one=$!; }

NEXT=up; export NEXT; begins traps; wait $one 2>/dev/null
until_so says "is up;"; until_so none; [ -s "$T/bug" ] || no "it has no bug"; ends "a bug: its guard opens it again" "opens;again;opens;is up;"
# By a signal as a bug in native code sends it.
for signal in SEGV BUS ABRT TRAP; do
    NEXT="traps stands"; begins "$NEXT"; until_so says "stands;"; kill -$signal $one; wait $one 2>/dev/null
    until_so says "again;opens;stands;"; until_so none $one; ends "a crash with SIG$signal: its guard opens it again, once" "opens;stands;again;opens;stands;"
done
# By force and as macOS does it, after its engine had a bug: only once the guard passed that on, so that it sees the end.
for signal in KILL TERM; do
    begins "traps stands forced"; until_so says "stands;"; until_so test -s "$T/bug"; kill -$signal $one; wait $one 2>/dev/null
    until_so none $one; ends "ended with SIG$signal after a bug of its engine's: nobody opens it again" "opens;stands;"
done
# What the app has open isn't the guard's: it outlives the app, and a lock it kept would shut out the copy that it opens.
begins "traps stands" 7<"$T/opens"; until_so says "stands;"
guard="$(pgrep -f "^$in/clawban-guard .* $one\$")"
if [ -n "$(lsof -a -p "$one" -d 7 -t)" ] && [ -n "$guard" ] && [ -z "$(lsof -a -p "$guard" -d 7 -t)" ]; then echo "ok    the guard has a name of its own, and nothing that the app had open"; else no "the guard isn't there, or has what the app had open"; fi
# Once this check is gone, nothing opens the app again.
clears; : >"$HOME/log"; (exit 0) & gone=$!; wait $gone
LAB_CHECK=$gone "$T/opens" "$T/Lab.app"; sleep 1
if [ ! -s "$HOME/log" ] && none; then echo "ok    once the check is gone, nobody opens the app again"; else no "the app was opened again after the check was gone: $(log)"; fi
echo "      exit $failed"
exit $failed
