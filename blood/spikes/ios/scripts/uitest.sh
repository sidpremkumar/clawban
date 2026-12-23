#!/bin/bash
# Runs the UI tests on one simulator: scripts/uitest.sh <simulator id> [TestClass/testName ...]
# Build first, with scripts/uitest.sh build. What the tests saw is printed, and their pictures go to build/pictures.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$1" = build ]; then
    xcodegen generate --quiet
    xcodebuild build-for-testing -project BloodSpike.xcodeproj -scheme BloodSpike -destination 'generic/platform=iOS Simulator' \
        -derivedDataPath build/DD > build/ui-build.log 2>&1 || { grep -E '(error|warning):' build/ui-build.log | sort -u; exit 1; }
    exit
fi
sim=$1; shift
only=(); for t in "$@"; do only+=("-only-testing:BloodSpikeUITests/$t"); done
[ $# -gt 0 ] || only=(-skip-testing:BloodSpikeUITests/ProofTests) # scripts/proof.sh runs that one
rm -rf build/ui.xcresult build/pictures
status=0
xcodebuild test-without-building -project BloodSpike.xcodeproj -scheme BloodSpike -destination "platform=iOS Simulator,id=$sim" \
    -derivedDataPath build/DD -resultBundlePath build/ui.xcresult -parallel-testing-enabled NO ${only[@]+"${only[@]}"} > build/ui.log 2>&1 || status=$?
grep -E "^SEEN|^Test Case.*(passed|failed)|error:|\*\* TEST" build/ui.log || tail -20 build/ui.log
xcrun xcresulttool export attachments --path build/ui.xcresult --output-path build/pictures > /dev/null
python3 -I - <<'PY'
import json, os
folder = "build/pictures"
for test in json.load(open(f"{folder}/manifest.json")):
    for a in test["attachments"]:
        name = a["suggestedHumanReadableName"].split("_0_")[0] + os.path.splitext(a["exportedFileName"])[1]
        os.rename(f"{folder}/{a['exportedFileName']}", f"{folder}/{name}")
PY
exit $status
