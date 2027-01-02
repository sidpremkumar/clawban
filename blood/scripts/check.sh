#!/bin/bash
# What a change under blood/ has to pass: always the facts, and of `blood check`, lint, the tests and the slow
# steps those that the change against the base (origin/main) needs. It names what it left out, and what it can't tell, it runs.
# Usage: check.sh [--all | --release | --slow | --sanitizers | --keep | --cones | --base REF]
# The sanitizers, `asan` and `ubsan`, run only with --all, and alone with --sanitizers: the daily run on main. The slow steps beside the tests a pull request
# leaves to main, unless it changes their own scripts (MOVED and OWN in facts.py). There the release check runs three of them, and the others run alone
# with --slow, after the release (slow.yml): after the programs they start are built, two at a time, and `box` alone.
# --release is what the release job runs: check, lint, the build, and what guards updating and coming back after a crash, publishing, pack and recover
# (FOR_A_RELEASE in facts.py). Neither the tests, the sanitizers, the iPhone's scripts nor the other slow steps are its.
# With CLAWBAN_PROOFS=1, a green check leaves behind which steps were right on which tree, and --release leaves out what is proven so (proofs.py).
# The slow steps run side by side, each with a database of its own, which stays for the next time.
# A PR's check and --keep begin from a copy of main's kept database where there is one (`take` in facts.py), and write nothing there. --keep is
# main's own run after a release (slow.yml): check, lint, the build and all tests, and when they pass, what they leave is kept for the next checks.
# Once in 20 hours (FRESH_HOURS) --keep begins from nothing; red then, what is kept is thrown away, so that no check goes on from it. What a PR's
# check proved from a copy counts for the release check too (proofs.py), which runs the rest from nothing; publish.sh builds the beta from nothing.
# Beside what is kept lie the cones of all tests of that green run. A PR's check from a copy runs only the tests whose cone isn't one of those, and
# counts the others as left out ("the same code as main's green run"), unless facts.py whole_why says why all that it reaches run (grouped.py).
# A PR's check that passes offers its database and cones beside what is kept (`offer`), and main takes them in place of a fill when it comes to have
# exactly that tree (`adopt`, slow.yml), and --release at its start also one of a tree that main has behind it; nothing of it reaches another PR.
# --cones lists the cones of what is kept when it has none, and runs nothing.
# It opens no window and takes no focus; scripts/drive/play.sh is for that.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
# Before you change it, see "At every Blood update" in AGENTS.md.
WANTED="blood 0.0.30 "

have="$(blood --version 2>/dev/null)"
case "$have" in "$WANTED"*) ;; *) echo "FAIL  version: wanted ${WANTED% }, found ${have:-no blood}"; exit 1 ;; esac
# As many Blood checks at a time as this Mac has places for, each under `nice`, so that whoever works beside them keeps most of the machine.
if [ "${1:-}" != --placed ]; then
    case "$#${1:-}" in 0|1--all|1--release|1--slow|1--sanitizers|1--keep|1--cones|2--base) ;; *) echo "usage: check.sh [--all | --release | --slow | --sanitizers | --keep | --cones | --base REF]"; exit 2 ;; esac
    # main's release check, first, at once and without a place: the green check of a PR of main's tree becomes main's database for the next checks, or
    # that of the tree of a commit behind it on main, newer than what is kept, as of that commit (facts.py adopt). So no merge meanwhile throws an
    # offer away, as the next push cancels this check and its tree is no longer main's. It renames a folder under a lock, and fails nothing.
    if [ "${1:-}" = --release ]; then echo "      $(scripts/facts.py kept adopt "$(git rev-parse HEAD)" "$(git rev-parse 'HEAD^{tree}')" --behind 2>&1)"; fi
    # A release that has only small steps left, or none, needs no place, so it neither waits for a PR's check nor holds one up. Under `nice` as well.
    if [ "${CLAWBAN_PROOFS:-}" = 1 ] && [ "${1:-}" = --release ] && scripts/proofs.py light "$@"; then
        echo "      no place needed: what a green check proved isn't run again, and little is left"
        cur_nice="$(ps -o nice= -p $$ | tr -d ' ')"
        if [ "${cur_nice:-0}" -lt 5 ]; then exec nice -n $((5 - cur_nice)) "$PWD/scripts/check.sh" --placed "$@"; fi
        exec "$PWD/scripts/check.sh" --placed "$@"
    fi
    exec scripts/facts.py placed "$PWD/scripts/check.sh" --placed "$@"
