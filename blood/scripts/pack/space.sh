#!/bin/bash
# Fails unless the disk that this checkout is on has the room that checking, building and packing a release takes. It only reads. Usage: space.sh
NEEDS_GB=20
free="$(df -Pk "$(dirname "$0")" | awk 'NR == 2 { print $4 }')"
[[ "$free" =~ ^[0-9]+$ ]] || { echo "::error::How much room is free on this Mac can't be read. This run ends here, and nothing was uploaded."; exit 1; }
[ "$free" -ge $((NEEDS_GB * 1048576)) ] ||
    { echo "::error::Only $((free / 1048576)) GB are free on this Mac, and a release needs $NEEDS_GB GB. This run ends here, and nothing was uploaded."; exit 1; }
echo "$((free / 1048576)) GB are free, and a release needs $NEEDS_GB GB"
