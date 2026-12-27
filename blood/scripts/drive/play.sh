#!/bin/bash
# Plays a case into one of our apps and puts its pictures, accessibility trees and log in OUT:
#   play.sh PACKAGE CASE OUT [--takes-focus|--locked]      play.sh mac window /tmp/blood-2a
# The case is cases/PACKAGE/CASE.txt: a line "launch ARGS" starts the app, the lines after it are drive.m's commands.
# It refuses, with 3, unless nobody is at the Mac, and ends the app at the first touch: see "Nobody at the Mac" in
# ../measure/README.md. The app stays behind the user's windows and never gets the keyboard.
# --takes-focus gives it the keyboard for at most 10 seconds, for what "keys" in a case can't do. A case that ends by itself puts
# the app that was in front there again.
# --locked is for the other case: it refuses, with 3, unless this user's screen has been locked for 5 minutes, and ends the app as soon as
# that is over. It lights the display, which shows the lock screen and stays locked: a dark one asks no app for a frame. macOS shows no
# window from there to another process, so inside.m reads the tree and the picture in the app.
# Parts that this script doesn't start: "again" is the copy that the guard has to open after a trap in the part before.
# "updated" is the newer copy that a stand-in for the updater puts in the app's place, once that has quit, and opens;
# "installed" is the same without opening it, as when the user quits meanwhile. Without such a part nothing guards the app.
# A case fails when a copy opens that it doesn't expect, or when one is left at the end.
# It exits with drive.m's code: 5 is a picture that macOS refused, 6 an eyes.swift that hung. 7 is a watch for the first touch that didn't
# start or died: without it no app starts, and a running one is ended at once.
# A line "engine" before the first part puts engine.py beside the app as its engine, and cases/PACKAGE/left.json in its folder. Else the app finds none.
# "engine full" gives its first board cards, and the missions of cases/PACKAGE/missions.json. "engine pulls" has a review board and the pull
# requests of cases/PACKAGE/pulls.json, and nothing it is asked to do about one is done. "engine closed" is "engine full" without T3 Code
# running, until the app asks for it.
# "engine reviews" is "engine pulls" without the review board: GitHub takes the user's review and comments, and Refresh finds a push.
# A line "trial" beside one of them: the app of the first task, or of the first pull request, runs, and counts how often it was opened. For words after it see remembered.py.
# A line "quotas" beside one: T3 Code knows what is left of the providers' quotas.
# "engine flow" has what Home shows after three hours away, in cases/PACKAGE/flow.json. It ends when its last board is deleted.
# DRIVE_BIN plays into another program instead of building PACKAGE.
set -euo pipefail
usage() { sed -n '2,3p' "$0" >&2; exit 2; }
focus=0 locked="" args=()
for a in "$@"; do if [ "$a" = --takes-focus ]; then focus=1; elif [ "$a" = --locked ]; then locked=--locked; else args+=("$a"); fi; done
[ ${#args[@]} = 3 ] || usage
[ "$focus" = 0 ] || [ -z "$locked" ] || { echo "play: nothing gets the keyboard behind the locked screen: --takes-focus or --locked" >&2; exit 2; }
package="${args[0]}" case="${args[1]}"
here="$(cd "$(dirname "$0")" && pwd)" root="$(cd "$(dirname "$0")/../.." && pwd)"
script="$here/cases/$package/$case.txt"
[ -f "$script" ] || { echo "play: no case $script" >&2; exit 2; }
copies=0
! grep -qE '^(again|updated|installed)' "$script" || copies=1
# Made-up facts mean play_tests.sh, which opens no window and which check.sh runs beside its sanitizers.
if ! why="$("$root/scripts/facts.py" busy "$([ -n "${MEASURE_FAKE:-}" ] && echo window || echo play)")"; then echo "play: $why" >&2; exit 1; fi
mkdir -p "${args[2]}"
out="$(cd "${args[2]}" && pwd -P)" tools="$root/build/drive"
mkdir -p "$tools"
export PATH="$PATH:$HOME/.blood/bin"

# The tools and the app don't need each other, so they are built side by side.
jobs=()
[ "$tools/eyes" -nt "$here/eyes.swift" ] || { swiftc -O "$here/eyes.swift" -o "$tools/eyes" & jobs+=($!); }
[ "$tools/drive.dylib" -nt "$here/drive.m" ] && [ "$tools/drive.dylib" -nt "$here/inside.m" ] || {
    clang -dynamiclib -fobjc-arc -O1 -Wall -Wextra -Werror -framework AppKit -framework QuartzCore -framework Metal -framework Vision "$here/drive.m" "$here/inside.m" -o "$tools/drive.dylib" & jobs+=($!); }
[ "$root/build/usage" -nt "$here/../measure/usage.swift" ] || { swiftc -O "$here/../measure/usage.swift" -o "$root/build/usage" & jobs+=($!); }
[ -n "${DRIVE_BIN:-}" ] || { (cd "$root" && blood --db build/db/build build "$package.main" -o "build/$package" && { [ "$copies" = 0 ] || blood --db build/db/build build recover.beside.main -o build/clawban-guard; }) & jobs+=($!); }
for j in ${jobs[@]+"${jobs[@]}"}; do wait "$j"; done

# A development id, never the real Clawban's, and a folder of its own.
app="$out/Clawban Blood.app"
rm -rf "$app" "$out/home"
mkdir -p "$app/Contents/MacOS" "$out/home"
cp "${DRIVE_BIN:-$root/build/$package}" "$app/Contents/MacOS/app"
[ "$copies" = 0 ] || { cp "$root/build/clawban-guard" "$app/Contents/MacOS/" && codesign -s - -f "$app/Contents/MacOS/clawban-guard" 2>/dev/null; }
if grep -qE '^engine( full| pulls| reviews| closed| flow)?$' "$script"; then
    cp "$here/engine.py" "$app/Contents/MacOS/clawban-engine" && cp "$here/remembered.py" "$app/Contents/MacOS"
    # How the window was left: with the chats of its boards open.
    # With the note of a file that Clawban wrote itself: this engine makes no copies, and without one the app says that it can't save.
    [ ! -f "$here/cases/$package/left.json" ] || { cp "$here/cases/$package/left.json" "$out/home/ui-state.json" &&
        xattr -wx clawban.written "$(shasum -a 256 "$out/home/ui-state.json" | cut -c1-64)" "$out/home/ui-state.json"; }
    ! grep -qxE "engine (full|closed)" "$script" || cp "$here/cases/$package/missions.json" "$out/home/missions.json"
    ! grep -qx "engine closed" "$script" || touch "$out/home/t3-closed"
    ! grep -qxE "engine (pulls|reviews)" "$script" || cp "$here/cases/$package/pulls.json" "$out/home/pulls.json"
    ! grep -qx "engine reviews" "$script" || touch "$out/home/bare"
    ! grep -qx "engine flow" "$script" || cp "$here/cases/$package/flow.json" "$out/home/flow.json"
    ! grep -qE "^trial( |$)" "$script" || sed -n 's/^trial *//p' "$script" > "$out/home/trial"
    ! grep -qx quotas "$script" || touch "$out/home/quotas"
    ! grep -qx graph "$script" || touch "$out/home/graph"
    codesign -s - -f "$app/Contents/MacOS/clawban-engine" "$app/Contents/MacOS/remembered.py" 2>/dev/null
fi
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
usage="$root/build/usage"
[ -z "${MEASURE_FAKE:-}" ] || usage="${MEASURE_USAGE:-$usage}" # a test's stand-in for it
# So that no window gets past the rule on a test's word.
[ -z "${MEASURE_FAKE:-}" ] || [ "$(head -c 2 "$app/Contents/MacOS/app")" = "#!" ] || { echo "play: made-up facts are for a test's script, not for an app" >&2; exit 2; }
why="$("$usage" may $locked)" || { echo "play: refused $([ "$focus" = 1 ] && echo --takes-focus || echo "$case"): ${why:-usage failed}" >&2; exit 3; }
caffeinate -d -w $$ &
# -u turns the display on, and it takes a moment. Made-up facts light nothing.
if [ -n "$locked" ] && [ -z "${MEASURE_FAKE:-}" ]; then caffeinate -u -w $$ & sleep 2; fi
since=$SECONDS

kind_of() { [ ! -f "$out/launch-$1.txt" ] || { read -r kind _ < "$out/launch-$1.txt" || true; echo "$kind"; }; }
reopen=off
if [ "$copies" = 1 ]; then
    reopen="$out/open"
    # In place of macOS's `open`, which would make the copy answer for itself, without this terminal's right to take pictures.
    # Gives it the harness and the next part of the case, if that is for it.
    cat > "$reopen" <<END
#!/bin/bash
# Once play.sh is gone, nothing opens the app again.
kill -0 $$ 2>/dev/null || exit 0
cd "$out" && [ ! -e failed ] || exit 1
n=\$((\$(cat at) + 1)) part="$out/launch-\$n"
echo \$n > at
case "\$(head -1 "\$part.txt" 2>/dev/null)" in again*|updated*) ;; *) echo "play: a copy opened that the case doesn't expect" | tee failed; exit 1 ;; esac
rm -f done; echo "play: part \$n: open \${*##*/}" > "\$part.log"
while [ \$# -gt 0 ]; do case "\$1" in --env) export "\$2"; shift ;; --args) shift; break ;; -*) ;; *) bundle="\$1" ;; esac; shift; done
export DRIVE_INSIDE="${locked:+1}" DRIVE_OUT="$out" DRIVE_EYES="$tools/eyes" CLAWBAN_REOPEN="$reopen" DRIVE_SCRIPT="\$part.txt"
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
    for one in $(ours); do end_one "$one" "$app/Contents/MacOS/app"; end_one "$one" "$app/Contents/MacOS/clawban-guard"; done
    end_one "$eyes_pid" "$tools/eyes"
    rm -f "$out/eyes.pid"
    app_pid=""
}
# Every process of the app, guards too, whoever started it.
ours() { ps -axo pid=,comm= | awk -v app="$app/Contents/MacOS/app" -v guard="$app/Contents/MacOS/clawban-guard" '{ pid = $1; sub(/^ *[0-9]+ /, "") } $0 == app || $0 == guard { print pid }'; }
end_one() {
    [ -n "$1" ] && [ "$(ps -o comm= -p "$1" 2>/dev/null)" = "$2" ] || return 0
    echo "play: ending $1, which was left over: $2" >&2
    kill -9 "$1" 2>/dev/null || true
}
# The watch for one process of the app. Behind the locked screen usage only waits, and the loop below ends the app once the watch is over.
watch_it() {
    if [ -z "$locked" ]; then exec "$usage" end "$1"; fi
    echo watching
    exec "$usage" touched --locked "$1"
}
# Ends PID, a child of this script, and all it started, children first.
end_all() { local c; for c in $(pgrep -P "$1"); do end_all "$c"; done; kill -9 "$1" 2>/dev/null || true; }
trap end_ours EXIT
trap 'exit 130' INT TERM
trap 'exit 3' USR1
# A copy that something else opens isn't below the first one, so here the watch is for this script and ends them all.
[ "$reopen" = off ] || (
    code=0; why="$("$usage" touched $locked $$)" || code=$?
    [ $code = 1 ] || { touch "$out/failed"; echo "play: stopped: ${why:-the watch for a touch died}" >&2; end_ours; kill -USR1 $$; }
) &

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
    # It becomes the app, under the same number, only once the watch for a touch runs.
    rm -f "$out/go" "$out/guard.txt"
    (
        while [ "$reopen" = off ] && [ ! -e "$out/go" ]; do kill -0 $$ 2>/dev/null || exit 1; sleep 0.05; done
        export CLAWBAN_HOME="$out/home" CLAWBAN_REOPEN="$reopen" DRIVE_SCRIPT="$part" DRIVE_OUT="$out" DRIVE_EYES="$tools/eyes" DRIVE_FOCUS="$focus" DRIVE_INSIDE="${locked:+1}"
        DYLD_INSERT_LIBRARIES="$tools/drive.dylib" exec "$app/Contents/MacOS/app" $words
    ) > "$log" 2>&1 &
    app_pid=$! began=$SECONDS guard="" watch=1 updater=""
    case "$next" in updated|installed) stand_in "$app_pid" "$next" > "$out/stand-in.log" 2>&1 & updater=$! ;; esac
    [ "$reopen" != off ] || { watch_it "$app_pid" > "$out/guard.txt" & guard=$!; }
    while kill -0 "$app_pid" 2>/dev/null && [ $((SECONDS - began)) -lt "$LIMIT" ]; do
        [ -z "$guard" ] || kill -0 "$guard" 2>/dev/null || { end_all "$app_pid"; break; }
        [ -z "$guard" ] || [ -e "$out/go" ] || ! grep -qs watching "$out/guard.txt" || touch "$out/go"
        sleep 0.1
    done
    if [ $((SECONDS - began)) -ge "$LIMIT" ] && kill -0 "$app_pid" 2>/dev/null; then echo "play: the app didn't end in $LIMIT seconds" >&2; end_all "$app_pid"; end_ours; code=142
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
    # Its end: 0 is a touch, 1 is the app's own end.
    if [ -n "$guard" ]; then wait "$guard" && watch=0 || watch=$?; fi
    if [ $watch = 0 ]; then echo "play: stopped: $(tail -1 "$out/guard.txt")" >&2; code=3
    elif [ $watch != 1 ]; then echo "play: the watch for a touch didn't start or died ($watch), so the app was ended" >&2; code=7; fi
    [ $code = 0 ] || failed=$code
    case $code in
        3|7) break ;; # No other window either.
        5) echo "play: macOS doesn't let this terminal take pictures. The app is not at fault." >&2; break ;;
        6) echo "play: eyes hung or lost the app, so nothing is known about the rest" >&2; break ;;
        142) echo "play: it took too long" >&2 ;;
        129|13[0-9]|14[013]) echo "play: the app was ended by signal $((code - 128))" >&2 ;;
    esac
    [ $failed = 0 ] || [ "$reopen" = off ] || break
done
# So that a round's time is known, and not worked out.
echo "play: $package $case took $((SECONDS - since)) seconds with nobody at the Mac${locked:+, behind the locked screen}"
[ $failed = 0 ] && echo "play: $package $case passed, see $out" || echo "play: $package $case FAILED ($failed), see $out" >&2
exit $failed
