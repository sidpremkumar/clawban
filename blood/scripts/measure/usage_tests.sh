#!/bin/bash
# Plays usage.swift's refusals and its stop at the first touch with made-up facts. No window, and nobody at the Mac is needed. Exit 75: something took over 5 s, maybe as the Mac is busy.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
usage="$PWD/build/usage" patience=20 slowest=0 may=0 moments=0
place="$(mktemp -d)" && [ -n "$place" ] || exit 1
trap 'rm -rf "$place"' EXIT
fail() { echo "FAIL  $*"; exit 1; }; late() { echo "FAIL  $*"; exit 75; }
if [ ! -e "$usage" ] || [ scripts/measure/usage.swift -nt "$usage" ]; then mkdir -p build && swiftc -O scripts/measure/usage.swift -o "$usage" || exit 1; fi
now() { perl -MTime::HiRes=time -e 'printf "%.3f", time'; }
# start FACTS ARGS..: starts it as $run with a file of facts, which the test can change. What it says goes to $place/said, by
# way of $hears, which ends once nobody holds the way open any more.
start() {
    : >"$place/said"; rm -f "$place/way"; mkfifo "$place/way" || exit 1
    echo "$1" >"$place/facts"; cat <"$place/way" >"$place/said" & hears=$!
    MEASURE_FAKE="$place/facts" MEASURE_PROBE="" "$usage" "${@:2}" >"$place/way" 2>&1 & run=$!
}
runs() { kill -0 "${1:-$run}" 2>/dev/null; }
# ended CODE WORDS [BEFORE]: it ends by itself within $patience seconds, by the clock, with that code and these words, on one line, after
# the line BEFORE. By then nothing it left behind can say more either.
ended() {
    local code=0 said from=$SECONDS
    while { runs || runs $hears; } && [ $((SECONDS - from)) -le $patience ]; do sleep 0.05; done
    ! runs || late "it still runs, and should say: $2"
    ! runs $hears || fail "something it left behind could still speak"
    wait "$run" || code=$?
    said="$(cat "$place/said")"
    [ -z "${3:-}" ] || { [[ "$said" == "$3"$'\n'* ]] || fail "it didn't begin with $3: $said"; said="${said#*$'\n'}"; }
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
# Behind the locked screen it is the other way round, and what can't be told counts as unlocked.
locked=0
while IFS='|' read -r facts code words; do
    start "$facts" may --locked; ended "$code" "$words"; locked=$((locked + 1))
done <<'END'
locked 1 since 300|0|
locked 1 since 400 idle 0|0|
locked 0 since 400|1|the screen isn't locked
locked ? since 400|1|nobody can tell whether
locked 1 since ?|1|nobody can tell since when
locked 1 since 299|1|the screen has been locked for 299 s
locked 1 since -9|1|the screen has been locked for -9 s
locked 1 since 400 mic 1|1|a microphone is in use
locked 1 since 400 playing Films|1|Films keeps the display awake
END
[ $locked = 9 ] || fail "only $locked answers behind the locked screen"
while IFS='|' read -r facts words; do
    start "locked 1 since 400" touched --locked $$; sleep 0.3; runs || fail "it didn't wait for the unlocking"
    echo "$facts" >"$place/facts.new"; mv "$place/facts.new" "$place/facts"; ended 0 "$words"
done <<'END'
locked 0 since 400|the screen isn't locked
locked ? since 400|nobody can tell whether
END
start "idle 0 locked 1" locked; ended 0 ""
start "idle 400 locked 0" locked; ended 1 ""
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
    until [ "$(alive "$long")" = 0 ]; do perl -e 'exit($ARGV[0] - $ARGV[1] > 5)' "$(now)" "$touched" || late "$when: left 5 s after the touch"; sleep 0.02; done
    slowest="$(perl -e 'my $t = $ARGV[0] - $ARGV[1]; printf "%.2f", $t > $ARGV[2] ? $t : $ARGV[2]' "$(now)" "$touched" "$slowest")"
    ended 0 "thrown away"; moments=$((moments + 1))
done <<'END'
before its window||none
at rest|window 1|none
while events are sent|window 1|roll:400,400
END
[ $moments = 3 ] || fail "a touch at only $moments moments"
start "idle 400 window 1" try - - - 1 1 none - -- /usr/bin/true; ended 2 "not for an app"
# ends N: usage end waits for its reason, says that and nothing else, and has ended the app and what that started 5 seconds later at the latest.
ends() {
    local code=0 from long="62.$$$1"
    /bin/bash -c "/bin/sleep $long & wait" & app=$!
    start "idle 400" end $app
    for _ in {1..100}; do [ ! -s "$place/said" ] || break; sleep 0.05; done
    [ -s "$place/said" ] || late "usage end said nothing yet"
    [ "$(cat "$place/said")" = watching ] || fail "usage end doesn't say that it runs"
    sleep 0.3; runs $app && runs || fail "it didn't wait for a reason"
    echo "idle 400 locked 1" >"$place/facts"; ended 0 "the screen is locked" watching 2>/dev/null
    # By the clock, for a busy Mac sleeps longer than it is told. What is late below, or stays, takes 12 s.
    from=$SECONDS; while runs $app && [ $((SECONDS - from)) -le 5 ]; do sleep 0.05; done
    ! runs $app || late "usage end left the app for 5 s"
    wait $app 2>/dev/null || code=$?
    [ $code = 137 ] && [ "$(alive "$long")" = 0 ] || fail "usage end left something"
}
ends 0
# The same with a usage that does one thing wrong. Each has to be seen.
cat >"$place/wrong" <<'END'
#!/bin/bash
kills() { kill -9 $(ps -axo pid=,ppid= | awk -v of="$1" '$2 == of { print $1 }') "$1"; }
echo watching
turns=0; until grep -q locked "$MEASURE_FAKE"; do [ $((turns += 1)) -lt 3000 ] || exit 1; sleep 0.02; done
[ "$WRONG" != talks ] || echo "one more word"
case "$WRONG" in late) (sleep 12; kills "$2") >/dev/null 2>&1 & ;; stays) sleep 12 & kills "$2" ;; *) kills "$2" ;; esac
echo "the screen is locked"
END
chmod +x "$place/wrong"
wrong=0
while IFS='|' read -r kind wanted words; do
    wrong=$((wrong + 1))
    (export WRONG=$kind; usage="$place/wrong" place="$place/$kind" patience=5; mkdir "$place" && ends $wrong) >"$place/$kind.told" 2>&1 &
    seen[wrong]=$! names[wrong]="$kind|$words" codes[wrong]=$wanted
done <<'END'
none|0|
talks|1|the screen is locked": one more word
late|75|usage end left the app for 5 s
stays|1|something it left behind could still speak
END
for i in 1 2 3 4; do
    code=0; wait "${seen[i]}" || code=$?
    kind="${names[i]%%|*}" words="${names[i]#*|}" told="$(cat "$place/${names[i]%%|*}.told")"
    if [ "$kind" = none ]; then [ $code != 75 ] || late "a usage that does nothing wrong: $told"; [ $code = 0 ] || fail "a usage that does nothing wrong was refused: $told"
    elif [ $code = 75 ] && [[ "$told" != *"$words"* ]]; then late "usage end $kind: $told"
    elif [ $code != "${codes[i]}" ] || [[ "$told" != *"$words"* ]]; then fail "nobody saw that usage end $kind: $told"; fi
done
echo "OK: $may answers to may, $locked behind the locked screen and 2 unlockings, 4 to touched, 1 to end and $((wrong - 1)) wrong ends seen, no real app on made-up facts, and a touch at $moments moments of a run, all gone after $slowest s at most"