fi
shift
# Told to stop, it ends its steps with all that these started, nothing else, and then itself. A job that GitHub cancels is killed before that is done, and the runner clears up.
ends() { local one; kill -STOP "$1"; for one in $(pgrep -P "$1"); do ends "$one"; done; kill -9 -- "-$1"; kill -9 "$1"; } 2>/dev/null
stops() { local one; trap '' INT TERM; for one in $(pgrep -P $$); do ends "$one"; done; trap - "$1"; kill -"$1" $$; }
for one in INT TERM; do trap "stops $one" $one; done
if ! why="$(scripts/facts.py busy check)"; then echo "FAIL  busy: $why"; exit 1; fi
echo "ok    version: $have, macOS $(sw_vers -productVersion | cut -d. -f1)"
[ -z "$(git status --porcelain .)" ] || changes=", and what isn't committed"
echo "      head $(git rev-parse HEAD), tree $(git rev-parse 'HEAD^{tree}')${changes:-}"
# How busy the Mac is, over 1, 5 and 15 minutes: a slow check may have that for a reason.
# And how many programs of ours run, wherever they come from: what an earlier check left behind shows here. Of anything else it says nothing.
ours() { ps -axo comm= | awk -F/ '$NF == "blood" { b++ } $NF ~ /^[Cc]lawban/ { c++ } /\/build\/db\// { t++ } END { printf "%d blood, %d clawban, %d of our tests", b, c, t }'; }
# Of the cores' time in the last second, as macOS may count threads that wait into its load.
busy() { top -l 2 -n 0 -s 1 | awk '/^CPU usage/ { idle = $7 } END { printf "%.0f%%", 100 - idle }'; }
# What those programs that this check didn't start cost: how many, how old, and their processor time, without names or paths.
others() { scripts/facts.py others $$; }
# How fast this check gets on: a fixed small piece of work on one core and on all, a small write with fsync, and its nice value and whether macOS keeps
# it in the background. Numbers only.
pace() { scripts/facts.py pace .; }
load() { echo "      load $(sysctl -n vm.loadavg | tr -d '{}' | xargs), $(sysctl -n hw.ncpu) cores $(busy) busy; $(ours)"; others; pace; }
load
# --cones: only the cones of all tests, listed from a copy of what is kept and left beside it, when it is of this head and has none. Nothing runs.
if [ "${1:-}" = --cones ]; then
    mkdir -p build/db
    took="$(scripts/facts.py kept take)"; echo "      database: $took"
    code=0
    if [[ "$took" != "from main's database of "* ]]; then echo "FAIL  cones: nothing is kept to list them for"; code=1
    elif said="$(scripts/facts.py beside scripts/grouped.py --cones)"; then echo "ok    $said"; said="$(scripts/facts.py kept cones "$(git rev-parse HEAD)")" || code=1; echo "      $said"
    else code=1; echo "FAIL  $said"; fi
    load
    echo "      exit $code"
    exit $code
fi
chosen="$(scripts/facts.py chosen "$@")" || { echo "FAIL  chosen: scripts/facts.py can't say what to run"; exit 1; }
# What green checks proved, for exactly what is here. Without `proofs`, or when anything about them is in doubt, all that was chosen runs.
proofs=""
if [ "${CLAWBAN_PROOFS:-}" = 1 ]; then proofs="$(scripts/proofs.py keys 2>&1)" || { echo "$proofs"; proofs=""; }; fi
if [ -n "$proofs" ] && [ "${1:-}" = --release ]; then
    if less="$(scripts/proofs.py left "$proofs" <<<"$chosen")" && [ -n "$less" ]; then chosen="$less"; fi
