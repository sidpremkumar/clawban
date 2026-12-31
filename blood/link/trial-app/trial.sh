#!/bin/bash
# The trial app on an iPhone, to see how often it gets a direct way to this Mac: README.md beside it.
#
#     blood/link/trial-app/trial.sh mac RELAY:PORT[,RELAY:PORT]     this Mac's side: shows a code for the iPhone's camera, and runs until ^C
#     blood/link/trial-app/trial.sh open                            makes the Xcode project and opens it, to run on your iPhone
#     blood/link/trial-app/trial.sh check                           builds it for the simulator, unsigned
set -euo pipefail
cd "$(dirname "$0")"
project() { mkdir -p build; xcodegen generate --quiet; }
case "${1:-}" in
    mac) [ $# = 2 ] || { echo "which relay? trial.sh mac 203.0.113.7:4500" >&2; exit 2; }
        exec swift run --package-path .. -c release link-trial mac build/mac --relay "$2" --app ;;
    open) project; open LinkTrial.xcodeproj ;;
    check) project; xcodebuild -quiet -project LinkTrial.xcodeproj -scheme LinkTrial -destination 'generic/platform=iOS Simulator' -derivedDataPath build/derived CODE_SIGNING_ALLOWED=NO build ;;
    *) sed -n '4,6s/^# *//p' trial.sh >&2; exit 2 ;;
esac
