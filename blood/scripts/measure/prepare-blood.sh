#!/bin/bash
# Makes the Blood app the checkpoint measures, in OUT: prepare-blood.sh OUT
#   Blood two screens.app   scripts/scenes/, as a release build. Opened without $MEASURE_SCENE it lists its scenes
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$(mkdir -p "${1:?usage: prepare-blood.sh OUT}" && cd "$1" && pwd)"
"$root/scripts/facts.py" busy || exit 1  # says what a build would spoil
export PATH="$PATH:$HOME/.blood/bin"
cd "$root"
mkdir -p build
blood --db build/db/build build scenes.main --release -o build/scenes-release

app="$out/Blood two screens.app"
rm -rf "${out:?}/Blood two screens.app"
mkdir -p "$app/Contents/MacOS"
cp build/scenes-release "$app/Contents/MacOS/blood-two-screens"
plist="$app/Contents/Info.plist"
plutil -create xml1 "$plist"
set_key() { plutil -replace "$1" "$2" "$3" "$plist"; }
set_key CFBundleIdentifier -string dev.clawban.blood.two-screens
set_key CFBundleName -string "Blood two screens"
set_key CFBundleExecutable -string blood-two-screens
set_key CFBundlePackageType -string APPL
set_key NSHighResolutionCapable -bool true
# 3a and 3b each take their word out here once their screen is real; empty when both are.
stand_ins=""
[ -z "$stand_ins" ] || set_key MeasuredStandIns -string "$stand_ins"
# Figures of a build with changes that aren't in the commit must say so.
changed="$([ -z "$(git status --porcelain -- .)" ] || echo ", changed since")"
set_key MeasuredSource -string "scenes at $(git rev-parse --short HEAD)$changed, $(blood --version | cut -d' ' -f1,2)${stand_ins:+, stand-ins: $stand_ins}"
# Without the hardened runtime, as probe.m is loaded into it.
codesign --force --sign - "$app" 2>/dev/null
codesign --verify "$app"
echo "$app"
