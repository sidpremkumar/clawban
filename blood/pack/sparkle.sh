#!/bin/bash
# Prints the folder of Sparkle's release build, which it downloads once into build/. Only the exact file named here is taken.
set -euo pipefail
version=2.10.1 sum=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
all="$(cd "$(dirname "$0")/.." && pwd)/build/sparkle" && folder="$all/$version"
if [ ! -d "$folder/Sparkle.framework" ]; then
    mkdir -p "$all"
    new="$(mktemp -d "$all/new.XXXXXX")"
    trap 'rm -rf "$new"' EXIT
    curl -fsSL --retry 3 -o "$new/it.tar.xz" "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
    echo "$sum  $new/it.tar.xz" | shasum -a 256 -c - >/dev/null || { echo "sparkle: the download isn't the file it has to be" >&2; exit 1; }
    mkdir "$new/out"
    tar -xJf "$new/it.tar.xz" -C "$new/out"
    rm -rf "$folder"
    mv "$new/out" "$folder"
fi
echo "$folder"
