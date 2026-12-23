#!/bin/bash
# Plays a case into one of our apps and puts its pictures, accessibility trees and log in OUT:
#   play.sh PACKAGE CASE OUT [--takes-focus]      play.sh mac empty /tmp/blood-2a
# The case is cases/PACKAGE/CASE.txt: a line "launch ARGS" starts the app, the lines after it are drive.m's commands.
# The app stays behind the user's windows and never gets the keyboard, so this can run while someone uses the Mac.
# --takes-focus gives it the keyboard for at most 10 seconds, for what "keys" in a case can't do. It refuses unless nobody has
# touched the Mac for 5 minutes, and with a locked screen, an app that fills one, or a microphone in use. It stops as soon as
# someone touches the Mac, and puts the app that was in front there again.
# Parts that this script doesn't start: "again" is the copy that the guard has to open after a trap in the part before.
# "updated" is the newer copy that a stand-in for the updater puts in the app's place, once that has quit, and opens;
# "installed" is the same without opening it, as when the user quits meanwhile. Without such a part nothing guards the app.
# A case with such parts runs only when nobody is at the Mac, and ends in every copy at the first touch.
# A case fails when a copy opens that it doesn't expect, or when one is left at the end.
# It exits with drive.m's code: 5 is a picture that macOS refused, 6 an eyes.swift that hung.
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
out="$(cd "${args[2]}" && pwd -P)" tools="$root/build/drive"
mkdir -p "$tools"
export PATH="$PATH:$HOME/.blood/bin"

# The tools and the app don't need each other, so they are built side by side.
jobs=()
[ "$tools/eyes" -nt "$here/eyes.swift" ] || { swiftc -O "$here/eyes.swift" -o "$tools/eyes" & jobs+=($!); }
[ "$tools/drive.dylib" -nt "$here/drive.m" ] || {
    clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra -Werror -framework AppKit -framework CoreAudio -framework QuartzCore "$here/drive.m" -o "$tools/drive.dylib" & jobs+=($!); }
[ -n "${DRIVE_BIN:-}" ] || { (cd "$root" && blood build "$package.main" -o "build/$package") & jobs+=($!); }
for j in ${jobs[@]+"${jobs[@]}"}; do wait "$j"; done

# A development id, never the real Clawban's, and a folder of its own.
app="$out/Clawban Blood.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$out/home"
cp "${DRIVE_BIN:-$root/build/$package}" "$app/Contents/MacOS/app"
plutil -create xml1 "$app/Contents/Info.plist"
for pair in CFBundleIdentifier=dev.clawban.blood CFBundleName="Clawban Blood" CFBundleExecutable=app CFBundlePackageType=APPL CFBundleVersion=1; do
    plutil -insert "${pair%%=*}" -string "${pair#*=}" "$app/Contents/Info.plist"
done
for key in NSHighResolutionCapable LSUIElement; do plutil -insert $key -bool true "$app/Contents/Info.plist"; done
codesign -s - -f "$app" 2>/dev/null

rm -f "$out"/launch-*.{txt,log} "$out/failed"
awk -v out="$out" '/^(launch|again|updated|installed)( |$)/ { n++ } n { print > (out "/launch-" n ".txt") }' "$script"
[ -f "$out/launch-1.txt" ] || { echo "play: $script launches nothing" >&2; exit 2; }
[ "$focus" = 0 ] || [ ! -f "$out/launch-2.txt" ] || { echo "play: with --takes-focus a case launches the app once" >&2; exit 2; }
caffeinate -d -w $$ &

kind_of() { [ ! -f "$out/launch-$1.txt" ] || { read -r kind _ < "$out/launch-$1.txt" || true; echo "$kind"; }; }
reopen=off
if grep -qE '^(again|updated|installed)' "$script"; then
    export DRIVE_AWAY=1 reopen="$out/open"
    # In place of macOS's `open`, which would make the copy answer for itself, without this terminal's right to take pictures.
    # Gives it the harness and the next part of the case, if that is for it.
    cat > "$reopen" <<END