fi
grep -v '^run ' <<<"$chosen"
# Whether the step NAME is to run, and with which packages, none for all.
runs() { grep -Eq "^run $1( |$)" <<<"$chosen"; }
packages() { sed -n "s/^run $1//p" <<<"$chosen"; }

logs=build/check
rm -rf "$logs"; mkdir -p "$logs" build/db
took=""
case "${1:-}" in --all | --release | --sanitizers | --slow) ;; *) took="$(scripts/facts.py kept take "$@")"; echo "      database: $took" ;; esac
# A PR's check that began from main's database runs the tests whose cone isn't main's (grouped.py), and main's fill keeps the cones of all.
by="" base="origin/main"
[ "${1:-}" != --base ] || base="$2"
if [ "${1:-}" = --keep ]; then by=keep; elif [[ "$took" = "from main's database "* ]]; then by=cone; fi
# All cores' time now, and again at the end: how busy the Mac was while this check ran (`facts.py times`).
scripts/facts.py ticks >"$logs/check.ticks"
# `publishing` and `pack` take Sparkle out of build/. It is fetched before them, or several would do that at once, each in the others' way.
if runs publishing || runs pack; then pack/sparkle.sh >/dev/null || { echo "FAIL  sparkle: it can't be fetched, so nothing was run"; exit 1; }; fi
# Beside the tests, from a copy of the database that `check` just made: that is nearly all lint needs. Without a good one, from nothing.
lint() {
    if runs check; then until [ -s "$logs/check.code" ]; do sleep 0.2; done; fi
    rm -rf build/db/lint
    if [ "$(cat "$logs/check.code" 2>/dev/null)" = 0 ]; then cp -cRp build/db/check build/db/lint || rm -rf build/db/lint; fi
    scripts/facts.py beside blood --db build/db/lint --json lint 2>/dev/null | scripts/facts.py lint
    # Blood ends with 1 for any warning, also one that is accepted. Which count is for facts.py to say, and any other end is a failure.
    local ends=("${PIPESTATUS[@]}")
    [ "${ends[0]}" -le 1 ] && [ "${ends[1]}" = 0 ]
}
# What a step that failed said: its last 40 lines, and before them the first 20 further up that say what failed.
shows() { { tail -r "$1" | sed 1,40d | tail -r | grep -iE '^[[:space:]]*fail(ed)?[^[:alpha:]]' | head -20; tail -40 "$1"; } | sed 's/^/        /'; }
names=() pids=()
# step NAME COMMAND.. starts one; the results are read below, in this order.
# Runs what it is given without the lock that `facts.py placed` left open or CLAWBAN_CHECK_REACH: a test looks at what the programs it starts were given, and guard runs facts.chosen itself.
# In a shell of its own, as bash would keep a copy of it for a function.
own() { (exec 9>&-; unset CLAWBAN_CHECK_REACH; "$@"); }
step() { local name="$1"; shift; timed "$name" own "$@" >"$logs/$name.log" 2>&1 & names+=("$name") pids+=($!); }
# With --slow, the slow steps wait until all else is done ("after" of `facts.py chosen`, MOVED there): see below.
after=" $(sed -n 's/^after //p' <<<"$chosen") " later=()
some() { runs "$1" || return 0; if [[ "$after" = *" $1 "* ]]; then later+=("$*"); else step "$@"; fi; }
# `facts.py beside` stands before every step that keeps the Mac busy: it lets another check's second run go first. This is for a step that is a function here.
beside() { export logs; export -f shows timed "$1"; scripts/facts.py beside bash -c "$1"; }
# Whether a busy Mac may be why NAME failed: `test`, `box`, `guard` and the hands' scripts end with 75 then. In a sanitizer's step it may be when no more than 10
# tests gave a wrong answer or came too late. What the sanitizer itself found, or a program that crashed, is red at once. LOG NAME CODE
# In a PR's check, guard gets its second run alone whatever it failed with, and `test` ends with 75 also for up to 10 tests that failed: right alone
# is green, with "failed once, right alone" in the log and the PR's result; a real fault fails twice.
only_late() {
    if [[ "$2" =~ ^(guard|tree)$ ]] && [ -n "$pull" ]; then return 0; fi
    if [[ "$2" =~ ^(guard|tree|hands|box|test)$ ]]; then [ "$3" = 75 ]; return; fi
    [[ "$2" = *san ]] && ! grep -qE "Sanitizer: |^ *crash cases=" "$1" && grep -qE " failed=([1-9]|10) .*refused=0" "$1"
}
# A PR's check, not main's: there a test or guard that failed gets one more run alone (`grouped.py`, `only_late`), and box may pass unseen (below).
pull=yes; for one in "$@"; do case "$one" in --release | --slow | --all | --sanitizers | --keep) pull="" ;; esac; done
# The tests that a run of unittest names as failed, for "failed once, right alone: guard (a, b)".
failures() { sed -nE 's/^(FAIL|ERROR): ([a-zA-Z0-9_]+) .*/\2/p' "$1" | sort -u | paste -sd, - | sed 's/,/, /g'; }
# timed NAME COMMAND.. runs COMMAND and writes NAME.time: when it began and ended, in seconds since the check began, the processor time of all it
# ran and waited for, and all cores' time before and after (scripts/facts.py ticks). `facts.py times` reads them at the end.
timed() {
    local name="$1" from=$SECONDS before code TIMEFORMAT="%U %S"; shift
    before="$(scripts/facts.py ticks)"
    { time "$@" 2>&3 3>&-; } 3>&2 2>"$logs/$name.cpu"; code=$?
    echo "$from $SECONDS $(tail -1 "$logs/$name.cpu") $before $(scripts/facts.py ticks)" >"$logs/$name.time"
    rm -f "$logs/$name.cpu"
    return $code
}
# These run in every check, unless they are proven.
always() { if grep -q "^left $1: " <<<"$chosen"; then return 0; fi; step "$@"; }
always deps scripts/facts.py deps
always map scripts/facts.py map
# Guard's scripts side by side, as most of their time they wait for the programs that they start; facts_tests.py runs its own tests in parts too.
# What each said comes in this order, and it ends as the worst of them: anything wrong, else 75 when only a time limit was, as one after the other.
guards() {
    local one n code worst=0 pids=() out
    out="$(mktemp -d)" || return 1
    for one in scripts/grouped_tests.py scripts/facts_tests.py scripts/workshop/facts_tests.py; do "$one" >"$out/${#pids[@]}" 2>&1 & pids+=($!); done
    for n in "${!pids[@]}"; do
        wait "${pids[$n]}"; code=$?; cat "$out/$n"
        if [ "$code" != 0 ] && { [ "$worst" = 0 ] || [ "$worst" = 75 ]; }; then worst=$code; fi
    done
    rm -rf "$out"
    return "$worst"
}
guard() { guards; }
# Guard without the tests that read only scripts (APART in facts.py), in a PR's check that changes none of those.
tree() { CLAWBAN_GUARD=tree guards; }
# Sequence guard/tree after the peak Blood compile/test wave (and behind `beside`) so its subprocess timeouts aren't starved.
run_guard() {
    if runs test; then until [ -s "$logs/test.code" ]; do sleep 0.2; done
    elif runs check; then until [ -s "$logs/check.code" ]; do sleep 0.2; done; fi
    export -f "$1" guards
    scripts/facts.py beside bash -c "$1"
}
always guard run_guard guard
some tree run_guard tree
hands() { scripts/measure/usage_tests.sh && scripts/measure/beside_tests.sh && scripts/drive/play_tests.sh && scripts/update/gate_tests.sh; }
some hands beside hands
publishing() {
    local one code=0 all=()
    # Each with its own times, as publishing.NAME in the table at the end.
    for one in workflow_tests.rb signing_tests.rb plan_tests.sh tools_tests.sh publish_tests.sh; do timed "publishing.${one%.*}" "scripts/pack/$one" >"$logs/$one.log" 2>&1 & all+=("$! $one"); done
    for one in "${all[@]}"; do
        if wait "${one% *}"; then tail -1 "$logs/${one#* }.log"; else code=1; echo "FAIL  ${one#* }"; shows "$logs/${one#* }.log"; fi
    done
    return $code
}
some publishing beside publishing
some bar scripts/bar_test.sh
some drain scripts/drain_test.sh
some frame scripts/frame_test.sh
some drop scripts/drop_test.sh
# What `check` refuses has no tests to run. The three groups begin beside it all the same: `blood test` checks what it runs by itself, and the wait was
# a third of the check. The sanitizers, which come after them, wait for its word.
check() { local code=0; scripts/facts.py beside blood --db build/db/check check --all-errors || code=$?; echo $code >"$logs/check.code"; return $code; }
some check check
some lint lint
# shellcheck disable=SC2046 # the packages are a list
tests() {
    if [ "$1" = test ]; then local code=0; CLAWBAN_AGAIN_FAILED="${pull:-}" CLAWBAN_TESTS_BY="${by:-}" CLAWBAN_TESTS_BASE="${base:-origin/main}" scripts/facts.py beside scripts/grouped.py $(packages test) || code=$?; echo $code >"$logs/test.code"; return $code; fi
    if runs check; then until [ -s "$logs/check.code" ]; do sleep 0.2; done; [ "$(cat "$logs/check.code")" = 0 ] || { echo "FAIL  not run, as check failed"; return 1; }; fi
    # Not beside the three groups: all five at once are more than the build Mac can carry, and tests come too late.
    if runs test; then until [ -s "$logs/test.code" ]; do sleep 0.2; done; fi
    scripts/facts.py beside scripts/facts.py tests "$1" $(packages "$1")
}
some test tests test
for kind in asan ubsan; do some $kind tests $kind; done
some box scripts/facts.py beside scripts/drive/box_tests.sh
phone() { scripts/ios/files_tests.sh && scripts/ios/upload_tests.sh && scripts/ios/app_store_tests.sh; }
some phone phone
# The way to the iPhone, in Swift: its own tests, between two ends on this Mac. link/check.sh has it with a real engine, by hand.
link() { python3 -m py_compile link/relay/relay.py && swift test --package-path link --scratch-path build/link/test; }
some link beside link
# Beside the tests, and one after the other, as they share a database: the programs of the last steps, and the app.
built=()
for name in engine mcp workshop recover landing build; do if runs $name; then built+=($name); fi; done
# What is kept has all programs built.
[ "${1:-}" != --keep ] || built=(engine mcp workshop recover landing build)
[ ${#built[@]} = 0 ] || step build scripts/facts.py beside scripts/facts.py build "${built[@]}"

# What gets another run. The hands' and the guard's scripts all do, as those after the late one didn't run.
quiet() { own scripts/facts.py quiet $((end - SECONDS)) "$@"; }
# Of box, only the programs that were late, as its first run names them: the others' results stand.
# shellcheck disable=SC2046 # the programs are a list
# In a PR's check, box waits for a quiet Mac until `soon`, at most 30 s, and then runs all the same.
alone() {
    case "$1" in
        guard|tree) export -f "$1" guards; quiet bash -c "$1" ;;
        hands) export -f "$1"; quiet bash -c "$1" ;;
        box) if [ -n "${pull:-}" ]; then own scripts/facts.py quiet $((soon - SECONDS)) --anyway scripts/drive/box_tests.sh $(sed -n 's/^to run again://p' "$logs/box.log"); else quiet scripts/drive/box_tests.sh $(sed -n 's/^to run again://p' "$logs/box.log"); fi ;;
        *) quiet scripts/grouped.py --again "$logs/$1.log" "$1" ;;
    esac
}
# For the proofs: what was right at its first run, and what was wrong. What was right only alone is neither.
failed=0 again=() right=() wrong=()
for i in "${!names[@]}"; do
    name="${names[$i]}"
    wait "${pids[$i]}"; code=$?
    if [ $code = 0 ]; then
        right+=("$name")
        echo "ok    $name: $(tail -1 "$logs/$name.log")"
        [ "$name${GITHUB_ACTIONS:+ there}" != "box there" ] || sed 's/^/        /' "$logs/$name.log"
        [ "$name" != test ] || grep -E '^(group |left out: |all that is reached runs: |cones: )' "$logs/$name.log" | sed 's/^/      /'
    else
        if only_late "$logs/$name.log" "$name" $code; then again+=("$name"); echo $code >"$logs/$name.first"; else failed=1; wrong+=("$name"); fi
        echo "FAIL  $name"
        # What its programs say on their way stands before their results, and nothing else can tell why one ended there. The other has only what failed.
        if [ "$name" = box ] || [ "$name" = publishing ]; then sed 's/^/        /' "$logs/$name.log"; else shows "$logs/$name.log"; fi
        [ "$name" != test ] || grep -E '^(group |left out: |all that is reached runs: |cones: )' "$logs/$name.log" | sed 's/^/      /'
    fi
