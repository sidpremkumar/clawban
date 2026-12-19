#!/bin/bash
# Screenshot the iPhone app in the Simulator, for iterating on the UI without a phone.
# Builds Debug, then for each scenario launches the app on each device and saves build/shots/<device>-<scenario>.png.
#
# Usage: scripts/ios-shots.sh [scenario ...]      (default: yard board card:CLW-212 card:CLW-208)
#   Scenarios: yard | board | card:<ID> | canvas | switcher | settings   (see Sources/ClawbanIOS/Debug/ShotHarness.swift)
#   DEVICES="duo phone"   which frames (default both)
#     duo    the iPhone Duo's open screen (680×1000pt + status column), drawn 1:1 in an iPad mini simulator, cropped
#     phone  a regular iPhone (no side rail)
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
scenarios=("$@"); [ ${#scenarios[@]} -gt 0 ] || scenarios=(yard board card:CLW-212 card:CLW-208)

if [ -z "${NO_BUILD:-}" ]; then
  xcodegen generate > /dev/null
  xcodebuild -project Clawban.xcodeproj -scheme ClawbanIOS -configuration Debug \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath "$DD" build CODE_SIGNING_ALLOWED=NO \
    > build/shots-build.log 2>&1 || { grep -E ": error:" build/shots-build.log | head -n 30; exit 1; }
fi

# Find or create (then boot) the simulator for a frame. Prints its UDID.
simulator() {
  local name="Clawban Shots ($1)" type_pattern=$2
  python3 -I - "$name" "$type_pattern" <<'PY'
import json, re, subprocess, sys
name, pattern = sys.argv[1], sys.argv[2]
run = lambda *a: subprocess.run(["xcrun", "simctl", *a], capture_output=True, text=True, check=True).stdout
for runtime, devs in json.loads(run("list", "devices", "available", "-j"))["devices"].items():
    for d in devs:
        if d["name"] == name:
            print(d["udid"]); sys.exit()
runtimes = [r for r in json.loads(run("list", "runtimes", "available", "-j"))["runtimes"] if r["platform"] == "iOS"]
if not runtimes:
    sys.exit("no iOS Simulator runtime installed: run  xcodebuild -downloadPlatform iOS")
types = [t for t in json.loads(run("list", "devicetypes", "-j"))["devicetypes"] if re.search(pattern, t["identifier"])]
if not types:
    sys.exit(f"no simulator device type matches {pattern}")
print(run("create", name, types[-1]["identifier"], runtimes[-1]["identifier"]).strip())
PY
}

for device in "${devices[@]}"; do
  case "$device" in
    duo) udid=$(simulator duo 'iPad-mini');;
    phone) udid=$(simulator phone 'iPhone-1[6-9]-Pro$');;
    *) echo "unknown device $device" >&2; exit 1;;
  esac
  xcrun simctl bootstatus "$udid" -b > /dev/null
  xcrun simctl status_bar "$udid" override --time 9:41 --batteryLevel 100 --wifiBars 3 2>/dev/null || true
  xcrun simctl install "$udid" "$APP"
  for scenario in "${scenarios[@]}"; do
    args=(-ClawbanShot "$scenario")
    [ "$device" = duo ] && args+=(-ClawbanDevice duo)
    [ -n "${BOARD:-}" ] && args+=(-ClawbanBoard "$BOARD")
    xcrun simctl launch --terminate-running-process "$udid" "$BUNDLE" "${args[@]}" > /dev/null
    sleep "${SHOT_DELAY:-2.5}"
    file="$OUT/$device-${scenario//:/-}.png"
    xcrun simctl io "$udid" screenshot "$file" > /dev/null 2>&1
    if [ "$device" = duo ]; then
      # Keep just the Duo frame (680×1000pt at the iPad's 2x), centred on the screen.
      sips -c 2000 1360 "$file" > /dev/null
    fi
    echo "$file"
  done
done
