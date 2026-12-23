#!/bin/bash
# Opens the app, leaves it alone, and prints its CPU over 60 seconds and its memory at the start and after 5 minutes:
# idle.sh OUT_DIR [SECONDS, 300]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$1" total="${2:-300}"
mkdir -p "$out"
swiftc -O "$here/usage.swift" -o "$out/usage"
app="$("$here/bundle.sh" "$out")"
"$app/Contents/MacOS/screen" chat & pid=$!
trap 'kill $pid' EXIT
sleep 5
read -r cpu0 mem0 wake0 <<< "$("$out/usage" $pid)"
sleep 60
read -r cpu1 mem1 wake1 <<< "$("$out/usage" $pid)"
sleep $((total - 65))
read -r cpu2 mem2 _ <<< "$("$out/usage" $pid)"
awk "BEGIN { printf \"idle for 60 s: %.1f ms of CPU, %.3f%% of one core, %d wakeups\n\", $cpu1 - $cpu0, ($cpu1 - $cpu0) / 600, $wake1 - $wake0 }"
echo "opening it took $cpu0 ms of CPU; memory $mem0 MB at 5 s, $mem1 MB at 65 s, $mem2 MB at $total s"
