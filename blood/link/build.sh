#!/bin/bash
# build.sh SCRATCH OUT: builds clawban-gate, for a release, with what it needs only while it builds in SCRATCH. Nothing is downloaded: the package
# has no other in it.
set -euo pipefail
cd "$(dirname "$0")"
scratch="$1" out="$2"
mkdir -p "$scratch"
log="$scratch/build.log"
nice swift build -c release --arch arm64 --product clawban-gate --scratch-path "$scratch" >"$log" 2>&1 || { grep -E 'error' "$log" | sort -u >&2; exit 1; }
cp "$(swift build -c release --arch arm64 --product clawban-gate --scratch-path "$scratch" --show-bin-path)/clawban-gate" "$out"
strip -x "$out" 2>/dev/null
# Swift is part of macOS. The other places it would look for it are this Mac's own Xcode, and beside the program.
otool -l "$out" | awk '/LC_RPATH/ { r = 1 } r && $1 == "path" { print $2; r = 0 }' | while read -r path; do
    [ "$path" = /usr/lib/swift ] || install_name_tool -delete_rpath "$path" "$out" 2>/dev/null
done
