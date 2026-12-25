#!/bin/bash
# An app without a window (trial/) takes the place of an older one of its kind and goes back again, in a folder in /tmp: every way that can end,
# and then with a kill at any moment, after which one whole app has to be at the place each time. Usage: check.sh [--built] [KILLS]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin" built=""
if [ "${1:-}" = --built ]; then built=--built; shift; fi
scripts/facts.py build $built takeover || exit 1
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
lays() { rm -rf "$T/lab" "$HOME/log" "$HOME/does1"; mkdir -p "$T/lab/apps" "$ready/unpacked" && cp -Rc "$T/$1.app" "$place" && cp -Rc "$T/$2.app" "$staged" && touch "$HOME/log" "$T/lab/updates/staged-bundle.json"; rm -f "$HOME/took"; echo '{"version":2}' >"$HOME/outbox.json"; }
# has WHO WHAT: which build has the older app's messages now, "" for none, and then they are as they were.
has() {
    local theirs='{"version":2}'
    [ "$(sed 's/^20261224000//' "$HOME/took" 2>/dev/null)" = "${1:+$1 $theirs}" ] && { [ -n "$1" ] || [ "$(cat "$HOME/outbox.json")" = "$theirs" ]; } && ok "$2: messages ${1:-stay}" || no "$2: messages $(cat "$HOME/took" "$HOME/outbox.json" 2>&1)"
}
begins() { ${run:-} "$staged/$bin/clawban" --apply-update --wait "${wait:-0}" --dest "${dest:-$place}" --staged "$staged" --ready-dir "$ready" --exe-rel $bin/clawban --version 0.1.2 --sha256 ab --updates "$T/lab/updates" "$@" -- --old-word; }
knows() { grep -q '"kind":"mechanism_blocked"' "$T/lab/updates/apply-error.json" && ok "$1: and the older one knows" || no "$1: the older one doesn't know"; }
log() { sed 's/^20261224000//' "$HOME/log" | tr '\n' ';'; }
# ends WHAT CODE PLACE KEPT LOG: how it went.
ends() {
    local has="$code $(build "$place") $([ -e "$kept" ] && build "$kept" || echo -) $(log)" wants="$2 $3 $4 $5"
    if [[ "$has" == $wants ]]; then ok "$1"; else no "$1: $has instead of $wants"; fi
}
# The app that it opens at the end is on its own, so its words may come a moment later.
settles() { for _ in $(seq 100); do [[ "$(log)" == *"$1"* ]] && return; sleep 0.05; done; }
plays() { echo "$1" >"$HOME/does2"; shift; begins "$@"; code=$?; }

lays old new; plays up --relaunch; ends "it takes the older app's place, and keeps that" 0 2 1 "2 opens;2 is up;"; has 2 "taken"
[ ! -e "$ready" ] && [ ! -e "$T/lab/updates/staged-bundle.json" ] && [ ! -e "$T/lab/updates/apply-error.json" ] && ok "the updater's folder is cleared" || no "the updater's folder isn't cleared"
echo well >"$HOME/does2"; "$place/$bin/clawban"; code=$?; ends "ten good minutes later the older one goes" 0 2 - "2 opens;2 is up;2 opens;2 is up;"
[ ! -e "$T/lab/apps/.clawban-update" ] && ok "and nothing is left beside the app" || no "something is left beside the app"
lays old new; plays up; ends "with the older app only quitting, it isn't opened" 0 2 1 ""
for way in dies hangs "engine dies" "engine hangs"; do
    lays old new; plays "$way" --relaunch; settles "1 is up"; ends "$way: the older one is back and open" 1 1 2 "2 opens;1 opens;*"
    grep -q '"kind":"replacement_crashed"' "$T/lab/updates/apply-error.json" && ok "$way: and the older one knows" || no "$way: the older one doesn't know"
    has 1 "$way"
    pgrep -f "^$T/lab" >/dev/null && no "$way: something still runs: $(pgrep -fl "^$T/lab")" || ok "$way: nothing of it runs any more"
done
lays old new; plays quits --relaunch; ends "quit before it was up: it stays" 0 2 1 "2 opens;"; has "" "quit"
"$place/$bin/clawban"; code=$?; ends "and opens the next time" 0 2 1 "2 opens;2 opens;"; has "" "quit again"
for way in "late dies" "late hangs"; do lays old new; plays "$way" --relaunch; ends "$way: it was up, so nothing goes back" 1 2 1 "2 opens;2 says: *;"; done
lays old new; plays up; echo dies >"$HOME/does2"; "$place/$bin/clawban"; echo up >"$HOME/does2"; "$place/$bin/clawban"; code=$?; settles "1 is up"
ends "put in while quitting and then dead at its first start: the older one is back" 0 1 2 "2 opens;1 opens;1 is up;"

