#!/bin/bash
# Fails unless this many GB are free on the disk that this checkout is on. It only reads. Usage: space.sh GB
needs="${1:-}"
[[ "$needs" =~ ^[1-9][0-9]*$ ]] || { echo "::error::usage: space.sh GB"; exit 1; }
free="$(df -Pk "$(dirname "$0")" | awk 'NR == 2 { print $4 }')"
[[ "$free" =~ ^[0-9]+$ ]] || { echo "::error::How much room is free on this Mac can't be read. This run ends here, and nothing was uploaded."; exit 1; }
[ "$free" -ge $((needs * 1048576)) ] ||
    { echo "::error::Only $((free / 1048576)) GB are free on this Mac, and a release needs $needs GB. This run ends here, and nothing was uploaded."; exit 1; }
echo "$((free / 1048576)) GB are free, and a release needs $needs GB"
