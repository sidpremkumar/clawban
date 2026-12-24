#!/bin/bash
# Runs the app in a simulator, types and scrolls, and saves pictures: tests/proof.sh <simulator id> <folder>
set -euo pipefail
cd "$(dirname "$0")/.."
sim=$1 out=$2
./build-lib.sh iphonesimulator
xcodegen generate --quiet
: > build/ui.log
xcodebuild test -project BloodTrial.xcodeproj -scheme BloodTrial -destination "platform=iOS Simulator,id=$sim" \
    -derivedDataPath build/DD -parallel-testing-enabled NO > build/ui.log 2>&1 & test=$!
for name in typing added scrolled; do
    until grep -q "PICTURE $name" build/ui.log; do kill -0 $test || { grep -E 'error:' build/ui.log; exit 1; }; sleep 0.2; done
    sleep 1
    xcrun simctl io "$sim" screenshot "$out/$name.png" 2> /dev/null
done
wait $test || { grep -E 'error:' build/ui.log; exit 1; }
grep -E "^Test Case.*passed" build/ui.log
