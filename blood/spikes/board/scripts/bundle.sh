#!/bin/bash
# Puts the built `board` (or $BOARD_BIN) in an app with a development id, never the real Clawban's: bundle.sh OUT_DIR
set -euo pipefail
cd "$(dirname "$0")/.."
app="$1/Board Trial.app"
mkdir -p "$app/Contents/MacOS"
cp "${BOARD_BIN:-board}" "$app/Contents/MacOS/board"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.clawban.spike.blood-board</string>
<key>CFBundleName</key><string>Board Trial</string>
<key>CFBundleExecutable</key><string>board</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign -s - -f "$app" 2>/dev/null
echo "$app"
