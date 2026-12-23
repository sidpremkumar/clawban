#!/bin/bash
# CPU, memory and start time of the trial board and of the Rust port's (Rune) in its Workbench, taking turns:
#   usage.sh OUT_DIR WORKBENCH_BINARY      about twelve minutes; leave the windows uncovered and the mouse alone
# Both show a 2,000-card column in a 1400 x 900 window and get the same events from usage.swift.
# Build both first: blood build, and in rust/ cargo build --release -p clawban-workbench
# BUSY counts the 5-second samples in which something was compiling on this Mac.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)" rune=("$2" --scene board_spike/huge --size 1400x900)
for tool in usage shot; do swiftc -O "$here/$tool.swift" -o "$out/$tool"; done
app="$("$here/bundle.sh" "$out")/Contents/MacOS/board"
blood=("$app" long)
printf 'wait 1000\nwin Board trial\nsize 1400 900\nwait 600000\n' > "$out/size.txt"
printf 'wait 1000\nwin Page trial\nsize 1400 900\nwait 600000\n' > "$out/page.txt"
export BOARD_DRIVE="$out/size.txt" BOARD_OUT="$out"
busy() { ps -axo args | grep -cE '^[^ ]*(rustc|cargo|clang|swift-frontend) |^([^ ]*/)?blood (build|test|check|lint)' || true; }

# measure NAME TITLE SECONDS ACTION COMMAND..
measure() {
    local name="$1" title="$2" seconds="$3" action="$4" n=0
    shift 4
    echo "== $name, $seconds s"
    rm -f "$out/$name.log"
    SHOT="$out/$name.png" TITLE="$title" "$out/usage" run "$out/$name.log" 3 "$seconds" "$action" -- "$@" &
    local pid=$!
    while kill -0 $pid 2>/dev/null; do [ "$(busy)" = 0 ] || n=$((n + 1)); sleep 5; done
    wait $pid
    echo "BUSY $n"
}

for i in 1 2 3; do
    echo "== CPU a frame, headless, round $i"
    env -u BOARD_DRIVE "$app" bench 2>&1 | grep -v wall
    env -u BOARD_DRIVE "$app" flat-out 2>&1 | grep -v wall
    "$2" board-frames 20 2>&1 | grep '^rune'
done
echo "== start, Blood"; env -u BOARD_DRIVE "$out/usage" start 5 -- "${blood[@]}"
echo "== start, Rune"; "$out/usage" start 5 -- "${rune[@]}"
for scene in idle:60:none hidden:60:hide scroll:30:roll drag:30:drag; do
    IFS=: read -r name seconds action <<< "$scene"
    b="$action" r="$action"
    [ "$action" = roll ] && b=roll:130,400 r=roll:640,400
    [ "$action" = drag ] && b=drag:100,130,130 r=drag:340,141,640
    measure "$name-blood" "Board trial" "$seconds" "$b" "${blood[@]}"
    measure "$name-rune" "Clawban Workbench" "$seconds" "$r" "${rune[@]}"
done
BOARD_DRIVE="$out/page.txt" measure web-blood "Page trial" 60 none "$app" page
