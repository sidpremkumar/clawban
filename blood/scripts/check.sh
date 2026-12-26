#!/bin/bash
# What a change under blood/ has to pass: always the facts, and of `blood check`, lint, the tests and the slow
# steps those that the change against the base (origin/main) needs. It names what it left out, and what it can't tell, it runs. Usage: check.sh [--all | --release | --base REF]
# --release is what the release job runs: all but the steps that are run by hand before (NOT_FOR_A_RELEASE in facts.py).
# The slow steps run side by side, each with a database of its own, which stays for the next time. With KEPT set, as in ci.yml, they begin with a copy
# of one that an earlier green check left there (kept.py). A release never does.
# It opens no window and takes no focus; scripts/drive/play.sh is for that.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
# Before you change it, see "At every Blood update" in AGENTS.md.
WANTED="blood 0.0.20 "

have="$(blood --version 2>/dev/null)"
case "$have" in "$WANTED"*) ;; *) echo "FAIL  version: wanted ${WANTED% }, found ${have:-no blood}"; exit 1 ;; esac
# One Blood check at a time on this Mac, and under `nice`, so that whoever works beside it keeps most of the machine.
if [ "${1:-}" != --alone ]; then
    case "$#${1:-}" in 0|1--all|1--release|2--base) ;; *) echo "usage: check.sh [--all | --release | --base REF]"; exit 2 ;; esac
    exec scripts/facts.py alone "$PWD/scripts/check.sh" --alone "$@"
fi
shift
# Told to stop, it ends its steps with all that these started, nothing else, and then itself. A job that GitHub cancels is killed before that is done, and the runner clears up.
ends() { local one; kill -STOP "$1"; for one in $(pgrep -P "$1"); do ends "$one"; done; kill -9 -- "-$1"; kill -9 "$1"; } 2>/dev/null
stops() { local one; trap '' INT TERM; for one in $(pgrep -P $$); do ends "$one"; done; trap - "$1"; kill -"$1" $$; }
for one in INT TERM; do trap "stops $one" $one; done
if ! why="$(scripts/facts.py busy check)"; then echo "FAIL  busy: $why"; exit 1; fi
echo "ok    version: $have, macOS $(sw_vers -productVersion | cut -d. -f1)"
[ "${1:-}" != --release ] || unset KEPT
[ -z "$(git status --porcelain .)" ] || changes=", and what isn't committed"
echo "      head $(git rev-parse HEAD), tree $(git rev-parse 'HEAD^{tree}')${changes:-}"
# How busy the Mac is, over 1, 5 and 15 minutes: a slow check may have that for a reason.
# And how many programs of ours run, wherever they come from: what an earlier check left behind shows here. Of anything else it says nothing.
ours() { ps -axo comm= | awk -F/ '$NF == "blood" { b++ } $NF ~ /^[Cc]lawban/ { c++ } /\/build\/db\/|\/rust\/target\// { t++ } END { printf "%d blood, %d clawban, %d of our tests", b, c, t }'; }
# Of the cores' time in the last second, as macOS may count threads that wait into its load.
busy() { top -l 2 -n 0 -s 1 | awk '/^CPU usage/ { idle = $7 } END { printf "%.0f%%", 100 - idle }'; }
load() { echo "      load $(sysctl -n vm.loadavg | tr -d '{}' | xargs), $(sysctl -n hw.ncpu) cores $(busy) busy; $(ours)"; }
load
chosen="$(scripts/facts.py chosen "$@")" || { echo "FAIL  chosen: scripts/facts.py can't say what to run"; exit 1; }
grep -v '^run ' <<<"$chosen"
# Whether the step NAME is to run, and with which packages, none for all.
runs() { grep -Eq "^run $1( |$)" <<<"$chosen"; }
packages() { sed -n "s/^run $1//p" <<<"$chosen"; }

