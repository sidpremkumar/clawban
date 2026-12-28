#!/bin/bash
# Fails unless this many GB are free on the disk that this checkout is on. Usage: space.sh GB [WHO NEEDS THEM]
# Where there are fewer, it first gives up what main's check kept for PRs to begin from (what facts names KEPT): without that a check only takes longer.
# The locks stay (lock, and offered.lock of offer and adopt), for a check that holds one: one that is copying from what goes begins from nothing. Nothing else is written.
needs="${1:-}" who="${2:-a release}" kept="$HOME/Library/Caches/clawban-blood-kept"
[[ "$needs" =~ ^[1-9][0-9]*$ ]] || { echo "::error::usage: space.sh GB [WHO NEEDS THEM]"; exit 1; }
free() { df -Pk "$(dirname "$0")" | awk 'NR == 2 { print $4 }'; }
free="$(free)"
[[ "$free" =~ ^[0-9]+$ ]] || { echo "::error::How much room is free on this Mac can't be read. This run ends here, and nothing was uploaded."; exit 1; }
if [ "$free" -lt $((needs * 1048576)) ] && [ -n "$(find "$kept" -mindepth 1 -maxdepth 1 ! -name lock ! -name offered.lock 2>/dev/null)" ]; then
    # Some folders of what Blood fetched can't be written, and rm can't empty those.
    find "$kept" -mindepth 1 -maxdepth 1 ! -name lock ! -name offered.lock -exec chmod -R u+w {} + 2>/dev/null
    find "$kept" -mindepth 1 -maxdepth 1 ! -name lock ! -name offered.lock -exec rm -rf {} +
    echo "gave up what main's check kept for PRs, as only $((free / 1048576)) GB were free"
    free="$(free)"
    [[ "$free" =~ ^[0-9]+$ ]] || { echo "::error::How much room is free on this Mac can't be read. This run ends here, and nothing was uploaded."; exit 1; }
fi
[ "$free" -ge $((needs * 1048576)) ] ||
    { echo "::error::Only $((free / 1048576)) GB are free on this Mac, and $who needs $needs GB. This run ends here, and nothing was uploaded."; exit 1; }
echo "$((free / 1048576)) GB are free, and $who needs $needs GB"