# An agent's own program out of the older bundle goes on, also once that is gone.
lays old new; mkfifo "$T/in"; "$place/$bin/clawban-mcp" <"$T/in" >"$T/out" & sleepers+=($!); exec 7>"$T/in"
answers() { echo "$1" >&7; for _ in $(seq 100); do grep -qx "$1" "$T/out" && return; sleep 0.05; done; return 1; }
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
lays old new; plays up; echo hangs >"$HOME/does2"; "$place/$bin/clawban" & sleepers+=($!); settles "2 opens"; sleep 0.3; echo up >"$HOME/does2"
"$place/$bin/clawban"; code=$?; ends "a second one while the first comes up: nothing goes back" 0 2 1 "2 opens;2 opens;2 is up;"; kill $!; wait $! 2>/dev/null

# The user opens the older app while the copy is looked at, which takes longer with a big file in it.
cp -Rc "$T/new.app" "$T/big.app"; mkfile -n 700m "$T/big.app/Contents/Resources/big"; codesign --force --options runtime --sign - "$T/big.app" 2>/dev/null
lays old big; echo hangs >"$HOME/does1"
(until [ -e "$kept/Contents/Info.plist" ]; do sleep 0.01; done; exec "$place/$bin/clawban") & sleepers+=($!)
plays up --relaunch; settles "1 opens"; ends "the older app is opened during the copy: nothing changes, and it stays open" 1 1 - "1 opens;"; knows "it"; kill -0 $! || no "it is gone"; kill $!; wait $! 2>/dev/null

# It is opened just when another one is about to put the older one back.
lays old new; plays up; echo dies >"$HOME/does2"; "$place/$bin/clawban"; echo up >"$HOME/does2"
/usr/bin/python3 -I -c 'import fcntl, sys, time; f = open(sys.argv[1]); fcntl.flock(f, fcntl.LOCK_EX); print("has it", flush=True); time.sleep(30)' "$T/lab/apps/.clawban-update/lock" >"$T/holds" & sleepers+=($!)
for _ in $(seq 200); do [ -s "$T/holds" ] && break; sleep 0.02; done
"$place/$bin/clawban"; code=$?; ends "opened while the older one is about to go back: it ends quietly" 0 2 1 "2 opens;"; kill $!; wait $! 2>/dev/null
chmod 400 "$T/lab/apps/.clawban-update/lock"; "$place/$bin/clawban"; code=$?; ends "but it opens where the lock can't be had at all" 0 2 1 "2 opens;2 opens;2 is up;"

# On its way back something is in the way: the new one stays, and nothing may say that the older one is back.
error="$T/lab/updates/apply-error.json" state="$T/lab/apps/.clawban-update/state.json"
untold() { [ ! -e "$error" ] && ok "$1: and no note about it stays" || no "$1: a note stays: $(cat "$error")"; }
told() { for _ in $(seq 200); do [ -s "$error" ] && return; sleep 0.01; done; no "no note was written at all"; }
# Until then it is this script itself, and a signal would have it clear the lab away.
is_there() { for _ in $(seq 200); do [[ "$(ps -o comm= -p "$1")" == "$place/"* ]] && return; sleep 0.01; done; no "it doesn't run at all"; }
# stuck: its first start died, and a program out of it runs that nobody may end.
stuck() { lays old new; plays up; echo dies >"$HOME/does2"; "$place/$bin/clawban"; : >"$HOME/log"; echo up >"$HOME/does2"; "$place/$bin/clawban-mcp-server" & holds=$!; sleepers+=($holds); is_there $holds; }
stuck; "$place/$bin/clawban"; code=$?; ends "a part of it still runs: the new one stays" 1 2 1 "2 says: *still running*;"; untold "still running"; kill $holds; wait $holds 2>/dev/null
stuck; "$place/$bin/clawban" & one=$!; told; sed -i '' 's/"is_up":false/"is_up":true/' "$state"; kill $holds; wait $holds 2>/dev/null; wait $one; code=$?
ends "it was up after all: the new one stays" 1 2 1 "2 says: *ended again*;"; untold "up after all"
stuck; kill $holds; wait $holds 2>/dev/null; chmod 500 "$T/lab/apps"; "$place/$bin/clawban"; code=$?; ends "the two can't change places: the new one stays" 1 2 1 "2 says: *can't go back*;"; untold "no change"; chmod 700 "$T/lab/apps"
for then in "goes back" "comes up"; do
    stuck; "$place/$bin/clawban" & one=$!; told; kill -9 $one; wait $one 2>/dev/null; kill $holds; wait $holds 2>/dev/null
    grep -q "didn't open. Your boards are as it left them." "$error" && [ "$(build "$place")" = 2 ] && ok "a kill between the note and the change: its words are true" || no "a kill between the note and the change: $(build "$place") $(cat "$error")"
    [ "$then" = "goes back" ] || sed -i '' 's/"session":[0-9]*/"session":1/' "$state"
    "$place/$bin/clawban"; code=$?; settles "is up"
    if [ "$then" = "goes back" ]; then ends "and the next start has the older one back" 0 1 2 "1 opens;1 is up;"; grep -q replacement_crashed "$error" && ok "which reads it" || no "which has nothing to read"
    else ends "and one that comes up stays" 0 2 1 "2 opens;2 is up;"; untold "comes up"; fi