done

# What was only late gets one more run while no check on this Mac builds or tests, and that result counts. But in a PR's check, a box that was only
# late again passes, as "late, not seen", with what it couldn't look at: a busy Mac is no fault of the PR. What it did see wrong still fails, and
# so does a second late box in slow.yml, --all or wherever it runs but a PR's check.
unseen() { grep -E '^ *late |took longer than' "$1" | sed -E 's/^ *(late|FAIL) +//; s/: this Mac was too busy to look$//' | head -6 | paste -sd ';' - | sed 's/;/; /g'; }
end=$((SECONDS + 1200))
for name in ${again[@]+"${again[@]}"}; do
    echo "wait  $name again, when the Mac is free"
    asked=$SECONDS soon=$end
    # In a PR's check, box waits 30 s at most: as it passes when it is late again, a busy Mac is no reason to hold up the PR.
    if [ "$name" = box ] && [ -n "$pull" ]; then soon=$((SECONDS + 30)); fi
    while ! why="$(scripts/facts.py busy timed)" && [ $SECONDS -lt $soon ]; do sleep 2; done
    echo "      waited $((SECONDS - asked)) s for that"
    if [ -n "$why" ] && [ "$name" = box ] && [ -n "$pull" ]; then echo "      not free after 30 s: it runs all the same"; why=""; fi
    if [ -n "$why" ]; then
        failed=1; wrong+=("$name"); echo "FAIL  $name: not repeated within 20 minutes: $why"
    elif { timed "$name-again" alone "$name" >"$logs/$name-again.log" 2>&1 & wait $!; }; then  # Beside it, as a signal is only heard while it waits.
        echo "ok    $name, alone: $(tail -1 "$logs/$name-again.log")"
        grep '^failed once, right alone: ' "$logs/$name-again.log" || true
        if [[ "$name" =~ ^(guard|tree)$ ]] && [ "$(cat "$logs/$name.first")" != 75 ]; then f="$(failures "$logs/$name.log")"; echo "failed once, right alone: $name${f:+ ($f)}"; fi
    elif [ $? = 75 ] && [ "$name" = box ] && [ -n "$pull" ]; then
        echo "late  box, not seen: $(unseen "$logs/box-again.log" || true), as this Mac was too busy to look, also alone"
    else
        failed=1; wrong+=("$name"); echo "FAIL  $name, alone"; shows "$logs/$name-again.log"
    fi
