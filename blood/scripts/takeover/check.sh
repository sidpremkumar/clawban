#!/bin/bash
# An app without a window (trial/) takes the place of an older one of its kind and goes back again, in a folder in /tmp: every way that can end,
# and then with a kill at any moment, after which one whole app has to be at the place each time. Usage: check.sh [--built] [KILLS]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
if [ "${1:-}" = --built ]; then shift; else
    mkdir -p build/db
    nice "${BLOOD:-$HOME/.blood/bin/blood}" --db build/db/build build takeover.trial.main -o build/takeover-trial || exit 1
fi
kills="${1:-60}"
T="$(cd "$(mktemp -d "${LAB_ON:-/tmp}/clawban-takeover.XXXXXX")" && pwd -P)" && [ -n "$T" ] || exit 1
sleepers=()
trap 'for one in "${sleepers[@]:-}"; do [ -z "$one" ] || kill "$one" 2>/dev/null; done; rm -rf "$T"' EXIT
export HOME="$T/home"; mkdir "$HOME" "$T/programs" || exit 1
failed=0 id=dev.clawban.blood.lab place="$T/lab/apps/Clawban.app" ready="$T/lab/updates/ready-1"
staged="$ready/unpacked/Clawban.app" kept="$T/lab/apps/.clawban-update/kept" bin=Contents/MacOS
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; failed=1; }

# The other programs: an engine that stays, and one for agents that gives back each line.
cp build/takeover-trial "$T/programs/clawban"
echo '#include <unistd.h>
int main(void) { sleep(30); return 0; }' >"$T/stays.c"
echo '#include <stdio.h>
int main(void) { char line[99]; while (fgets(line, 99, stdin)) { fputs(line, stdout); fflush(stdout); } return 0; }' >"$T/answers.c"
for one in clawban-engine:stays clawban-mcp-server:stays clawban-mcp:answers clawban-rex-hook:answers; do clang -arch arm64 -mmacosx-version-min=15.0 "$T/${one#*:}.c" -o "$T/programs/${one%%:*}" || exit 1; done
made() { PACK_ID="${4:-$id}" PACK_VERSION="0.1.$2" PACK_BUILD="20261224000$2" pack/pack.sh "$T/$1.app" --built "$T/programs" >"$T/said" 2>&1 || { cat "$T/said"; exit 1; }; }
made old 1; made new 2; made newer 3; made other 1 "" dev.clawban.blood.other

build() { local n; n="$(plutil -extract CFBundleVersion raw "$1/Contents/Info.plist" 2>/dev/null)" && codesign --verify --deep --strict "$1" 2>/dev/null && echo "${n#20261224000}" || echo broken; }
lays() { rm -rf "$T/lab" "$HOME/log" "$HOME/does1"; mkdir -p "$T/lab/apps" "$ready/unpacked" && cp -Rc "$T/$1.app" "$place" && cp -Rc "$T/$2.app" "$staged" && touch "$HOME/log" "$T/lab/updates/staged-bundle.json"; }
begins() { ${run:-} "$staged/$bin/clawban" --apply-update --wait "${wait:-0}" --dest "${dest:-$place}" --staged "$staged" --ready-dir "$ready" --exe-rel $bin/clawban --version 0.1.2 --sha256 ab --updates "$T/lab/updates" "$@" -- --old-word; }
log() { sed 's/^20261224000//' "$HOME/log" | tr '\n' ';'; }
# ends WHAT CODE PLACE KEPT LOG: how it went.
ends() {
    local has="$code $(build "$place") $([ -e "$kept" ] && build "$kept" || echo -) $(log)" wants="$2 $3 $4 $5"
    if [[ "$has" == $wants ]]; then ok "$1"; else no "$1: $has instead of $wants"; fi
}
# The app that it opens at the end is on its own, so its words may come a moment later.
settles() { for _ in $(seq 40); do [[ "$(log)" == *"$1"* ]] && return; sleep 0.05; done; }
plays() { echo "$1" >"$HOME/does2"; shift; begins "$@"; code=$?; }

lays old new; plays up --relaunch; ends "it takes the older app's place, and keeps that" 0 2 1 "2 opens;2 is up;"
[ ! -e "$ready" ] && [ ! -e "$T/lab/updates/staged-bundle.json" ] && [ ! -e "$T/lab/updates/apply-error.json" ] && ok "the updater's folder is cleared" || no "the updater's folder isn't cleared"
echo well >"$HOME/does2"; "$place/$bin/clawban"; code=$?; ends "ten good minutes later the older one goes" 0 2 - "2 opens;2 is up;2 opens;2 is up;"
[ ! -e "$T/lab/apps/.clawban-update" ] && ok "and nothing is left beside the app" || no "something is left beside the app"
lays old new; plays up; ends "with the older app only quitting, it isn't opened" 0 2 1 ""
for way in dies hangs "engine dies" "engine hangs"; do
    lays old new; plays "$way" --relaunch; settles "1 is up"; ends "$way: the older one is back and open" 1 1 2 "2 opens;1 opens;*"
    grep -q '"kind":"replacement_crashed"' "$T/lab/updates/apply-error.json" && ok "$way: and the older one knows" || no "$way: the older one doesn't know"
    pgrep -f "^$T/lab" >/dev/null && no "$way: something still runs: $(pgrep -fl "^$T/lab")" || ok "$way: nothing of it runs any more"
