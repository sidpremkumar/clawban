#!/bin/bash
# Runs the UI tests on one simulator and saves their pictures: uitest.sh SIMULATOR OUT_DIR
set -euo pipefail
cd "$(dirname "$0")/.."
rm -rf build/ui.xcresult build/pictures
status=0
xcrun simctl uninstall "$1" dev.clawban.blood.crash.phone
xcodebuild test-without-building -project phone/Crash.xcodeproj -scheme Crash -destination "platform=iOS Simulator,id=$1" \
    -derivedDataPath build/DD -resultBundlePath build/ui.xcresult -parallel-testing-enabled NO > build/ui.log 2>&1 || status=$?
grep -E "^Test Case.*(passed|failed)|error:" build/ui.log || tail -20 build/ui.log
xcrun xcresulttool export attachments --path build/ui.xcresult --output-path build/pictures > /dev/null
python3 -I - "$2" <<'PY'
import json, shutil, sys
for test in json.load(open("build/pictures/manifest.json")):
    for a in test["attachments"]:
        if a["suggestedHumanReadableName"].split("_0_")[0] not in ("typed", "back", "stopped", "board", "frozen"): continue
        shutil.copy(f"build/pictures/{a['exportedFileName']}", f"{sys.argv[1]}/phone-{a['suggestedHumanReadableName'].split('_0_')[0]}.png")
PY
exit $status
