#!/bin/bash
# CPU and memory of one scene in the real window, for 60 seconds from its fifth: cost.sh OUT_DIR SCENE [SECONDS]
# SCENE: idle, hidden, scroll, spinner, spinner-calm, spinner-layer, spinner-hidden, spinner-layer-hidden; or start.
# Says SPOILED when the user's events or another window got in.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$1" scene="$2" seconds="${3:-60}"
mkdir -p "$out"
for tool in usage start; do
    [ "$out/$tool" -nt "$here/$tool.swift" ] || swiftc -O "$here/$tool.swift" -o "$out/$tool"
done
program="$("$here/bundle.sh" "$out")/Contents/MacOS/screen"
[ "$scene" != start ] || exec "$out/start" "$program" 5

script="$out/$scene.drive"
case "$scene" in
    *hidden) echo "wait 2000"$'\n'"hide" ;;
    scroll) echo "wait 4000"; for ((i = 0; i <= seconds / 20; i++)); do echo "wheel 280 400 20 1200"$'\n'"wheel 280 400 -20 1200"; done ;;
    *) echo "say left alone" ;;
esac > "$script"
case "$scene" in idle | hidden | scroll) app=chat ;; *) app="${scene%-hidden}" ;; esac
SCREEN_OUT="$out" SCREEN_DRIVE="$script" "$program" "$app" 2> "$out/$scene.log" & pid=$!
trap 'kill $pid' EXIT
sleep 5
server="$(pgrep -x WindowServer)"
clock() { ps -o time= -p "$server" | awk -F'[:.]' '{ print ($1 * 60 + $2) * 100 + $3 }'; }
before="$(clock)"
echo "$scene, $("$out/usage" $pid "$seconds")"
echo "  the window server meanwhile, for every app: $(awk "BEGIN { printf \"%.1f\", ($(clock) - $before) / $seconds }")%"
/usr/bin/footprint -p $pid | grep -i -m1 footprint || true
grep SPOILED "$out/$scene.log" || true