#!/bin/bash
cd "$out" && [ ! -e failed ] || exit 1
n=\$((\$(cat at) + 1)) part="$out/launch-\$n"
echo \$n > at
case "\$(head -1 "\$part.txt" 2>/dev/null)" in again*|updated*) ;; *) echo "play: a copy opened that the case doesn't expect" | tee failed; exit 1 ;; esac
rm -f done; echo "play: part \$n: open \${*##*/}" > "\$part.log"
while [ \$# -gt 0 ]; do case "\$1" in --env) export "\$2"; shift ;; --args) shift; break ;; -*) ;; *) bundle="\$1" ;; esac; shift; done
export DRIVE_OUT="$out" DRIVE_EYES="$tools/eyes" CLAWBAN_REOPEN="$reopen" DRIVE_SCRIPT="\$part.txt"
DYLD_INSERT_LIBRARIES="$tools/drive.dylib" "\$bundle/Contents/MacOS/app" "\$@" >> "\$part.log" 2>&1 < /dev/null &
# The guard waits for this, so that there is a process of the app at every moment.
while kill -0 \$! 2>/dev/null && [ "\$(ps -o comm= -p \$!)" != "\$bundle/Contents/MacOS/app" ]; do sleep 0.02; done
END
    chmod +x "$reopen"
fi
# Sparkle's part, played: waits for the app to end, puts a newer one in its place and opens that if it is to.
stand_in() {
    cp -R "$app" "$out/newer.app"
    plutil -replace CFBundleVersion -string 2 "$out/newer.app/Contents/Info.plist"
    codesign -s - -f "$out/newer.app" 2>/dev/null
    while kill -0 "$1" 2>/dev/null; do sleep 0.1; done
    rm -rf "$app"; sleep 1; mv "$out/newer.app" "$app"
    if [ "$2" = updated ]; then "$reopen" -n -g --env CLAWBAN_HOME="$out/home" "$app"; else echo $(($(cat "$out/at") + 1)) > "$out/at"; fi
}
# Ends what this script started and what is still there, by its number and only if it is still that program.
app_pid=""
end_ours() {
    local eyes_pid=""
    [ ! -f "$out/eyes.pid" ] || read -r eyes_pid < "$out/eyes.pid" || true
    for one in $(ours); do end_one "$one" "$app/Contents/MacOS/app"; done
    end_one "$eyes_pid" "$tools/eyes"
    rm -f "$out/eyes.pid"
    app_pid=""
}
# Every process of the app, guards too, whoever started it.
ours() { ps -axo pid=,comm= | awk -v app="$app/Contents/MacOS/app" '{ pid = $1; sub(/^ *[0-9]+ /, "") } $0 == app { print pid }'; }
end_one() {
    [ -n "$1" ] && [ "$(ps -o comm= -p "$1" 2>/dev/null)" = "$2" ] || return 0
    echo "play: ending $1, which was left over: $2" >&2
    kill -9 "$1" 2>/dev/null || true
}
trap end_ours EXIT
trap 'exit 130' INT TERM

# The app ends itself after two minutes (drive.m). LIMIT is for one that can't.
LIMIT=130
failed=0
rm -f "$out/eyes.pid"
for part in "$out"/launch-*.txt; do
    read -r kind words < "$part" || true
    [ "$kind" = launch ] || continue
    n="${part##*/launch-}" n="${n%.txt}"
    next="$(kind_of $((n + 1)))"
    echo "$n" > "$out/at"; rm -f "$out/done"
    log="${part%.txt}.log" code=0
    # Into a file, not a pipe: a program that is left over can't keep this script waiting.
    # shellcheck disable=SC2086 # the launch line is a list of words
    CLAWBAN_HOME="$out/home" CLAWBAN_REOPEN="$reopen" DRIVE_SCRIPT="$part" DRIVE_OUT="$out" DRIVE_EYES="$tools/eyes" DRIVE_FOCUS="$focus" \
        DYLD_INSERT_LIBRARIES="$tools/drive.dylib" "$app/Contents/MacOS/app" $words > "$log" 2>&1 &
    app_pid=$! began=$SECONDS updater=""
    case "$next" in updated|installed) stand_in "$app_pid" "$next" > "$out/stand-in.log" 2>&1 & updater=$! ;; esac
    while kill -0 "$app_pid" 2>/dev/null && [ $((SECONDS - began)) -lt "$LIMIT" ]; do sleep 0.1; done
    if kill -0 "$app_pid" 2>/dev/null; then echo "play: the app didn't end in $LIMIT seconds" >&2; end_ours; code=142
    else wait "$app_pid" || code=$?; fi
    [ -z "$updater" ] || wait "$updater" || code=1
    # 101 is Blood's code for a trap.
    if [ "$next" = again ]; then case $code in 101) code=0 ;; 0) code=1; echo "play: part $n should have trapped" >&2 ;; esac; fi
    # Two looks: one can miss a copy that opens just as the one before it goes.
    while [ -n "$(ours; sleep 0.3; ours)" ] && [ $((SECONDS - began)) -lt "$LIMIT" ]; do sleep 0.1; done
    if [ -n "$(ours)" ]; then echo "play: there is still a copy of the app" >&2; code=142; fi
    end_ours
    cat "$log"
    while n=$((n + 1)); kind="$(kind_of "$n")"; [ -n "$kind" ] && [ "$kind" != launch ]; do
        [ "$kind" != installed ] || continue
        if [ -f "$out/launch-$n.log" ]; then cat "$out/launch-$n.log"; else echo "play: part $n never opened" >&2; code=1; fi
    done
    if [ $code = 0 ] && [ "$reopen" != off ] && { [ -f "$out/failed" ] || [ ! -f "$out/done" ]; }; then echo "play: a part failed or didn't come to its end" >&2; code=1; fi
    [ $code = 0 ] || failed=$code
    case $code in
        5) echo "play: macOS doesn't let this terminal take pictures. The app is not at fault." >&2; break ;;
        6) echo "play: eyes hung or lost the app, so nothing is known about the rest" >&2; break ;;
        142) echo "play: it took too long" >&2 ;;
        129|13[0-9]|14[013]) echo "play: the app was ended by signal $((code - 128))" >&2 ;;
    esac
    [ $failed = 0 ] || [ "$reopen" = off ] || break
done
[ $failed = 0 ] && echo "play: $package $case passed, see $out" || echo "play: $package $case FAILED ($failed), see $out" >&2
exit $failed