done

# These start real programs and look at the clock, so they come last, when this check builds and tests nothing any more. Beside each other they don't mind.
names=() pids=()
for name in engine mcp workshop pack recover landing; do
    if [ $name = pack ]; then some pack scripts/facts.py beside scripts/pack/check.sh; else some $name scripts/facts.py beside "scripts/$name/check.sh" --built; fi
done
for i in "${!names[@]}"; do
    name="${names[$i]}"
    if wait "${pids[$i]}"; then right+=("$name"); echo "ok    $name: $(tail -1 "$logs/$name.log")"; else
        failed=1; wrong+=("$name"); echo "FAIL  $name"; shows "$logs/$name.log"
    fi
done
# With --slow: the slow steps, after their programs are built and all else, two at a time, and `box`, which counts frames, alone, so that none of them is
# starved. One that was only late gets one more run, alone.
batches=() pair=""
for one in "${later[@]+"${later[@]}"}"; do
    if [ "${one%% *}" = box ]; then batches+=("$one"); elif [ -z "$pair" ]; then pair="$one"; else batches+=("$pair|$one"); pair=""; fi
done
[ -z "$pair" ] || batches+=("$pair")
# What was only late (hands and box can be) runs again once the others of its pair are done, by `alone` as above.
shown() { if [ "$1" = box ] || [ "$1" = publishing ]; then sed 's/^/        /' "$2"; else shows "$2"; fi; }
for batch in "${batches[@]+"${batches[@]}"}"; do
    IFS='|' read -ra ones <<<"$batch"
    names=() pids=() late=()
    # shellcheck disable=SC2086 # NAME COMMAND.., as `some` was given it
    for one in "${ones[@]}"; do step $one; done
    for j in "${!names[@]}"; do
        name="${names[$j]}"
        wait "${pids[$j]}"; code=$?
        if [ $code = 0 ]; then
            echo "ok    $name: $(tail -1 "$logs/$name.log")"
            [ "$name${GITHUB_ACTIONS:+ there}" != "box there" ] || sed 's/^/        /' "$logs/$name.log"
        elif only_late "$logs/$name.log" "$name" $code; then
            late+=("$name"); echo "late  $name"
        else
            failed=1; echo "FAIL  $name"; shown "$name" "$logs/$name.log"
        fi
    done
    for name in "${late[@]+"${late[@]}"}"; do
        echo "wait  $name again, alone"
        end=$((SECONDS + 1200))
        if { timed "$name-again" alone "$name" >"$logs/$name-again.log" 2>&1 & wait $!; }; then echo "ok    $name, alone: $(tail -1 "$logs/$name-again.log")"; else
            failed=1; echo "FAIL  $name, alone"; shown "$name" "$logs/$name-again.log"
        fi
    done
