#!/bin/bash
# CPU, memory and start time of the chat, by the board trial's method, about twelve minutes: usage.sh OUT_DIR [WORKBENCH]
# A 1400 x 900 window with 2,000 messages. Build first with blood build --release. Leave the window uncovered and the
# keyboard and mouse alone. WORKBENCH is the Rust port's, for its own chat with a tool running (kit/chat):
#   cd rust && cargo build --release -p clawban-workbench
# ONLY="idle hidden" measures just those scenes.
# BUSY counts the 5-second samples in which something was compiling, SPOILED what the user or another window did.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)" workbench="${2:-}"
for tool in usage shot; do swiftc -O "$here/$tool.swift" -o "$out/$tool"; done
app="$("$here/bundle.sh" "$out")/Contents/MacOS/screen"
printf 'size 1400 900\n' > "$out/size.txt"
export SCREEN_DRIVE="$out/size.txt" SCREEN_OUT="$out"
busy() { ps -axo args | grep -cE '^[^ ]*(rustc|cargo|clang|swift-frontend|xcodebuild) |^([^ ]*/)?blood (build|test|check|lint)' || true; }

# measure NAME TITLE SECONDS ACTION COMMAND..
measure() {
    local name="$1" title="$2" seconds="$3" action="$4" n=0
    shift 4
    [[ -z "${ONLY:-}" || " $ONLY " == *" $name "* ]] || return 0
    echo "== $name, $seconds s"
    rm -f "$out/$name.log"
    SHOT="$out/$name.png" FOOTPRINT="$out/$name.footprint" TITLE="$title" "$out/usage" run "$out/$name.log" 3 "$seconds" "$action" -- "$@" &
    local pid=$!
    while kill -0 $pid 2>/dev/null; do [ "$(busy)" = 0 ] || n=$((n + 1)); sleep 5; done
    wait $pid
    echo "BUSY $n, SPOILED $(grep -c SPOILED "$out/$name.log" || true)"
}

if [[ -z "${ONLY:-}" ]]; then
    echo "== start"
    rm -f "$out/start.log"
    START_LOG="$out/start.log" SCREEN_DRIVE=/dev/null "$out/usage" start 5 -- "$app" chat
    cat "$out/start.log"
fi
measure spinner "Chat trial" 60 none "$app" spinner
measure spinner-calm "Chat trial" 60 none "$app" spinner-calm
measure spinner-layer "Chat trial" 60 none "$app" spinner-layer
measure idle "Chat trial" 60 none "$app" chat
measure hidden "Chat trial" 60 hide "$app" chat
measure spinner-hidden "Chat trial" 60 hide "$app" spinner
measure scroll "Chat trial" 30 roll:640,400 "$app" chat
if [ -n "$workbench" ]; then
    rune=("$workbench" --size 1400x900 --scene)
    measure rune-spinner "Clawban Workbench" 60 down:350,600,10 "${rune[@]}" kit/chat
    measure rune-spinner-hidden "Clawban Workbench" 60 down-hide:350,600,10 "${rune[@]}" kit/chat
fi