logs=build/check
rm -rf "$logs"; mkdir -p "$logs" build/db
# `publishing` and `pack` take Sparkle out of build/. It is fetched before them, or several would do that at once, each in the others' way.
if runs publishing || runs pack; then pack/sparkle.sh >/dev/null || { echo "FAIL  sparkle: it can't be fetched, so nothing was run"; exit 1; }; fi
# Beside the tests, from a copy of the database that `check` just made: that is nearly all lint needs. Without a good one, or when it isn't clean, from nothing.
lint() {
    local lints='set -o pipefail; blood --db build/db/lint --json lint 2>/dev/null | scripts/facts.py lint'
    if runs check; then until [ -s "$logs/check.code" ]; do sleep 0.2; done; fi
    rm -rf build/db/lint
    if [ "$(cat "$logs/check.code" 2>/dev/null)" = 0 ] && cp -cRp build/db/check build/db/lint && bash -c "$lints"; then return; fi
    rm -rf build/db/lint
    scripts/kept.py run lint bash -c "$lints"
}
# What a step that failed said: its last 40 lines, and before them the first 20 further up that say what failed.
shows() { { tail -r "$1" | sed 1,40d | tail -r | grep -iE '^[[:space:]]*fail(ed)?[^[:alpha:]]' | head -20; tail -40 "$1"; } | sed 's/^/        /'; }
names=() pids=()
# step NAME COMMAND.. starts one; the results are read below, in this order.
# Runs what it is given without the lock that `facts.py alone` left open: a test looks at what the programs it starts were given.
# In a shell of its own, as bash would keep a copy of it for a function.
own() { (exec 9>&-; "$@"); }
step() { local name="$1"; shift; own "$@" >"$logs/$name.log" 2>&1 & names+=("$name") pids+=($!); }
some() { ! runs "$1" || step "$@"; }
# Whether a busy Mac may be why NAME failed: `test`, `box` and the hands' scripts end with 75 then. In a sanitizer's step it may be when no more than 10
# tests gave a wrong answer or came too late. What the sanitizer itself found, or a program that crashed, is red at once. LOG NAME CODE
only_late() {
    if [[ "$2" =~ ^(hands|box|test)$ ]]; then [ "$3" = 75 ]; return; fi
    [[ "$2" = *san ]] && ! grep -qE "Sanitizer: |^ *crash cases=" "$1" && grep -qE " failed=([1-9]|10) .*refused=0" "$1"
}
step deps scripts/facts.py deps
step lines scripts/facts.py lines
step map scripts/facts.py map
guard() { scripts/kept_tests.py && scripts/grouped_tests.py && scripts/facts_tests.py; }
step guard guard
hands() { scripts/measure/usage_tests.sh && scripts/measure/beside_tests.sh && scripts/drive/play_tests.sh && scripts/update/gate_tests.sh; }
some hands hands
publishing() {
    local one code=0 all=()
    for one in workflow_tests.rb signing_tests.rb plan_tests.sh tools_tests.sh publish_tests.sh; do "scripts/pack/$one" >"$logs/$one.log" 2>&1 & all+=("$! $one"); done
    for one in "${all[@]}"; do
        if wait "${one% *}"; then tail -1 "$logs/${one#* }.log"; else code=1; echo "FAIL  ${one#* }"; shows "$logs/${one#* }.log"; fi
    done
    return $code
}
some publishing publishing
some bar scripts/bar_test.sh
some drain scripts/drain_test.sh
some frame scripts/frame_test.sh
some drop scripts/drop_test.sh
# What `check` refuses has no tests to run: the steps with tests wait for its word.
check() { local code=0; scripts/kept.py run check blood --db build/db/check check || code=$?; echo $code >"$logs/check.code"; return $code; }
some check check
some lint lint
# shellcheck disable=SC2046 # the packages are a list
tests() {
    if runs check; then until [ -s "$logs/check.code" ]; do sleep 0.2; done; [ "$(cat "$logs/check.code")" = 0 ] || { echo "FAIL  not run, as check failed"; return 1; }; fi
    if [ "$1" = test ]; then local code=0; scripts/grouped.py $(packages test) || code=$?; echo $code >"$logs/test.code"; return $code; fi
    # Not beside the three groups: all five at once are more than the build Mac can carry, and tests come too late.
    if runs test; then until [ -s "$logs/test.code" ]; do sleep 0.2; done; fi
    scripts/kept.py run "$1" scripts/facts.py tests "$1" $(packages "$1")
}
some test tests test
for kind in asan ubsan; do some $kind tests $kind; done
some box scripts/drive/box_tests.sh
phone() { scripts/ios/files_tests.sh && scripts/ios/waits_tests.sh && scripts/ios/upload_tests.sh && scripts/ios/app_store_tests.sh; }
some phone phone
# Beside the tests, and one after the other, as they share a database: the programs of the last steps, and the app.
built=()
for name in engine mcp recover build; do if runs $name; then built+=($name); fi; done
[ ${#built[@]} = 0 ] || step build scripts/kept.py run build scripts/facts.py build "${built[@]}"

# What gets another run. The hands' scripts all do, as those after the late one didn't run.
alone() { case "$1" in hands) own hands ;; box) own scripts/drive/box_tests.sh ;; *) own scripts/grouped.py --again "$logs/$1.log" "$1" ;; esac; }
# The result of a step that went well, which is the last line that isn't about what was kept.
last() { grep -v '^kept ' "$1" | tail -1; }
failed=0 again=()
for i in "${!names[@]}"; do
    name="${names[$i]}"
    wait "${pids[$i]}"; code=$?
    if [ $code = 0 ]; then
        echo "ok    $name: $(last "$logs/$name.log")"
        [ "$name" != lines ] || sed '$d; s/^/        /' "$logs/$name.log"
        [ "$name${GITHUB_ACTIONS:+ there}" != "box there" ] || sed 's/^/        /' "$logs/$name.log"
    else
        if only_late "$logs/$name.log" "$name" $code; then again+=("$name"); else failed=1; fi
        echo "FAIL  $name"
        # What its programs say on their way stands before their results, and nothing else can tell why one ended there. The other has only what failed.
        if [ "$name" = box ] || [ "$name" = publishing ]; then sed 's/^/        /' "$logs/$name.log"; else shows "$logs/$name.log"; fi
    fi