done
# Only what passed whole, and is committed. Red from nothing, what is kept may be what made the checks green: it goes.
if [ "${1:-}" = --keep ]; then
    if [ $failed != 0 ] && [[ "$took" = "from nothing: "* ]]; then echo "      not kept: the check from nothing failed; $(scripts/facts.py kept drop)"
    elif [ $failed != 0 ]; then echo "      not kept: the check failed"
    elif [ -n "$(git status --porcelain .)" ] || [ -n "$(git status --porcelain --untracked-files=no)" ]; then echo "      not kept: what is checked out isn't committed"
    else said="$(scripts/facts.py kept keep "$(git rev-parse HEAD)")" || failed=1; echo "      $said"; fi
fi
# A PR's check that passed as a whole, of what is committed: its database and cones, for main to take when main comes to have exactly this tree.
# As --keep, what isn't committed under blood/ counts, and of the rest only tracked files: the build Mac's checkouts keep what is untracked elsewhere.
# One that ran only what PRs taken out of its bundle reach (CLAWBAN_CHECK_REACH) didn't pass as a whole on this tree, and offers nothing.
# One whose test step didn't run offers main's cones with it (--untested): nothing changed that a test is about, so they hold.
if [ "${1:-}" = --base ] && [ -z "${CLAWBAN_CHECK_REACH:-}" ] && [ $failed = 0 ] && [ -z "$(git status --porcelain .)" ] && [ -z "$(git status --porcelain --untracked-files=no)" ]; then echo "      $(scripts/facts.py kept offer "$(git rev-parse 'HEAD^{tree}')" $(runs test || echo --untested) 2>&1)"; fi
echo "$(scripts/facts.py ticks) $SECONDS" >>"$logs/check.ticks"
scripts/facts.py times "$logs"
# Only a check that was green as a whole proves anything. `build` may have built other programs than the app: then it proves nothing.
if [ -n "$proofs" ]; then
    proven=()
    for name in ${right[@]+"${right[@]}"}; do if [ "$name" != build ] || runs build; then proven+=("$name"); fi; done
    if [ $failed = 0 ]; then scripts/proofs.py keep "$proofs" ${proven[@]+"${proven[@]}"} 2>&1; else scripts/proofs.py drop "$proofs" ${wrong[@]+"${wrong[@]}"} 2>&1; fi
fi
load
echo "      exit $failed"
exit $failed
