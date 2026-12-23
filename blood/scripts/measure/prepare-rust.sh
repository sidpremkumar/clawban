#!/bin/bash
# Makes the two Rust apps the baseline measures, in OUT: prepare-rust.sh OUT
#   Rust two screens.app   rust-two-screens/, built here from clawban-kit as it was in 0.1.514
#   Rust whole.app         Clawban 0.1.514 as published, with an id of its own, no links, no updates and an ad hoc signature
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)" repo="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)" tag=v0.1.514
out="$(mkdir -p "${1:?usage: prepare-rust.sh OUT}" && cd "$1" && pwd)"
"$here/../facts.py" busy || exit 1  # says what a build would spoil
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/Library/Caches/clawban-blood-trials/target}"

git -C "$repo" diff --quiet "$tag" -- rust/crates/clawban-kit rust/Cargo.toml rust/Cargo.lock ||
    { echo "clawban-kit isn't what it was in $tag; build from a checkout where it is" >&2; exit 1; }
cp "$repo/rust/Cargo.lock" "$here/rust-two-screens/Cargo.lock"
# rust/'s own versions; cargo only takes out of the list what this package doesn't use.
(cd "$here/rust-two-screens" && cargo "+$(sed -n 's/^channel = "\(.*\)"/\1/p' "$repo/rust/rust-toolchain.toml")" build --release)

app="$out/Rust two screens.app"
rm -rf "${out:?}/Rust two screens.app" "${out:?}/Rust whole.app"
mkdir -p "$app/Contents/MacOS"
cp "$CARGO_TARGET_DIR/release/rust-two-screens" "$app/Contents/MacOS/"
plist="$app/Contents/Info.plist"
plutil -create xml1 "$plist"
set_key() { plutil -replace "$1" "$2" "$3" "$plist"; }
set_key CFBundleIdentifier -string dev.clawban.blood.rust-two-screens
set_key CFBundleName -string "Rust two screens"
set_key CFBundleExecutable -string rust-two-screens
set_key CFBundlePackageType -string APPL
set_key NSHighResolutionCapable -bool true
set_key MeasuredSource -string "clawban-kit of $tag, at $(git -C "$repo" rev-parse --short HEAD)"

# The published app is given its new id before anything can open it.
zip="$out/Clawban-0.1.514.zip"
[ -f "$zip" ] || gh release download "$tag" -R sidpremkumar/clawban -p "$(basename "$zip")" -D "$out"
unpacked="$(mktemp -d "$out/unpack.XXXXXX")"
ditto -xk "$zip" "$unpacked"
plist="$unpacked/Clawban.app/Contents/Info.plist"
set_key CFBundleIdentifier -string dev.clawban.blood.rust-whole
set_key CFBundleName -string "Rust whole"
set_key CFBundleDisplayName -string "Rust whole"
set_key MeasuredSource -string "$tag as published, $(git -C "$repo" rev-parse --short "$tag^{commit}")"
for key in CFBundleURLTypes ClawbanBetaFeedURL ClawbanUpdateBetaFeed ClawbanUpdatePublicKey ClawbanUpdateStableFeed ClawbanUpdateTeam SUFeedURL SUPublicEDKey; do
    plutil -remove "$key" "$plist"
done
mv "$unpacked/Clawban.app" "$out/Rust whole.app"
rmdir "$unpacked"
for each in "$app" "$out/Rust whole.app"; do
    codesign --force --deep --sign - "$each" 2>/dev/null
    codesign --verify --deep "$each"
    echo "$each"
done
