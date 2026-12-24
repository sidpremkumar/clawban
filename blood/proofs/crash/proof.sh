#!/bin/bash
# Stops both apps with faults and shows that the work comes back: proof.sh, about two minutes. Pictures go to proof/.
# The Mac windows stay behind the others and never take the keyboard, and the simulator runs without a window.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.blood/bin:$PATH" BLOOD_TOOLCHAIN=0.0.20
[[ "$(blood --version)" == "blood 0.0.20 "* ]] || { echo "This needs blood 0.0.20" >&2; exit 1; }
why=$(../../scripts/facts.py busy) || { echo "proof: $why" >&2; exit 1; }
work=$(mktemp -d) sim=""
# Ends what is left of our own apps, by process id: only programs inside our temporary folder, and each guard before its app.
end_ours() {
    local ours pid
    ours=$(ps -axo pid=,ppid=,comm= | awk -v dir="/${work##*/}/" 'index($0, dir) { up[$1] = $2 } END { for (p in up) print (up[p] in up ? 0 : 1), p }' | sort -n)
    while read -r _ pid; do [ -z "$pid" ] || kill "$pid" 2> /dev/null || true; done <<< "$ours"
}
trap 'end_ours; [ -z "$sim" ] || xcrun simctl delete "$sim"; rm -rf "$work"' EXIT

blood build --release --symbols
swiftc -O scripts/shot.swift -o "$work/shot"
app=$(scripts/bundle.sh "$work")

say() { echo "  $*"; }
fail() { echo "FAILED: $*" >&2; exit 1; }
start() { open -n -g "$app" --args "$work/$1"; }
until_there() { for _ in {1..75}; do [ -e "$work/$1" ] && return; sleep 0.2; done; fail "no $1"; }
is_open() { pgrep -f "MacOS/crash $work/$1" > /dev/null; }
until_closed() { for _ in {1..75}; do is_open "$1" || return 0; sleep 0.2; done; fail "$1 is still open"; }
picture() { until_there "$1/$2"; "$work/shot" "$(cat "$work/$1/$2")" "proof/mac-$2.png"; }
reports() { find "$work/$1" -name 'crash-*.txt' | wc -l | tr -d ' '; }
has_text() { grep -q '"draft":"Half a message about the gar"' "$work/$1/work.json" || fail "$1: the text is gone"; }
type_and() { mkdir -p "$work/$1"; printf 'click 200 90\nwait 300\ntype Half a message about the gar\nwait 300\ndone typed\nwait 2000\n%s' "$2" > "$work/$1/play.txt"; }

echo "Mac: three faults within a minute"
type_and quick $'click 100 176\n---\ndone back\nwait 2000\nclick 100 241\n---\nclick 100 241\n---\ndone board\nwait 2000\nquit\n'
start quick
picture quick typed
picture quick back
say "open again $(($(cat "$work/quick/running") - $(basename "$(find "$work/quick" -name 'crash-*.txt')" .txt | tr -dc 0-9))) ms after the fault"
for _ in {1..75}; do [ "$(reports quick)" = 3 ] && break; sleep 0.2; done
until_closed quick; sleep 3
[ "$(reports quick)" = 3 ] && ! is_open quick || fail "it went on after the third"
say "3 reports, and it stays closed"
start quick
picture quick board
until_closed quick; has_text quick
[ ! -e "$work/quick/running" ] || fail "a normal end left its mark"
cat "$(find "$work/quick" -name 'crash-*.txt' | sort | head -1)"

echo "Mac: waiting for the user, and killed from outside"
type_and waits $'click 100 176\n---\ndone waited\nwait 1000\nquit\n'; touch "$work/waits/wait"
type_and killed $'wait 20000\n---\ndone reopened\nwait 1000\nquit\n'
start waits; start killed
until_there killed/typed; kill -9 "$(cat "$work/killed/typed")"
until_closed killed; until_there waits/typed; until_closed waits; sleep 2
[ "$(reports waits)" = 1 ] && ! is_open waits && has_text waits || fail "waits"
[ "$(reports killed)" = 0 ] && ! is_open killed && has_text killed || fail "killed"
say "neither opened by itself, both kept the text, and only the fault left a report"

echo "iPhone simulator"
scripts/phone.sh
sim=$(xcrun simctl create "Blood crash proof" "iPhone 17 Pro")
xcrun simctl boot "$sim"
xcrun simctl bootstatus "$sim" -b > /dev/null
scripts/uitest.sh "$sim" proof
