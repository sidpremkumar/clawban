#!/bin/bash
# Everything a change under blood/ has to pass. The slow steps run side by side, each with a database of its own.
# It opens no window and takes no focus; scripts/drive/play.sh is for that.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
# Before you change it, see "At every Blood update" in AGENTS.md.
WANTED="blood 0.0.19 "

have="$(blood --version 2>/dev/null)"
case "$have" in "$WANTED"*) ;; *) echo "FAIL  version: wanted ${WANTED% }, found ${have:-no blood}"; exit 1 ;; esac
# One Blood check at a time on this Mac, and under `nice`, so that a Rust check beside it keeps most of the machine.
[ "${1:-}" = --alone ] || exec scripts/facts.py alone "$PWD/scripts/check.sh" --alone
if ! why="$(scripts/facts.py busy check)"; then echo "FAIL  busy: $why"; exit 1; fi
beside="$(scripts/facts.py busy timed)"
echo "ok    version: $have${beside:+, beside the Rust check}"

logs=build/check
rm -rf "$logs"; mkdir -p "$logs" build/db
lint() { blood --db build/db/lint --json lint 2>/dev/null | scripts/facts.py lint; }
names=() pids=()
# step NAME COMMAND.. starts one; the results are read below, in this order.
step() { local name="$1"; shift; "$@" >"$logs/$name.log" 2>&1 & names+=("$name") pids+=($!); }
# Whether only tests with "(timed)" in their name failed, and that beside a Rust check, which may be why.
only_timed() {
    [ -n "$beside" ] || beside="$(scripts/facts.py busy timed)"
    local all timed
    all="$(grep -c '^ *rerun: ' "$1")" timed="$(grep -c "^ *rerun: .*(timed)[^']*'" "$1")"
    [ -n "$beside" ] && [ "$timed" -gt 0 ] && [ "$timed" = "$all" ] && grep -q " failed=$timed .*refused=0" "$1"
}
step deps scripts/facts.py deps
step lines scripts/facts.py lines
step map scripts/facts.py map
step guard scripts/facts_tests.py
hands() { scripts/measure/usage_tests.py && scripts/drive/play_tests.sh; }
step hands hands
step bar scripts/bar_test.sh
step drain scripts/drain_test.sh
step frame scripts/frame_test.sh
step check blood --db build/db/check check
step lint lint
tests() { if [ "$1" = test ]; then blood --db build/db/test test; else blood --db "build/db/$1" test "--$1"; fi; }
for kind in test asan ubsan; do step $kind tests $kind; done
step box scripts/drive/box_tests.sh
step build blood --db build/db/build build mac.main -o build/mac

failed=0 again=()
for i in "${!names[@]}"; do
    name="${names[$i]}"
    if wait "${pids[$i]}"; then
        echo "ok    $name: $(tail -1 "$logs/$name.log")"
        [ "$name" != lines ] || sed '$d; s/^/        /' "$logs/$name.log"
    else
        if only_timed "$logs/$name.log"; then again+=("$name"); else failed=1; fi
        echo "FAIL  $name${beside:+, beside the Rust check}"
        tail -40 "$logs/$name.log" | sed 's/^/        /'
    fi
done

# A timed test that failed beside a Rust check gets one more run with the Mac to itself, and that result counts.
end=$((SECONDS + 1200))
for name in ${again[@]+"${again[@]}"}; do
    echo "wait  $name again, when the Mac is free"
    while ! why="$(scripts/facts.py busy timed)" && [ $SECONDS -lt $end ]; do sleep 2; done
    if [ -n "$why" ]; then
        failed=1; echo "FAIL  $name: not repeated within 20 minutes: $why"
    elif tests "$name" >"$logs/$name-again.log" 2>&1; then
        echo "ok    $name, alone: $(tail -1 "$logs/$name-again.log")"
    else
        failed=1; echo "FAIL  $name, alone"; tail -40 "$logs/$name-again.log" | sed 's/^/        /'
    fi
done
exit $failed
