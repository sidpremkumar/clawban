#!/bin/bash
# Builds the iPhone app and its UI tests for the simulator: ios/app/build.sh. With `test`, it also runs them, in a simulator of its own
# without a window, which it makes and removes again; one of yours in PHONE stays. Nothing is signed.
#
# `archive VERSION BUILD` makes one for a real iPhone instead, and looks it over: build/ios/ClawbanPhone.xcarchive. It is neither signed nor
# sent. scripts/testflight.sh, which the job on the build Mac runs, gives NAME=VALUE.. after it: the settings that make it the app for
# TestFlight. Nobody else gives any.
# Blood is the one on PATH, else ~/.blood's. BLOOD_PACKAGES is where that one keeps its packages, when that isn't ~/.cache.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$PATH:$HOME/.blood/bin"
scripts/facts.py busy
# PublicFiles.c is written for exactly this Blood. After an update, build an `archive` too: public.sh looks for calls that Apple doesn't publish.
want="blood 0.0.28 (#43475fb3, store vintage #b6a0044a)"
[ "$(blood --version)" = "$want" ] || { echo "error: this needs $want" >&2; exit 1; }

mode=${1:-} kind=iphonesimulator target=ios-sim-arm64 triple=arm64-apple-ios18.0-simulator version=${2:-} number=${3:-} id=dev.clawban.blood.phone
if [ "$mode" = archive ]; then
    kind=iphoneos target=ios-arm64 triple=arm64-apple-ios18.0
    [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$number" =~ ^[0-9]+$ ]] || { echo "error: usage: build.sh archive VERSION BUILD, such as 1.0.7 5123" >&2; exit 1; }
    for setting in "${@:4}"; do case "$setting" in PRODUCT_BUNDLE_IDENTIFIER=*) id="${setting#*=}" ;; esac; done
fi
out=build/ios sdk=$(xcrun --sdk $kind --show-sdk-path)
hash=$(awk '/name: "ui"$/ { ours = 1 } ours && /hash:/ { gsub(/.*blake3:|"/, ""); print; exit }' package.lock)
mkdir -p "$out"
ln -sfn "${BLOOD_PACKAGES:-$HOME/.cache/blood/v1/pkgs}/$hash" "$out/blood-ui"
nice blood --db build/db/ios build ios.host --emit staticlib --target $target --emit-header "$out/BloodApp.h" -o "$out/libblood.a"
# Blood waits with Apple's public functions since 0.0.24. Before, it was with __ulock_wait, which Apple refuses.
! { nm -u "$out/libblood.a" 2>/dev/null; strings -a "$out/libblood.a"; } | grep ulock || { echo "error: Blood waits in a way that Apple doesn't publish" >&2; exit 1; }
xcrun clang -target $triple -isysroot "$sdk" -std=c23 -fobjc-arc -O2 -I "$out/blood-ui" -I "$out/blood-ui/mac" \
    -c "$out/blood-ui/mac/metal_mac.m" -o "$out/metal.o"
xcrun libtool -static -o "$out/libphone.a" "$out/libblood.a" "$out/metal.o"
xcodegen generate --quiet --spec ios/app/project.yml
build() { nice xcodebuild "$@" -project "ios/app/ClawbanPhone.xcodeproj" -scheme ClawbanPhone -derivedDataPath "$out/DD" > "$out/xcode.log" 2>&1; }
if [ "$mode" = archive ]; then
    app="$out/ClawbanPhone.xcarchive/Products/Applications/ClawbanPhone.app" plist="$out/ClawbanPhone.xcarchive/Products/Applications/ClawbanPhone.app/Info.plist"
    rm -rf "$out/ClawbanPhone.xcarchive"
    build archive -configuration Release -destination 'generic/platform=iOS' -archivePath "$out/ClawbanPhone.xcarchive" MARKETING_VERSION="$version" CURRENT_PROJECT_VERSION="$number" "${@:4}" \
        || { grep -E 'error:|warning:' "$out/xcode.log" | sort -u; exit 1; }
    is() { [ "$2" = "$3" ] || { echo "error: $1 is $2 instead of $3" >&2; exit 1; }; }
    is "the version" "$(plutil -extract CFBundleShortVersionString raw "$plist") ($(plutil -extract CFBundleVersion raw "$plist"))" "$version ($number)"
    is "the id" "$(plutil -extract CFBundleIdentifier raw "$plist")" "$id"
    is "what it runs on" "$(lipo -archs "$app/ClawbanPhone") $(plutil -extract DTPlatformName raw "$plist") $(plutil -extract MinimumOSVersion raw "$plist")" "arm64 iphoneos 18.0"
    [ -s "$app/PrivacyInfo.xcprivacy" ] || { echo "error: Apple wants the file about privacy in it" >&2; exit 1; }
    ios/app/public.sh "$app"
    [ $# -gt 3 ] || ! codesign --display "$app" 2>/dev/null || { echo "error: it is signed, and nothing here may do that" >&2; exit 1; }
    echo "$app $id $version ($number): not sent"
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
