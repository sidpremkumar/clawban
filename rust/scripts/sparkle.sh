#!/bin/bash
# Print the folder of Sparkle's release build (Sparkle.framework, bin/sign_update), downloading it once.
#
# The Swift app gets Sparkle through Xcode. The Rune app doesn't contain Sparkle, but still has to sign the zips that
# Swift copies update to. The download is refused unless it is the exact file checked here.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=2.10.1
SHA256=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
DIR=$PWD/target/sparkle/$VERSION
if [ ! -x "$DIR/bin/sign_update" ]; then
  echo "Downloading Sparkle $VERSION" >&2
  mkdir -p target/sparkle
  TMP=$(mktemp -d "$PWD/target/sparkle/download.XXXXXX")
  trap 'rm -rf "$TMP"' EXIT
  curl -fsSL --retry 3 -o "$TMP/sparkle.tar.xz" \
    "https://github.com/sparkle-project/Sparkle/releases/download/$VERSION/Sparkle-$VERSION.tar.xz"
  echo "$SHA256  $TMP/sparkle.tar.xz" | shasum -a 256 -c - >/dev/null || { echo "error: Sparkle's checksum is wrong" >&2; exit 1; }
  mkdir "$TMP/out"
  tar -xJf "$TMP/sparkle.tar.xz" -C "$TMP/out"
  rm -rf "$DIR"
  mv "$TMP/out" "$DIR"
fi
echo "$DIR"