done
lays old new; plays quits --relaunch; ends "quit before it was up: it stays" 0 2 1 "2 opens;"
"$place/$bin/clawban"; code=$?; ends "and opens the next time" 0 2 1 "2 opens;2 opens;"
lays old new; plays up; echo dies >"$HOME/does2"; "$place/$bin/clawban"; echo up >"$HOME/does2"; "$place/$bin/clawban"; code=$?; settles "1 is up"
ends "put in while quitting and then dead at its first start: the older one is back" 0 1 2 "2 opens;1 opens;1 is up;"

# An agent's own program out of the older bundle goes on, also once that is gone.
lays old new; mkfifo "$T/in"; "$place/$bin/clawban-mcp" <"$T/in" >"$T/out" & sleepers+=($!); exec 7>"$T/in"
answers() { echo "$1" >&7; for _ in $(seq 40); do grep -qx "$1" "$T/out" && return; sleep 0.05; done; return 1; }
answers one || no "the agent's program doesn't answer at all"
plays up --relaunch
answers two && ok "an agent's program from before still answers" || no "an agent's program from before is gone"
echo well >"$HOME/does2"; "$place/$bin/clawban"
answers three && [ ! -e "$kept" ] && ok "and still does when its bundle is gone" || no "it is gone with its bundle"
exec 7>&-
for name in clawban-engine clawban-mcp-server; do
    lays old new; "$place/$bin/$name" & sleepers+=($!); plays up --relaunch; settles "1 is up"; ends "$name of the older app still runs: nothing changes" 1 1 - "1 opens;1 is up;"; kill $!; wait $! 2>/dev/null
done
lays old new; echo hangs >"$HOME/does1"; "$place/$bin/clawban" & sleepers+=($!); sleep 0.3; wait=$! plays up --relaunch; ends "the older app doesn't quit: nothing changes, nothing opens" 1 1 - "1 opens;"; kill $!; wait $! 2>/dev/null

sleep 30 & sleepers+=($!); lays old new; wait=$! plays up --relaunch; ends "its number is another program's by now, so it has quit" 0 2 1 "2 opens;2 is up;"
lays old new; plays up; echo dies >"$HOME/does2"; "$place/$bin/clawban"; echo up >"$HOME/does2"
sed -i '' 's/"session":[0-9]*/"session":1/' "$T/lab/apps/.clawban-update/state.json"
"$place/$bin/clawban"; code=$?; ends "a start that ended with another login doesn't count" 0 2 1 "2 opens;2 opens;2 is up;"
lays old new; plays up; echo hangs >"$HOME/does2"; "$place/$bin/clawban" & sleepers+=($!); sleep 0.3; echo up >"$HOME/does2"
"$place/$bin/clawban"; code=$?; ends "a second one while the first comes up: nothing goes back" 0 2 1 "2 opens;2 opens;2 is up;"; kill $!; wait $! 2>/dev/null

# refuses WHAT: nothing is touched, nothing opens, and it says why.
refuses() { plays up --relaunch; ends "refused: $1" 1 "${2:-1}" - "2 says: *;"; }
lays other new; refuses "an app with another id"
lays newer new; refuses "a newer app" 3
lays old new; codesign --force --sign - --identifier "$id" "$place/$bin/clawban-mcp" 2>/dev/null; refuses "an app whose files aren't what was signed" broken
lays old new; mv "$T/lab/apps" "$T/lab/real" && ln -s "$T/lab/real" "$T/lab/apps"; refuses "a path that leads over a link"
lays old new; dest="$T/lab/apps/None.app" refuses "no app there"
lays old new; echo more >>"$staged/Contents/Resources/AppIcon.icns"; plays up --relaunch; settles "1 is up"; ends "an update with a changed file: the older app opens again" 1 1 - "1 opens;1 is up;"
lays old new; chmod 500 "$T/lab/apps"; plays up --relaunch; settles "1 is up"; ends "a folder it may not write to: the older app opens again" 1 1 - "1 opens;1 is up;"; chmod 700 "$T/lab/apps"
"$T/new.app/$bin/clawban" --stage-warm && ok "the first look at it does nothing" || no "--stage-warm fails"

# A kill at any moment, of the one that changes the apps or of both.
bad=0 seen=""
for i in $(seq "$kills"); do
    lays old new; [ $((i % 3)) = 0 ] && does=dies || does=up; echo $does >"$HOME/does2"
    run=exec begins --relaunch & one=$!; sleep "0.$(printf %03d $((RANDOM % 450)))"
    kill -9 $one 2>/dev/null; wait $one 2>/dev/null
    [ $((i % 2)) = 0 ] || for its in $(pgrep -f "^$place/$bin/clawban"); do kill -9 "$its"; done
    now="$(build "$place")"; seen="$seen$now"
    [ "$now" = 1 ] || [ "$now" = 2 ] || { bad=$((bad + 1)); echo "      a kill left: $now"; }
    # Whatever is there opens, or has the older one open.
    echo up >"$HOME/does2"; : >"$HOME/log"; "$place/$bin/clawban"; settles "is up"
    [[ "$(log)" == *"is up;"* ]] && [ "$(build "$place")" != broken ] || { bad=$((bad + 1)); echo "      after a kill nothing opens: $(log)"; }
done 2>/dev/null
[ $bad = 0 ] && ok "$kills kills, and each time one whole app was at the place and opened ($(tr -cd 1 <<<"$seen" | wc -c | tr -d ' ') times the older one)" || no "$bad of $kills kills left something else"
echo "      exit $failed"
exit $failed
