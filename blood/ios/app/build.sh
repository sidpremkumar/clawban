#!/bin/bash
# Builds the iPhone app and its UI tests for the simulator: ios/app/build.sh. With `test`, it also runs them, in a simulator of its own
# without a window, which it makes and removes again; one of yours in PHONE stays. Nothing is signed.
#
# `archive VERSION BUILD` makes what TestFlight gets instead, for a real iPhone, and looks it over: build/ios/ClawbanPhone.xcarchive. It is
# neither signed nor sent, and nothing in this repository's blood/ can do either.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$HOME/.blood/bin:$PATH"
scripts/facts.py busy
# PublicWaits.c is written for exactly this Blood. After an update, read what waits.sh says before changing it.
want="blood 0.0.20 (#9858feae, store vintage #c0ae8ad1)"
[ "$(blood --version)" = "$want" ] || { echo "error: this needs $want" >&2; exit 1; }

mode=${1:-} kind=iphonesimulator target=ios-sim-arm64 triple=arm64-apple-ios18.0-simulator version=${2:-} number=${3:-}
if [ "$mode" = archive ]; then
    kind=iphoneos target=ios-arm64 triple=arm64-apple-ios18.0
    [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$number" =~ ^[0-9]+$ ]] || { echo "error: usage: build.sh archive VERSION BUILD, such as 1.0.7 5123" >&2; exit 1; }
fi
out=build/ios sdk=$(xcrun --sdk $kind --show-sdk-path)
hash=$(awk '/name: "ui"$/ { ours = 1 } ours && /hash:/ { gsub(/.*blake3:|"/, ""); print; exit }' package.lock)
mkdir -p "$out"
ln -sfn "$HOME/.cache/blood/pkgs/$hash" "$out/blood-ui"
nice blood --db build/db/ios build ios.host --emit staticlib --target $target --emit-header "$out/BloodApp.h" -o "$out/libblood.a"
ios/app/waits.sh "$out/libblood.a"
xcrun clang -target $triple -isysroot "$sdk" -std=c23 -fobjc-arc -O2 -I "$out/blood-ui" -I "$out/blood-ui/mac" \
    -c "$out/blood-ui/mac/metal_mac.m" -o "$out/metal.o"
xcrun libtool -static -o "$out/libphone.a" "$out/libblood.a" "$out/metal.o"
xcodegen generate --quiet --spec ios/app/project.yml
build() { nice xcodebuild "$@" -project "ios/app/ClawbanPhone.xcodeproj" -scheme ClawbanPhone -derivedDataPath "$out/DD" > "$out/xcode.log" 2>&1; }
if [ "$mode" = archive ]; then
    app="$out/ClawbanPhone.xcarchive/Products/Applications/ClawbanPhone.app" plist="$out/ClawbanPhone.xcarchive/Products/Applications/ClawbanPhone.app/Info.plist"
    rm -rf "$out/ClawbanPhone.xcarchive"
    build archive -configuration Release -destination 'generic/platform=iOS' -archivePath "$out/ClawbanPhone.xcarchive" MARKETING_VERSION="$version" CURRENT_PROJECT_VERSION="$number" \
        || { grep -E 'error:|warning:' "$out/xcode.log" | sort -u; exit 1; }
    is() { [ "$2" = "$3" ] || { echo "error: $1 is $2 instead of $3" >&2; exit 1; }; }
    is "the version" "$(plutil -extract CFBundleShortVersionString raw "$plist") ($(plutil -extract CFBundleVersion raw "$plist"))" "$version ($number)"
    is "the id" "$(plutil -extract CFBundleIdentifier raw "$plist")" dev.clawban.blood.phone
    is "what it runs on" "$(lipo -archs "$app/ClawbanPhone") $(plutil -extract DTPlatformName raw "$plist") $(plutil -extract MinimumOSVersion raw "$plist")" "arm64 iphoneos 18.0"
    [ -s "$app/PrivacyInfo.xcprivacy" ] || { echo "error: Apple wants the file about privacy in it" >&2; exit 1; }
    ios/app/public.sh "$app"
    ! codesign --display "$app" 2>/dev/null || { echo "error: it is signed, and nothing here may do that" >&2; exit 1; }
    echo "$app $version ($number): not signed, not sent"
    exit 0
fi
build build-for-testing -destination 'generic/platform=iOS Simulator' || { grep -E 'error:|warning:' "$out/xcode.log" | sort -u; exit 1; }
[ "$mode" = test ] || exit 0

phone=${PHONE:-$(xcrun simctl create "Clawban Blood phone" "iPhone 17 Pro")}
[ -n "${PHONE:-}" ] || trap 'xcrun simctl shutdown "$phone" 2>/dev/null || true; xcrun simctl delete "$phone"' EXIT
rm -rf "$out/tests.xcresult"
build test-without-building -destination "id=$phone" -resultBundlePath "$out/tests.xcresult" "${@:2}" && went=0 || went=$?
grep -E "Test Case.*(passed|failed)|error:" "$out/xcode.log" || true
exit $went
