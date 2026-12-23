#!/bin/bash
# Starts the installed app with simctl, has a UI test type, add and open a card, and saves what the simulator shows:
# scripts/proof.sh <simulator id> <folder>. Run scripts/uitest.sh build first.
set -euo pipefail
cd "$(dirname "$0")/.."
sim=$1 out=$2
xcrun simctl install "$sim" build/DD/Build/Products/Debug-iphonesimulator/BloodSpike.app
xcrun simctl launch --terminate-running-process "$sim" com.sidpremkumar.clawban.ios.bloodspike
rm -f build/ui.log
scripts/uitest.sh "$sim" ProofTests & test=$!
for name in typing list card; do
    until grep -qs "picture $name" build/ui.log; do kill -0 $test || exit 1; sleep 0.2; done
    sleep 1
    xcrun simctl io "$sim" screenshot "$out/$name.png" 2> /dev/null
done
wait $test
