#!/bin/bash
# Everything a change under blood/ has to pass. The slow steps run side by side, each with a database of its own.
# It opens no window and takes no focus; scripts/drive/play.sh is for that.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
WANTED="blood 0.0.19 "

have="$(blood --version 2>/dev/null)"
case "$have" in "$WANTED"*) ;; *) echo "FAIL  version: wanted ${WANTED% }, found ${have:-no blood}"; exit 1 ;; esac
if pgrep -f 'blood/scripts/measure|rust/scripts/check.sh' >/dev/null; then
    echo "FAIL  a measurement or the Rust check is running on this Mac; try again when it is done"; exit 1
fi
echo "ok    version: $have"

logs=build/check
rm -rf "$logs"; mkdir -p "$logs" build/db
lint() { blood --db build/db/lint --json lint 2>/dev/null | scripts/facts.py lint; }
names=() pids=()
# step NAME COMMAND.. starts one; the results are read below, in this order.
step() { local name="$1"; shift; "$@" >"$logs/$name.log" 2>&1 & names+=("$name") pids+=($!); }
step deps scripts/facts.py deps
step lines scripts/facts.py lines
step check blood --db build/db/check check
step lint lint
step test blood --db build/db/test test
step asan blood --db build/db/asan test --asan
step ubsan blood --db build/db/ubsan test --ubsan
step build blood --db build/db/build build mac.main -o build/mac

failed=0
for i in "${!names[@]}"; do
    name="${names[$i]}"
    if wait "${pids[$i]}"; then
        echo "ok    $name: $(tail -1 "$logs/$name.log")"
        [ "$name" != lines ] || sed '$d; s/^/        /' "$logs/$name.log"
    else
        failed=1
        echo "FAIL  $name"
        tail -40 "$logs/$name.log" | sed 's/^/        /'
    fi
done
exit $failed
