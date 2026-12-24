#!/bin/bash
# Puts the built `screen` (or $SCREEN_BIN) in an app with a development id, never the real Clawban's: bundle.sh OUT_DIR
set -euo pipefail
cd "$(dirname "$0")/.."
app="$1/Chat Trial.app"
mkdir -p "$app/Contents/MacOS"
cp "${SCREEN_BIN:-screen}" "$app/Contents/MacOS/screen"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.clawban.spike.blood-chat</string>
<key>CFBundleName</key><string>Chat Trial</string>
<key>CFBundleExecutable</key><string>screen</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign -s - -f "$app" 2>/dev/null
echo "$app"
