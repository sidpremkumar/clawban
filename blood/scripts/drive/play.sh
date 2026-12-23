#!/bin/bash
# Plays a case into one of our apps and puts its pictures, accessibility trees and log in OUT:
#   play.sh PACKAGE CASE OUT [--takes-focus]      play.sh mac empty /tmp/blood-2a
# The case is cases/PACKAGE/CASE.txt: a line "launch ARGS" starts the app, the lines after it are drive.m's commands.
# The app stays behind the user's windows and never gets the keyboard, so this can run while someone uses the Mac.
# --takes-focus gives it the keyboard, for native text boxes and input methods only. It refuses unless nobody has touched
# the Mac for 5 minutes, and stops as soon as someone does.
# DRIVE_BIN plays into another program instead of building PACKAGE.
set -euo pipefail
usage() { sed -n '2,3p' "$0" >&2; exit 2; }
focus=0 args=()
for a in "$@"; do if [ "$a" = --takes-focus ]; then focus=1; else args+=("$a"); fi; done
[ ${#args[@]} = 3 ] || usage
package="${args[0]}" case="${args[1]}"
here="$(cd "$(dirname "$0")" && pwd)" root="$(cd "$(dirname "$0")/../.." && pwd)"
script="$here/cases/$package/$case.txt"
[ -f "$script" ] || { echo "play: no case $script" >&2; exit 2; }
if pgrep -f 'blood/scripts/measure|rust/scripts/check.sh' >/dev/null; then
    echo "play: a measurement or the Rust check is running on this Mac; try again when it is done" >&2; exit 1
fi
mkdir -p "${args[2]}"
out="$(cd "${args[2]}" && pwd)" tools="$root/build/drive"
mkdir -p "$tools"
export PATH="$PATH:$HOME/.blood/bin"

# The tools and the app don't need each other, so they are built side by side.
jobs=()
[ "$tools/eyes" -nt "$here/eyes.swift" ] || { swiftc -O "$here/eyes.swift" -o "$tools/eyes" & jobs+=($!); }
[ "$tools/drive.dylib" -nt "$here/drive.m" ] || {
    clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra -Werror -framework AppKit "$here/drive.m" -o "$tools/drive.dylib" & jobs+=($!); }
[ -n "${DRIVE_BIN:-}" ] || { (cd "$root" && blood build "$package.main" -o "build/$package") & jobs+=($!); }
for j in ${jobs[@]+"${jobs[@]}"}; do wait "$j"; done

# A development id, never the real Clawban's, and a folder of its own.
app="$out/Clawban Blood.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$out/home"
cp "${DRIVE_BIN:-$root/build/$package}" "$app/Contents/MacOS/app"
plutil -create xml1 "$app/Contents/Info.plist"
for pair in CFBundleIdentifier=dev.clawban.blood CFBundleName="Clawban Blood" CFBundleExecutable=app CFBundlePackageType=APPL; do
    plutil -insert "${pair%%=*}" -string "${pair#*=}" "$app/Contents/Info.plist"
done
plutil -insert NSHighResolutionCapable -bool true "$app/Contents/Info.plist"
codesign -s - -f "$app" 2>/dev/null

rm -f "$out"/launch-*.txt
awk -v out="$out" '/^launch( |$)/ { n++ } n { print > (out "/launch-" n ".txt") }' "$script"
[ -f "$out/launch-1.txt" ] || { echo "play: $script launches nothing" >&2; exit 2; }
caffeinate -d -w $$ &
failed=0
for part in "$out"/launch-*.txt; do
    read -r _ words < "$part" || true
    # shellcheck disable=SC2086 # the launch line is a list of words
    CLAWBAN_HOME="$out/home" DRIVE_SCRIPT="$part" DRIVE_OUT="$out" DRIVE_EYES="$tools/eyes" DRIVE_FOCUS="$focus" \
        DYLD_INSERT_LIBRARIES="$tools/drive.dylib" "$app/Contents/MacOS/app" $words 2>&1 | tee "${part%.txt}.log" || failed=1
done
[ $failed = 0 ] && echo "play: $package $case passed, see $out" || echo "play: $package $case FAILED, see $out" >&2
exit $failed
