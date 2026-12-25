#!/bin/bash
# The guard beside an app without a window (trial/), in a folder in /tmp: it opens the app again after a bug and after a crash, and not after somebody ended it.
# Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
scripts/facts.py build ${1:+"$1"} recover || exit 1
T="$(cd "$(mktemp -d "${LAB_ON:-/tmp}/clawban-recover.XXXXXX")" && pwd -P)" && [ -n "$T" ] || exit 1
# all SIGNAL: ends each app of this lab; its guard ends by itself.
all() { for one in $(pgrep -f "^$app$"); do kill "-$1" "$one"; done; }
trap 'all KILL; rm -rf "$T"' EXIT
export HOME="$T/home" CLAWBAN_HOME="$T/data" CLAWBAN_REOPEN="$T/opens" app="$T/Lab.app/Contents/MacOS/clawban"
mkdir -p "$HOME" "${app%/*}" && cp build/recover-trial "$app" || exit 1
printf '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>dev.clawban.blood.lab</string><key>CFBundleExecutable</key><string>clawban</string></dict></plist>\n' >"$T/Lab.app/Contents/Info.plist"
codesign --force --options runtime --sign - "$T/Lab.app" 2>/dev/null || exit 1
# macOS opens it again in the real one.
printf '#!/bin/bash\n"${@: -1}/Contents/MacOS/clawban" &\n' >"$T/opens"; chmod +x "$T/opens"
failed=0
log() { tr '\n' ';' <"$HOME/log"; }
# The app that is opened again is on its own, so its words may come a moment later.
settles() { for _ in $(seq 100); do [[ "$(log)" == *"$1"* ]] && return; sleep 0.05; done; }
ends() { if [ "$(log)" = "$2" ]; then echo "ok    $1"; else echo "FAIL  $1: $(log) instead of $2"; failed=1; fi; }
begins() { rm -rf "$CLAWBAN_HOME"; mkdir -m 700 "$CLAWBAN_HOME" "$CLAWBAN_HOME/recovery"; : >"$HOME/log"; echo "$1" >"$HOME/does"; "$app" 2>"$T/bug" & one=$!; }

# The bug comes at once, so the next start reads what `opens` puts there before it.
sed -i '' '1a\
echo up >"$HOME/does"
' "$T/opens"
begins traps; wait $one 2>/dev/null; settles "is up"; [ -s "$T/bug" ] && ends "a bug, and its guard opens it again" "opens;opens;is up;" || { echo "FAIL  it has no bug"; failed=1; }
sed -i '' 2d "$T/opens"

# Ended while it is well: by a signal as a bug in native code sends it, or by force and as macOS does it, after its engine had a bug. That only once the guard has read of it, so that it sees the end.
stopped() {
    begins "traps stands ${2:-}"
    settles "stands"; for _ in $(seq 200); do [ -z "${2:-}" ] || [ -s "$T/bug" ] && break; sleep 0.05; done; kill "-$1" $one; wait $one 2>/dev/null
}
for signal in SEGV BUS ABRT TRAP; do
    stopped $signal; settles "stands;opens;stands"; ends "a crash with SIG$signal: its guard opens it again, once" "opens;stands;opens;stands;"; all KILL
done
for signal in KILL TERM; do stopped $signal forced; sleep 1; ends "ended with SIG$signal after a bug of its engine's: nobody opens it again" "opens;stands;"; done
echo "      exit $failed"
exit $failed
