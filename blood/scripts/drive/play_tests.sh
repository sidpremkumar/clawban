#!/bin/bash
# Plays play.sh with made-up facts and a script in the app's place, after usage_tests.sh. No window, no focus.
set -euo pipefail
cd "$(dirname "$0")/../.."
if ! why="$(scripts/facts.py busy)"; then echo "OK: not played, $why"; exit 0; fi
place="$(mktemp -d)" long="63.$$"
trap 'rm -rf "${place:?}"' EXIT
export MEASURE_FAKE="$place/facts"
# play CODE WORDS FACTS PROGRAM [PACKAGE CASE]  plays it, and wants that exit code and those words. Without a case it is accent, with the focus
play() {
    local code=0 what=("${@:5}")
    [ $# -gt 4 ] || what=(mac accent)
    echo "$3" > "$MEASURE_FAKE"
    # shellcheck disable=SC2046 # one word or none
    DRIVE_BIN="$4" scripts/drive/play.sh "${what[@]}" "$place/out" $([ $# -gt 4 ] || echo --takes-focus) > "$place/said" 2>&1 || code=$?
    if [ "$code" != "$1" ] || ! grep -q "$2" "$place/said"; then echo "FAIL  $3: $code"; cat "$place/said"; exit 1; fi
}
printf '#!/bin/bash\necho started\n' > "$place/short"
printf '#!/bin/bash\n/bin/sleep %s &\nwait\n' "$long" > "$place/long"
chmod +x "$place/short" "$place/long"
play 3 "refused --takes-focus: someone used this Mac" "idle 299" "$place/short"
if grep -q started "$place/said"; then echo "FAIL  it started the app all the same"; exit 1; fi
play 2 "not for an app" "idle 400" /usr/bin/true
play 0 "passed" "idle 400" "$place/short"
# A stand-in for `usage` whose watch can't start, and one whose watch dies once the app has started something itself.
export MEASURE_USAGE="$place/usage"
fake() { printf '#!/bin/bash\n[ "$1" = end ] || exit 0\n%s\n' "$1" > "$MEASURE_USAGE"; chmod +x "$MEASURE_USAGE"; }
fake 'exit 126'
play 7 "didn't start or died (126)" "idle 400" "$place/short"
if grep -q started "$place/said"; then echo "FAIL  it started the app without a watch"; exit 1; fi
fake "echo watching; turns=0; until pgrep -qf '^/bin/sleep $long\$'; do [ \$((turns += 1)) -lt 1200 ] || exit 1; sleep 0.05; done; kill -9 \$\$"
play 7 "didn't start or died (137)" "idle 400" "$place/long"
if pgrep -fl "^/bin/sleep $long$"; then echo "FAIL  left behind without a watch"; exit 1; fi
unset MEASURE_USAGE
# The touch comes once the app has started something itself. "parts" would start it five times.
sed -i '' "s|^wait|echo started >> '$place/starts'; wait|" "$place/long"
once_started() { for _ in {1..400}; do ! pgrep -qf "^/bin/sleep $long$" || break; sleep 0.05; done; echo "$1" > "$MEASURE_FAKE"; }
for case in "" "windows parts"; do
    once_started "idle 0" &
    # shellcheck disable=SC2086 # two words or none
    play 3 "stopped: someone used this Mac" "idle 400" "$place/long" $case
    if pgrep -fl "^/bin/sleep $long$"; then echo "FAIL  left behind"; exit 1; fi
done
play 3 "refused parts: someone used this Mac" "idle 299" "$place/long" windows parts
# Behind the locked screen: only there, only after five minutes, and only until it is unlocked.
locked() { play "$@" --locked mac accent; }
locked 3 "the screen isn't locked" "idle 400 locked 0 since 400" "$place/long"
locked 3 "locked for 299 s, not 5 minutes" "idle 400 locked 1 since 299" "$place/long"
[ "$(wc -l < "$place/starts")" -eq 2 ] || { echo "FAIL  it started the app again after the touch, or before it might"; exit 1; }
play 3 "the screen is locked" "idle 400 locked 1 since 400" "$place/short" mac accent
play 2 "nothing gets the keyboard" "idle 400 locked 1 since 400" "$place/short" --locked --takes-focus mac accent
locked 0 "passed" "idle 400 locked 1 since 400" "$place/short"
for case in "mac accent" "windows parts"; do
    once_started "idle 400 locked 0 since 400" &
    # shellcheck disable=SC2086 # two words
    play 3 "stopped: the screen isn't locked" "idle 400 locked 1 since 400" "$place/long" --locked $case
    if pgrep -fl "^/bin/sleep $long$"; then echo "FAIL  left behind once unlocked"; exit 1; fi
done
echo "OK: refused, ended at a touch, at the unlocking or without its watch with nothing left, and passed; no real app on made-up facts"
