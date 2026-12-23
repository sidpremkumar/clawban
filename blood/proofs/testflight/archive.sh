#!/bin/bash
# Makes the unsigned archive build/BloodTrial.xcarchive: ./archive.sh [build number]
# Signs nothing and sends nothing. Every upload needs a higher build number than the one before.
set -euo pipefail
cd "$(dirname "$0")"
number=${1:-1}
[[ $number =~ ^[1-9][0-9]*$ ]] || { sed -n 2p "$0" >&2; exit 64; }

./build-lib.sh iphoneos
xcodegen generate --quiet
rm -rf build/BloodTrial.xcarchive
xcodebuild archive -project BloodTrial.xcodeproj -scheme BloodTrial -destination 'generic/platform=iOS' \
    -archivePath build/BloodTrial.xcarchive -derivedDataPath build/DD CURRENT_PROJECT_VERSION="$number" \
    > build/archive.log 2>&1 || { grep -E '(error|warning):' build/archive.log | sort -u; tail -5 build/archive.log; exit 1; }
echo "archived: build/BloodTrial.xcarchive, build $number, not signed"
