#!/bin/bash
# Builds the iPhone app and its UI tests for the simulator. Blood's controller and renderer come from the released `ui`
# package in Blood's cache; nothing of them is copied here.
set -euo pipefail
cd "$(dirname "$0")/.."
hash=$(awk '/name: "ui"$/ { ours = 1 } ours && /hash:/ { gsub(/.*blake3:|"/, ""); print; exit }' package.lock)
mkdir -p build/include
ln -sfn "$HOME/.cache/blood/pkgs/$hash" build/blood-ui
blood build crash.phone --emit staticlib --symbols --target ios-sim-arm64 --emit-header build/include/crash.h -o build/libcrash.a
xcodegen generate --quiet --spec phone/project.yml
xcodebuild build-for-testing -project phone/Crash.xcodeproj -scheme Crash -destination 'generic/platform=iOS Simulator' \
    -derivedDataPath build/DD > build/xcode.log 2>&1 || { grep -E 'error|warning:' build/xcode.log | sort -u; exit 1; }