done

# What was only late gets one more run with the Mac to itself, and that result counts.
end=$((SECONDS + 1200))
for name in ${again[@]+"${again[@]}"}; do
    echo "wait  $name again, when the Mac is free"
    while ! why="$(scripts/facts.py busy timed)" && [ $SECONDS -lt $end ]; do sleep 2; done
    if [ -n "$why" ]; then
        failed=1; echo "FAIL  $name: not repeated within 20 minutes: $why"
    elif { alone "$name" >"$logs/$name-again.log" 2>&1 & wait $!; }; then  # Beside it, as a signal is only heard while it waits.
        echo "ok    $name, alone: $(last "$logs/$name-again.log")"
    else
        failed=1; echo "FAIL  $name, alone"; shows "$logs/$name-again.log"
    fi
done

# These start real programs and look at the clock, so they come last, when nothing is built or tested any more. Beside each other they don't mind.
names=() pids=()
for name in engine mcp pack recover; do
    if [ $name = pack ]; then some pack scripts/pack/check.sh; else some $name "scripts/$name/check.sh" --built; fi
done
for i in "${!names[@]}"; do
    name="${names[$i]}"
    if wait "${pids[$i]}"; then echo "ok    $name: $(last "$logs/$name.log")"; else
        failed=1; echo "FAIL  $name"; shows "$logs/$name.log"
    fi
done
grep -h '^kept ' "$logs"/*.log | sed 's/^/      /'
[ $failed != 0 ] || [ -z "${KEPT:-}" ] || scripts/kept.py keep 2>&1 | sed 's/^/      /'
load
echo "      exit $failed"
exit $failed
