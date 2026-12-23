#!/bin/bash
# Memory and CPU on a booted simulator, in about a minute: scripts/measure.sh <simulator id>
# Builds nothing. Expects the Release apps in build/Release (README, "Measuring").
set -euo pipefail
cd "$(dirname "$0")/.."
sim=$1 id=com.sidpremkumar.clawban.ios.bloodspike

# Processor time used so far, in seconds.
used() { ps -o time= -p "$1" | awk -F: '{ s = 0; for (i = 1; i <= NF; i++) s = s * 60 + $i; print s }'; }
# measure <what> <pid> <seconds>
measure() {
    local before after
    before=$(used "$2"); sleep "$3"; after=$(used "$2")
    printf '%-28s %5.1f%% of one core, ' "$1" "$(echo "($after - $before) * 100 / $3" | bc -l)"
    footprint -p "$2" | awk '/phys_footprint:/ { f = $2 " " $3 } /phys_footprint_peak:/ { p = $2 " " $3 } END { print "footprint " f ", peak " p }'
}
start() { xcrun simctl launch --terminate-running-process "$sim" "$@" | awk '{ print $NF }'; }

for app in BloodSpike BloodSpikeStock; do xcrun simctl install "$sim" "build/Release/$app.app"; done
pid=$(start $id); sleep 5
measure "idle" "$pid" 10
pid=$(start $id -scroll 20); sleep 4
measure "scrolling" "$pid" 10
sleep 9
measure "after scrolling" "$pid" 5
xcrun simctl spawn "$sim" log show --last 40s --style compact --predicate 'eventMessage BEGINSWITH "BloodSpike:"' | grep -o 'BloodSpike: .*' || true
pid=$(start $id.stock); sleep 5
measure "Blood's controller, idle" "$pid" 5
xcrun simctl terminate "$sim" $id.stock
