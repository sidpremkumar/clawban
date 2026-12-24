#!/bin/bash
# Builds the screen for the phone and the simulator and packs both as build/BloodSpikeKit.xcframework.
# Blood's Metal renderer comes straight from the released `ui` package in Blood's cache. Nothing of it is copied.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.blood/bin:$PATH"

[[ "$(blood --version)" == "blood 0.0.19 "* ]] || { echo "This needs blood 0.0.19" >&2; exit 1; }
blood check

hash=$(awk '/name: "ui"$/ { ours = 1 } ours && /hash:/ { gsub(/.*blake3:|"/, ""); print; exit }' package.lock)
ui="$HOME/.cache/blood/pkgs/$hash"
[ -f "$ui/ios/BloodViewController.m" ] || { echo "Blood's ui package isn't at $ui" >&2; exit 1; }

rm -rf build/BloodSpikeKit.xcframework build/lib
mkdir -p build/lib/device build/lib/simulator build/include
ln -sfn "$ui" build/blood-ui

slice() { # folder, Blood's target, Apple's target, SDK
    local out="build/lib/$1"
    blood build iosspike.host --emit staticlib --target "$2" --emit-header build/include/BloodApp.h -o "$out/libblood.a"
    xcrun --sdk "$4" clang -target "$3" -isysroot "$(xcrun --sdk "$4" --show-sdk-path)" -std=c23 -fobjc-arc -O2 \
        -I build/blood-ui -I build/blood-ui/mac -c build/blood-ui/mac/metal_mac.m -o "$out/metal.o"
    xcrun libtool -static -o "$out/libBloodSpikeKit.a" "$out/libblood.a" "$out/metal.o"
}
slice device ios-arm64 arm64-apple-ios18.0 iphoneos
slice simulator ios-sim-arm64 arm64-apple-ios18.0-simulator iphonesimulator

xcodebuild -create-xcframework -library build/lib/device/libBloodSpikeKit.a -library build/lib/simulator/libBloodSpikeKit.a \
    -output build/BloodSpikeKit.xcframework
