#!/bin/bash
# Builds the iPhone app and its UI tests for the simulator: ios/app/build.sh. With `test`, it also runs them, in a simulator of its own
# without a window, which it makes and removes again; one of yours in PHONE stays. Nothing is signed.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$HOME/.blood/bin:$PATH"
scripts/facts.py busy
# The waits below are written for exactly this Blood. After an update, read what waits.py says before changing it.
want=$(sed -n 's/^want="\(.*\)"$/\1/p' proofs/testflight/build-lib.sh)
[ "$(blood --version)" = "$want" ] || { echo "error: this needs $want" >&2; exit 1; }

out=build/ios sdk=$(xcrun --sdk iphonesimulator --show-sdk-path)
hash=$(awk '/name: "ui"$/ { ours = 1 } ours && /hash:/ { gsub(/.*blake3:|"/, ""); print; exit }' package.lock)
mkdir -p "$out"
ln -sfn "$HOME/.cache/blood/pkgs/$hash" "$out/blood-ui"
nice blood --db build/db/ios build ios.host --emit staticlib --target ios-sim-arm64 --emit-header "$out/BloodApp.h" -o "$out/libblood.a"
proofs/testflight/waits.py "$out/libblood.a"
xcrun clang -target arm64-apple-ios18.0-simulator -isysroot "$sdk" -std=c23 -fobjc-arc -O2 -I "$out/blood-ui" -I "$out/blood-ui/mac" \
    -c "$out/blood-ui/mac/metal_mac.m" -o "$out/metal.o"
xcrun libtool -static -o "$out/libphone.a" "$out/libblood.a" "$out/metal.o"
xcodegen generate --quiet --spec ios/app/project.yml
build() { nice xcodebuild "$@" -project "ios/app/ClawbanPhone.xcodeproj" -scheme ClawbanPhone -derivedDataPath "$out/DD" > "$out/xcode.log" 2>&1; }
build build-for-testing -destination 'generic/platform=iOS Simulator' || { grep -E 'error:|warning:' "$out/xcode.log" | sort -u; exit 1; }
[ "${1:-}" = test ] || exit 0

phone=${PHONE:-$(xcrun simctl create "Clawban Blood phone" "iPhone 17 Pro")}
[ -n "${PHONE:-}" ] || trap 'xcrun simctl shutdown "$phone" 2>/dev/null || true; xcrun simctl delete "$phone"' EXIT
rm -rf "$out/tests.xcresult"
build test-without-building -destination "id=$phone" -resultBundlePath "$out/tests.xcresult" "${@:2}" && went=0 || went=$?
grep -E "Test Case.*(passed|failed)|error:" "$out/xcode.log" || true
exit $went