done 2>/dev/null

# The note about the two can't be read.
lays old new; plays up; echo "{" >"$state"; "$place/$bin/clawban"; code=$?; ends "a note that can't be read: nothing goes yet" 0 2 1 "2 opens;2 is up;"; has "" "unreadable"
rm "$T/holds"; echo well >"$HOME/does2"; /usr/bin/python3 -I -c 'import fcntl, sys, time; f = open(sys.argv[1], "a"); fcntl.flock(f, fcntl.LOCK_EX); print("has it", flush=True); time.sleep(30)' "$T/lab/apps/.clawban-update/lock" >"$T/holds" & sleepers+=($!)
for _ in $(seq 200); do [ -s "$T/holds" ] && break; sleep 0.02; done
"$place/$bin/clawban"; has "" "unreadable, and another one has the lock"; [ -e "$state" ] && ok "and it stays" || no "it went without the lock"; kill $!; wait $! 2>/dev/null
: >"$HOME/log"; "$place/$bin/clawban"; code=$?; ends "ten good minutes later it goes, with the older app" 0 2 - "2 opens;2 is up;"; has 2 "unreadable, but well"

# Another update came in by itself before this one was ever up.
lays old new; plays up; rm -rf "$place"; cp -Rc "$T/newer.app" "$place"; echo well >"$HOME/does3"; "$place/$bin/clawban"; code=$?; ends "a note about two other apps goes once this one is well" 0 3 - "3 opens;3 is up;"

# A bug in a start with recover's guard beside it, which opens the app again. macOS does that in the real one.
printf '#!/bin/bash\n"${@: -1}/%s/clawban" &\n' "$bin" >"$T/opens"; chmod +x "$T/opens"
lays old new; plays up; echo traps >"$HOME/does2"; CLAWBAN_REOPEN="$T/opens" "$place/$bin/clawban" 2>"$T/bug"; code=$?; settles "1 is up"
[ $code != 0 ] && [ -s "$T/bug" ] || no "it has no bug"; code=0; ends "a bug at its first start, and its guard opens it again: the older one is back" 0 1 2 "2 opens;1 opens;1 is up;"

# Ended while it is well: by a signal as a bug in native code sends it, or by force and as macOS does it, after its engine had a bug. That only once the guard has read of it, so that it sees the end.
recovery="$HOME/Library/Application Support/Clawban-BloodDev/recovery"
stopped() {
    lays new new; rm -rf "$recovery"; echo "traps stands ${2:-}" >"$HOME/does2"; CLAWBAN_REOPEN="$T/opens" "$place/$bin/clawban" 2>"$T/bug" & one=$!
    settles "2 stands"; for _ in $(seq 200); do [ -z "${2:-}" ] || [ -s "$T/bug" ] && break; sleep 0.05; done; kill "-$1" $one; wait $one 2>/dev/null; code=0
}
for signal in SEGV BUS ABRT TRAP; do
    stopped $signal; settles "2 stands;2 opens;2 stands"; ends "a crash with SIG$signal: its guard opens it again, once" 0 2 - "2 opens;2 stands;2 opens;2 stands;"
    for its in $(pgrep -f "^$place/$bin/clawban$"); do kill -9 "$its"; done
done
for signal in KILL TERM; do stopped $signal forced; sleep 1; ends "ended with SIG$signal after a bug of its engine's: nobody opens it again" 0 2 - "2 opens;2 stands;"; done

# refuses WHAT: nothing is touched, nothing opens, it says why, and the older app will know.
refuses() { plays up --relaunch; ends "refused: $1" 1 "${2:-1}" - "2 says: *;"; knows "$1"; }
lays other new; refuses "an app with another id"
lays newer new; refuses "a newer app" 3
lays old new; codesign --force --sign - --identifier "$id" "$place/$bin/clawban-mcp" 2>/dev/null; refuses "an app whose files aren't what was signed" broken
lays old new; mv "$T/lab/apps" "$T/lab/real" && ln -s "$T/lab/real" "$T/lab/apps"; refuses "a path that leads over a link"
lays old new; dest="$T/lab/apps/None.app" refuses "no app there"
lays old new; ln -s "$T/lab/updates" "$T/lab/link"; plays up --relaunch --updates "$T/lab/link"; ends "refused: a folder for updates that is a link" 1 1 - "2 says: *;"; [ ! -e "$T/lab/updates/apply-error.json" ] && ok "and nothing is written there" || no "something is written there"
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
