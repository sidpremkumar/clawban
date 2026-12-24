#!/bin/bash
# Plays usage.swift's refusals and its stop at the first touch with made-up facts. No window, and nobody at the Mac is needed.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
usage="$PWD/build/usage" slowest=0 may=0 moments=0
place="$(mktemp -d)" && [ -n "$place" ] || exit 1
trap 'rm -rf "$place"' EXIT
fail() { echo "FAIL  $*"; exit 1; }
if [ ! -e "$usage" ] || [ scripts/measure/usage.swift -nt "$usage" ]; then mkdir -p build && swiftc -O scripts/measure/usage.swift -o "$usage" || exit 1; fi
now() { perl -MTime::HiRes=time -e 'printf "%.3f", time'; }
# start FACTS ARGS..: starts it as $run with a file of facts, which the test can change. What it says goes to $place/said.
start() { : >"$place/said"; echo "$1" >"$place/facts"; MEASURE_FAKE="$place/facts" MEASURE_PROBE="" "$usage" "${@:2}" >>"$place/said" 2>&1 & run=$!; }
runs() { kill -0 "$run" 2>/dev/null; }
# ended CODE WORDS: it ends by itself within 20 seconds with that code and these words, on one line.
ended() {
    local code=0 said
    for _ in {1..400}; do runs || break; sleep 0.05; done
    ! runs || fail "it still runs, and should say: $2"
    wait "$run" || code=$?
    said="$(cat "$place/said")"
    [ $code = "$1" ] && [[ "$said" == *"$2"* && "$said" != *$'\n'* ]] || fail "$code instead of $1 and \"$2\": $said"
}
# How many of the app and what it started are there, by the end of their names.
alive() { ps -axo command= | grep -E '^/bin/(bash|sleep) ' | grep -c -- "$1\$"; }

while IFS='|' read -r facts code words; do
    start "$facts" may; ended "$code" "$words"; may=$((may + 1))
done <<'END'
idle 300|0|
idle 299|1|someone used this Mac 299 s ago
idle 400 locked 1|1|the screen is locked
idle 400 asleep 1|1|the display sleeps
idle 400 filled 1|1|an app is in full screen
idle 400 mic 1|1|a microphone is in use
idle 400 playing Films|1|Films keeps the display awake
END
[ $may = 7 ] || fail "only $may answers to may"
start "idle 400" touched nobody; ended 2 "usage: "
start "idle 0" touched $$; ended 0 "someone used this Mac"
true & gone=$!; wait $gone
start "idle 400" touched $gone; ended 1 "ended"
start "idle 400" touched $$; sleep 0.3; runs || fail "it didn't wait for a touch"
echo "idle 0" >"$place/facts"; ended 0 "someone used this Mac"
while IFS='|' read -r when facts action; do
    # An app without a window, which has started something itself. The odd number of seconds tells it from others, and ends it if this test fails.
    long="61.$$$moments" app="$place/app 61.$$$moments"
    printf '#!/bin/bash\n/bin/sleep %s &\nwait\n' "$long" >"$app"; chmod +x "$app"
    start "idle 400 $facts" try "$place/shared$moments" "$place/samples$moments" "$place/log$moments" 2 60 "$action" - -- "$app"
    for _ in {1..100}; do [ "$(alive "$long")" != 2 ] || break; sleep 0.05; done
    sleep 1.5 # by then it sends events
    [ "$(alive "$long")" = 2 ] && runs || fail "$when: it doesn't run: $(cat "$place/said")"
    echo "idle 0 $facts" >"$place/facts"; touched="$(now)"
    # It takes 0.05 s, but other checks run beside this one.
    until [ "$(alive "$long")" = 0 ]; do perl -e 'exit($ARGV[0] - $ARGV[1] > 5)' "$(now)" "$touched" || fail "$when: left 5 s after the touch"; sleep 0.02; done
    slowest="$(perl -e 'my $t = $ARGV[0] - $ARGV[1]; printf "%.2f", $t > $ARGV[2] ? $t : $ARGV[2]' "$(now)" "$touched" "$slowest")"
    ended 0 "thrown away"; moments=$((moments + 1))
done <<'END'
before its window||none
at rest|window 1|none
while events are sent|window 1|roll:400,400
END
[ $moments = 3 ] || fail "a touch at only $moments moments"
start "idle 400 window 1" try - - - 1 1 none - -- /usr/bin/true; ended 2 "not for an app"
/bin/bash -c "/bin/sleep 62.$$ & wait" & app=$!
start "idle 400" end $app
for _ in {1..100}; do [ ! -s "$place/said" ] || break; sleep 0.05; done
[ "$(cat "$place/said")" = watching ] || fail "usage end doesn't say that it runs"
sleep 0.3; kill -0 $app 2>/dev/null && runs || fail "it didn't wait for a reason"
: >"$place/said"; echo "idle 400 locked 1" >"$place/facts"; ended 0 "the screen is locked" 2>/dev/null
code=0; wait $app 2>/dev/null || code=$?
[ $code = 137 ] && [ "$(alive "62.$$")" = 0 ] || fail "usage end left something"
echo "OK: $may answers to may, 4 to touched, 1 to end, no real app on made-up facts, and a touch at $moments moments of a run, all gone after $slowest s at most"
