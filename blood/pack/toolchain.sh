#!/bin/bash
# Puts the Blood that this app is built with into FOLDER, which it makes, and installs nothing. Usage: toolchain.sh FOLDER
# FOLDER/bin/blood is what to run: it gives Blood a HOME in FOLDER, where the packages and what Blood keeps go, so that ~/.blood and ~/.cache
# stay as they are. Whatever else runs beside it has its own HOME, for codesign finds its keychain there.
# Only the exact file named here is taken. To take it away again: chmod -R u+w FOLDER, for some of its folders can't be written, then rm -rf.
set -euo pipefail
version=0.0.20 sum=37dc883a2d77a5331526331da3afc10ed796ebaae739c5d676e05614f3cd4d92
die() { echo "toolchain: $*" >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)" folder="${1:?usage: toolchain.sh FOLDER}"
grep -qxF "WANTED=\"blood $version \"" "$root/scripts/check.sh" || die "scripts/check.sh wants another Blood than $version"
[ "$(uname -m)" = arm64 ] || die "there is none for this kind of Mac"
mkdir "$folder" && folder="$(cd "$folder" && pwd -P)" || die "$folder can't be made"
mkdir "$folder/home" "$folder/bin" "$folder/blood"
curl -fsSL --retry 3 -o "$folder/it.tar.gz" "https://github.com/anomalyco/blood/releases/download/v$version/blood-$version-macos-arm64.tar.gz" || die "the download failed"
echo "$sum  $folder/it.tar.gz" | shasum -a 256 -c - >/dev/null || die "the download isn't the file it has to be"
tar -xzf "$folder/it.tar.gz" -C "$folder/blood" || die "the archive can't be read"
rm "$folder/it.tar.gz"
printf '#!/bin/bash\nHOME=%q exec %q "$@"\n' "$folder/home" "$folder/blood/blood" >"$folder/bin/blood"
chmod +x "$folder/bin/blood"
[[ "$("$folder/bin/blood" --version)" == "blood $version "* ]] || die "it isn't Blood $version"
(cd "$root" && "$folder/bin/blood" pkg fetch) || die "the packages can't be fetched"
echo "Blood $version and its packages"
