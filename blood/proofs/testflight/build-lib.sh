#!/bin/bash
# Builds what Blood draws as build/<sdk>/libphone.a: ./build-lib.sh iphoneos|iphonesimulator
# Blood's Metal renderer comes from the released `ui` package in Blood's cache. Nothing of it is copied.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.blood/bin:$PATH" BLOOD_TOOLCHAIN=0.0.20
# A release build or a simulator would spoil a measurement on this Mac, or the Rust check.
../../scripts/facts.py busy >&2

# The waits, and the Blood they are written for, are the iPhone app's.
app=../../ios/app
want=$(sed -n 's/^want="\(.*\)"$/\1/p' $app/build.sh)
have=$(blood --version)
[ "$have" = "$want" ] || { echo "error: this needs $want, not $have" >&2; exit 1; }

case ${1:-} in
    iphoneos) target=ios-arm64 apple=arm64-apple-ios18.0 ;;
    iphonesimulator) target=ios-sim-arm64 apple=arm64-apple-ios18.0-simulator ;;
    *) sed -n 2p "$0" >&2; exit 64 ;;
esac
hash=$(awk '/name: "ui"$/ { ours = 1 } ours && /hash:/ { gsub(/.*blake3:|"/, ""); print; exit }' package.lock)
ui="$HOME/.cache/blood/pkgs/$hash"
[ -f "$ui/mac/metal_mac.m" ] || blood pkg fetch
out=build/$1
rm -rf "$out" && mkdir -p "$out" build/include
ln -sfn "$ui" build/blood-ui

blood build phone.host --emit staticlib --target "$target" --emit-header build/include/BloodApp.h -o "$out/libblood.a"
$app/waits.py "$out/libblood.a"
xcrun --sdk "$1" clang -target "$apple" -isysroot "$(xcrun --sdk "$1" --show-sdk-path)" -std=c23 -fobjc-arc -O2 \
    -I build/blood-ui -I build/blood-ui/mac -c build/blood-ui/mac/metal_mac.m -o "$out/metal.o"
xcrun libtool -static -o "$out/libphone.a" "$out/libblood.a" "$out/metal.o"
