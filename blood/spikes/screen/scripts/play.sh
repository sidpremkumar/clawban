#!/bin/bash
# Runs the built app with a script of events, and prints what the app logged: play.sh SCENE SCRIPT OUT_DIR
# SCENE is chat or fields. The script's "shot" and "ax" lines put pictures and accessibility trees in OUT_DIR.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
scene="$1" script="$2" out="$3"
mkdir -p "$out"
for tool in shot ax; do
    [ "$out/$tool" -nt "$here/$tool.swift" ] || swiftc -O "$here/$tool.swift" -o "$out/$tool"
done
app="$("$here/bundle.sh" "$out")"
SCREEN_OUT="$out" SCREEN_DRIVE="$script" "$app/Contents/MacOS/screen" "$scene" 2>&1 | tee "$out/$(basename "$script" .txt).log"
