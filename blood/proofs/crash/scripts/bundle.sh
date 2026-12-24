#!/bin/bash
# Puts the built `crash` in an app with a development id, never the real Clawban's: bundle.sh OUT_DIR
set -euo pipefail
app="$1/Crash Trial.app"
mkdir -p "$app/Contents/MacOS"
cp "$(dirname "$0")/../crash" "$app/Contents/MacOS/crash"
plutil -create xml1 "$app/Contents/Info.plist"
for pair in CFBundleIdentifier=dev.clawban.blood.crash "CFBundleName=Crash Trial" CFBundleExecutable=crash CFBundlePackageType=APPL; do
    plutil -insert "${pair%%=*}" -string "${pair#*=}" "$app/Contents/Info.plist"
done
plutil -insert NSHighResolutionCapable -bool true "$app/Contents/Info.plist"
codesign -s - -f "$app" 2> /dev/null
echo "$app"
