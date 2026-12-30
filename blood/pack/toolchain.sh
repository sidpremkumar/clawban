#!/bin/bash
# Puts the Blood that this app is built with into FOLDER, which it makes, and installs nothing. Usage: toolchain.sh FOLDER
# FOLDER/bin/blood is what to run: it gives Blood a HOME in FOLDER, where the packages and what Blood keeps go, so that ~/.blood and ~/.cache
# stay as they are. Whatever else runs beside it has its own HOME, for codesign finds its keychain there.
# Only the exact file named here is taken. To take it away again: chmod -R u+w FOLDER, for some of its folders can't be written, then rm -rf.
# What it fetched stays for the next time, in KEPT: the archive, which is checked against the sum here each time, and the packages, which Blood
# checks against package.lock itself. Without them, or where they don't do, all is fetched as before. Unused for 7 days, they go; space.sh can
# take them away at once.
set -euo pipefail
version=0.0.28 sum=67037f4b13d6e8eacfd9f320dac2a02f9f6fe393263bed06d02ba281db2d9ee1
die() { echo "toolchain: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)" folder="${1:?usage: toolchain.sh FOLDER}"
grep -qxF "WANTED=\"blood $version \"" "$root/scripts/check.sh" || die "scripts/check.sh wants another Blood than $version"
[ "$(uname -m)" = arm64 ] || die "there is none for this kind of Mac"
mkdir "$folder" && folder="$(cd "$folder" && pwd -P)" || die "$folder can't be made"
mkdir "$folder/home" "$folder/bin" "$folder/blood"
kept="${CLAWBAN_TOOLCHAIN_KEPT:-$HOME/Library/Caches/clawban-blood-kept/toolchain}"
mkdir -p "$kept" 2>/dev/null || kept=""
gone() { chmod -R u+w "$@" 2>/dev/null; rm -rf "$@"; }
[ -z "$kept" ] || find "$kept" -mindepth 1 -maxdepth 1 -mtime +7 -print0 | while IFS= read -r -d '' old; do gone "$old"; done
archive="$kept/blood-$version-macos-arm64.tar.gz" took=""
if [ -n "$kept" ] && [ -f "$archive" ] && echo "$sum  $archive" | shasum -a 256 -c - >/dev/null 2>&1 && cp -c "$archive" "$folder/it.tar.gz"; then
    touch "$archive"; took="the archive"
else
    curl -fsSL --retry 3 -o "$folder/it.tar.gz" "https://github.com/anomalyco/blood/releases/download/v$version/blood-$version-macos-arm64.tar.gz" || die "the download failed"
    echo "$sum  $folder/it.tar.gz" | shasum -a 256 -c - >/dev/null || die "the download isn't the file it has to be"
    [ -z "$kept" ] || { cp -c "$folder/it.tar.gz" "$archive.$$" && mv -f "$archive.$$" "$archive"; } || rm -f "$archive.$$"
fi
tar -xzf "$folder/it.tar.gz" -C "$folder/blood" || die "the archive can't be read"
rm "$folder/it.tar.gz"
printf '#!/bin/bash\nHOME=%q exec %q "$@"\n' "$folder/home" "$folder/blood/blood" >"$folder/bin/blood"
chmod +x "$folder/bin/blood"
[[ "$("$folder/bin/blood" --version)" == "blood $version "* ]] || die "it isn't Blood $version"
# The packages of the last time, for a start: Blood fetches what is missing, and what doesn't fit package.lock fails it, so then from nothing.
pkgs="$folder/home/.cache/blood/v1/pkgs" seed=""
for one in "$kept"/pkgs-"$version"-*; do [ -n "$kept" ] && [ -d "$one" ] && [[ "$one" != *.making ]] && { [ -z "$seed" ] || [ "$one" -nt "$seed" ]; } && seed="$one"; done
if [ -n "$seed" ]; then mkdir -p "${pkgs%/*}" && cp -cR "$seed" "$pkgs" && touch "$seed" && took="${took:+$took and }the packages" || gone "$pkgs"; fi
if ! (cd "$root" && "$folder/bin/blood" pkg fetch); then
    [ -n "$seed" ] || die "the packages can't be fetched"
    echo "toolchain: the packages of the last time don't do; all of them again" >&2
    gone "$folder/home/.cache"; took="${took% and the packages}"; [ "$took" != "the packages" ] || took=""
    (cd "$root" && "$folder/bin/blood" pkg fetch) || die "the packages can't be fetched"
fi
# One copy for each package.lock, made by one run alone (mkdir is the lock).
mine="$kept/pkgs-$version-$(shasum -a 256 <"$root/package.lock" | cut -c1-16)"
if [ -n "$kept" ] && [ -d "$pkgs" ] && [ ! -d "$mine" ] && mkdir "$mine.making" 2>/dev/null; then
    { cp -cR "$pkgs" "$mine.making/it" && [ ! -e "$mine" ] && mv "$mine.making/it" "$mine"; } || true
    gone "$mine.making"
fi
echo "Blood $version and its packages${took:+, with $took of an earlier fetch}"
