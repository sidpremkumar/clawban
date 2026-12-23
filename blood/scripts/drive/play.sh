#!/bin/bash
# Plays a case into one of our apps and puts its pictures, accessibility trees and log in OUT:
#   play.sh PACKAGE CASE OUT [--takes-focus]      play.sh mac empty /tmp/blood-2a
# The case is cases/PACKAGE/CASE.txt: a line "launch ARGS" starts the app, the lines after it are drive.m's commands.
# The app stays behind the user's windows and never gets the keyboard, so this can run while someone uses the Mac.
# --takes-focus gives it the keyboard for at most 10 seconds, for what "keys" in a case can't do. It refuses, with 3,
# unless nobody is at the Mac, and ends the app at the first touch: see "Nobody at the Mac" in ../measure/README.md. A case that
# ends by itself puts the app that was in front there again.
# It exits with drive.m's code: 5 is a picture that macOS refused, 6 an eyes.swift that hung. 7 is a watch for the first touch that didn't
# start or died: without it no app starts with --takes-focus, and a running one is ended at once.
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
if ! why="$("$root/scripts/facts.py" busy)"; then echo "play: $why" >&2; exit 1; fi
mkdir -p "${args[2]}"
out="$(cd "${args[2]}" && pwd)" tools="$root/build/drive"
mkdir -p "$tools"
export PATH="$PATH:$HOME/.blood/bin"

# The tools and the app don't need each other, so they are built side by side.
jobs=()
[ "$tools/eyes" -nt "$here/eyes.swift" ] || { swiftc -O "$here/eyes.swift" -o "$tools/eyes" & jobs+=($!); }
[ "$tools/drive.dylib" -nt "$here/drive.m" ] || {
    clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra -Werror -framework AppKit -framework QuartzCore "$here/drive.m" -o "$tools/drive.dylib" & jobs+=($!); }
[ "$focus" = 0 ] || [ "$root/build/usage" -nt "$here/../measure/usage.swift" ] || { swiftc -O "$here/../measure/usage.swift" -o "$root/build/usage" & jobs+=($!); }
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
[ "$focus" = 0 ] || [ ! -f "$out/launch-2.txt" ] || { echo "play: with --takes-focus a case launches the app once" >&2; exit 2; }
usage="$root/build/usage"
[ -z "${MEASURE_FAKE:-}" ] || usage="${MEASURE_USAGE:-$usage}" # a test's stand-in for it
if [ "$focus" = 1 ]; then
    # So that no window gets past the rule on a test's word.
    [ -z "${MEASURE_FAKE:-}" ] || [ "$(head -c 2 "$app/Contents/MacOS/app")" = "#!" ] || { echo "play: made-up facts are for a test's script, not for an app" >&2; exit 2; }
    why="$("$usage" may)" || { echo "play: refused --takes-focus: ${why:-usage failed}" >&2; exit 3; }
fi
caffeinate -d -w $$ &

# Ends what this script started and what is still there, by its number and only if it is still that program.
app_pid=""
end_ours() {
    local eyes_pid=""
    [ ! -f "$out/eyes.pid" ] || read -r eyes_pid < "$out/eyes.pid" || true
    end_one "$app_pid" "$app/Contents/MacOS/app"
    end_one "$eyes_pid" "$tools/eyes"
    rm -f "$out/eyes.pid"
    app_pid=""
}
end_one() {
    [ -n "$1" ] && [ "$(ps -o comm= -p "$1" 2>/dev/null)" = "$2" ] || return 0
    echo "play: ending $1, which was left over: $2" >&2
    kill -9 "$1" 2>/dev/null || true
}
# Ends PID, a child of this script, and all it started, children first.
end_all() { local c; for c in $(pgrep -P "$1"); do end_all "$c"; done; kill -9 "$1" 2>/dev/null || true; }
trap end_ours EXIT
trap 'exit 130' INT TERM

# The app ends itself after two minutes (drive.m). LIMIT is for one that can't.
LIMIT=130
failed=0
rm -f "$out/eyes.pid"
for part in "$out"/launch-*.txt; do
    read -r _ words < "$part" || true
    log="${part%.txt}.log" code=0
    # Into a file, not a pipe: a program that is left over can't keep this script waiting.
    # shellcheck disable=SC2086 # the launch line is a list of words
    # With --takes-focus it becomes the app, under the same number, only once the watch for a touch runs.
    rm -f "$out/go" "$out/guard.txt"
    (
        while [ "$focus" = 1 ] && [ ! -e "$out/go" ]; do kill -0 $$ 2>/dev/null || exit 1; sleep 0.05; done
        export CLAWBAN_HOME="$out/home" DRIVE_SCRIPT="$part" DRIVE_OUT="$out" DRIVE_EYES="$tools/eyes" DRIVE_FOCUS="$focus"
        DYLD_INSERT_LIBRARIES="$tools/drive.dylib" exec "$app/Contents/MacOS/app" $words
    ) > "$log" 2>&1 &
    app_pid=$! began=$SECONDS guard="" watch=1
    [ "$focus" = 0 ] || { "$usage" end "$app_pid" > "$out/guard.txt" & guard=$!; }
    while kill -0 "$app_pid" 2>/dev/null && [ $((SECONDS - began)) -lt "$LIMIT" ]; do
        [ -z "$guard" ] || kill -0 "$guard" 2>/dev/null || { end_all "$app_pid"; break; }
        [ -z "$guard" ] || [ -e "$out/go" ] || ! grep -qs watching "$out/guard.txt" || touch "$out/go"
        sleep 0.1
    done
    if [ $((SECONDS - began)) -ge "$LIMIT" ] && kill -0 "$app_pid" 2>/dev/null; then echo "play: the app didn't end in $LIMIT seconds" >&2; end_all "$app_pid"; end_ours; code=142
    else wait "$app_pid" || code=$?; end_ours; fi
    cat "$log"
    # Its end: 0 is a touch, 1 is the app's own end.
    if [ -n "$guard" ]; then wait "$guard" && watch=0 || watch=$?; fi
    if [ $watch = 0 ]; then echo "play: stopped: $(tail -1 "$out/guard.txt")" >&2; code=3
    elif [ $watch != 1 ]; then echo "play: the watch for a touch didn't start or died ($watch), so the app was ended" >&2; code=7; fi
    [ $code = 0 ] || failed=$code
    case $code in
        5) echo "play: macOS doesn't let this terminal take pictures. The app is not at fault." >&2; break ;;
        6) echo "play: eyes hung or lost the app, so nothing is known about the rest" >&2; break ;;
        142) echo "play: it took too long" >&2 ;;
        129|13[0-9]|14[013]) echo "play: the app was ended by signal $((code - 128))" >&2 ;;
    esac
done
[ $failed = 0 ] && echo "play: $package $case passed, see $out" || echo "play: $package $case FAILED ($failed), see $out" >&2
exit $failed
