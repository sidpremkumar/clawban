#!/bin/bash
# Screenshot the iPhone app in the Simulator, for iterating on the UI without a phone.
# Builds Debug, then for each scenario launches the app on each device and saves build/shots/<device>-<scenario>.png.
#
# Usage: scripts/ios-shots.sh [scenario ...]      (default: missions mission:review-gate inbox card:CLW-212)
#   Scenarios: missions | inbox | board | mission:<ID> | card:<ID> | chat | canvas | switcher | settings   (see Sources/ClawbanIOS/Debug/ShotHarness.swift)
#   DEVICES="duo phone"   which simulators (default both)
#     duo    iPhone Duo (its own runtime, iOS-…-iPhone19-4), main screen: the one with the status column and side rail
#     phone  iPhone 18 Pro (no side rail)
#   BOARD=rex             switch board first
#   NO_BUILD=1            reuse the last build
set -euo pipefail
cd "$(dirname "$0")/.."
BUNDLE=com.sidpremkumar.clawban.ios
DD=build/ShotsDD
APP=$DD/Build/Products/Debug-iphonesimulator/ClawbanIOS.app
OUT=build/shots
mkdir -p "$OUT"
read -r -a devices <<< "${DEVICES:-duo phone}"
scenarios=("$@"); [ ${#scenarios[@]} -gt 0 ] || scenarios=(missions mission:review-gate inbox card:CLW-212)

if [ -z "${NO_BUILD:-}" ]; then
  xcodegen generate > /dev/null
  xcodebuild -project Clawban.xcodeproj -scheme ClawbanIOS -configuration Debug \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$DD" build CODE_SIGNING_ALLOWED=NO \
    > build/shots-build.log 2>&1 || { grep -E ": error:" build/shots-build.log | head -n 30; exit 1; }
fi

# Find or create the simulator for a device. Prints its UDID.
#   $2 device type identifier pattern, $3 runtime identifier pattern (newest match wins)
simulator() {
  local name="Clawban Shots ($1)"
  python3 -I - "$name" "$2" "$3" <<'PY'
import json, re, subprocess, sys
name, pattern, runtime_pattern = sys.argv[1:4]
run = lambda *a: subprocess.run(["xcrun", "simctl", *a], capture_output=True, text=True, check=True).stdout
for runtime, devs in json.loads(run("list", "devices", "available", "-j"))["devices"].items():
    for d in devs:
        if d["name"] == name:
            print(d["udid"]); sys.exit()
runtimes = [r for r in json.loads(run("list", "runtimes", "available", "-j"))["runtimes"]
            if r["platform"] == "iOS" and re.search(runtime_pattern, r["identifier"])]
if not runtimes:
    sys.exit(f"no iOS Simulator runtime matches {runtime_pattern}: run  xcodebuild -downloadPlatform iOS")
types = [t for t in json.loads(run("list", "devicetypes", "-j"))["devicetypes"] if re.search(pattern, t["identifier"])]
if not types:
    sys.exit(f"no simulator device type matches {pattern}")
print(run("create", name, types[-1]["identifier"], runtimes[-1]["identifier"]).strip())
PY
}

for device in "${devices[@]}"; do
  case "$device" in
    duo) udid=$(simulator duo 'iPhone-Duo$' 'iPhone19-4$'); display=(--display=1);;
    phone) udid=$(simulator phone 'iPhone-1[7-9]-Pro$' 'iOS-[0-9]+-[0-9]+$'); display=();;
    *) echo "unknown device $device" >&2; exit 1;;
  esac
  xcrun simctl bootstatus "$udid" -b > /dev/null
  xcrun simctl status_bar "$udid" override --time 9:41 --batteryLevel 100 --wifiBars 3 2>/dev/null || true
  xcrun simctl install "$udid" "$APP"
  for scenario in "${scenarios[@]}"; do
    args=(-ClawbanShot "$scenario")
    [ -n "${BOARD:-}" ] && args+=(-ClawbanBoard "$BOARD")
    xcrun simctl launch --terminate-running-process "$udid" "$BUNDLE" "${args[@]}" > /dev/null
    sleep "${SHOT_DELAY:-2.5}"
    file="$OUT/$device-${scenario//:/-}.png"
    xcrun simctl io "$udid" screenshot ${display[@]+"${display[@]}"} "$file" > /dev/null 2>&1
    echo "$file"
  done
done
