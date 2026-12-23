#!/bin/bash
# Sets blood/store against the Rust app's own store, in a temporary folder with made-up boards, then kills it 40 times while
# it saves. The Rust side is the trial's, spikes/storage/rust-check. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/Library/Caches/clawban-blood-trials/target}"
if ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
if [ "${1:-}" != --built ]; then
    mkdir -p build/db
    nice blood --db build/db/build build store.rounds.main -o build/rounds || exit 1
    nice cargo build --release --locked --quiet --manifest-path spikes/storage/rust-check/Cargo.toml || exit 1
fi
BLOOD="$PWD/build/rounds" RUST="$CARGO_TARGET_DIR/release/storage-rust-check"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/clawban-store.XXXXXX")" && [ -n "$TMP" ] && cd "$TMP" || exit 1

failed=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; failed=1; }
check() { local what="$1"; shift; if "$@" >last.txt 2>&1; then ok "$what"; else bad "$what: $(tail -1 last.txt)"; fi; }
refuses() { local what="$1"; shift; if "$@" >last.txt 2>&1; then bad "$what: it was accepted"; else ok "$what: $(tail -1 last.txt | sed "s|$TMP/||" | cut -c1-130)"; fi; }
blood() { local home="$1"; shift; CLAWBAN_HOME="$TMP/$home" "$BLOOD" "$@"; }
rust() { local home="$1"; shift; CLAWBAN_HOME="$TMP/$home" "$RUST" "$@"; }
same() { cmp "$1/$3" "$2/$3"; }
until_says() { for _ in $(seq 400); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.02; done; return 1; }

for kind in demo salted; do
    rust $kind demo >/dev/null || exit 1
    # Unknown keys at five levels, and hard text, numbers and dates.
    [ $kind = demo ] || rust salted salt >/dev/null || exit 1
    cp -Rp $kind $kind-copy; cp -Rp $kind $kind-edit
    read -r card column board < <(rust $kind pick)
    check "$kind: Blood opens it and writes it back" blood $kind-copy copy
    check "$kind: the same bytes as Rust's" same $kind $kind-copy workspace.json
    check "$kind: Blood moves a card and renames a board" blood $kind-edit edit "$card" "$column" "$board" "Renamed by Blood ✅"
    check "$kind: Rust finds these two edits and nothing else" rust $kind-edit compare "$TMP/$kind" "$card" "$column" "$board" "Renamed by Blood ✅"
    grep -q "Rust writes: true" last.txt && ok "$kind: and the bytes are what Rust writes" || bad "$kind: the bytes differ from Rust's"
done

# Rust itself drops unknown keys that lie deeper, so for these Blood's own bytes count.
cp -Rp salted deep
python3 - deep/workspace.json <<'P'
import json, sys
def salt(x):
    for v in x.values() if isinstance(x, dict) else x if isinstance(x, list) else []: salt(v)
    if isinstance(x, dict) and ("id" in x or "threadID" in x or "schema" in x or "issueID" in x): x["zzNew"] = {"a": [1, None]}
file = json.load(open(sys.argv[1])); salt(file)
open(sys.argv[1], "w").write(json.dumps(file, indent=2, sort_keys=True, ensure_ascii=False))
print(json.dumps(file).count("zzNew"), "more unknown keys, in every record with an id")
P
blood deep copy && cp -Rp deep deep-copy && check "deep: Blood writes it" blood deep-copy copy
check "deep: the same bytes" same deep deep-copy workspace.json
check "deep: Rust opens it" rust deep-copy open
python3 -c 'import sys; n = open("deep-copy/workspace.json").read().count("zzNew"); print(n); sys.exit(n < 20)' >last.txt && ok "deep: $(cat last.txt) unknown keys are still there" || bad "deep: unknown keys are gone"

rust demo settings >/dev/null || exit 1
cp -Rp demo prefs
check "settings: Blood reads Rust's and writes them" blood prefs prefs
check "settings: Rust reads them and writes the same bytes as at first" rust prefs settings
check "settings: the same bytes" same demo prefs settings.json

mkfifo pipe; cp -Rp demo held
hold() { # who, the other
    "$1" held hold <pipe >"held-$1.txt" 2>&1 & exec 3>pipe
    until_says "held-$1.txt" "held by" || bad "$1 didn't get the folder"
    refuses "$2 while $1 has it" "$2" held open
    exec 3>&-; wait $!
    check "$2 once $1 let go" "$2" held open
}
hold blood rust; hold rust blood

cp -Rp salted killed
rounds=40 lost=0 left=0 confirmed=0
for n in $(seq $rounds); do
    # The new process empties it only once it runs, and until then the last one's numbers would count.
    rm -f churn.txt
    CLAWBAN_HOME="$TMP/killed" "$BLOOD" churn >churn.txt 2>&1 & pid=$!
    until_says churn.txt "^1$" || bad "it didn't start saving: $(tail -1 churn.txt)"
    sleep "0.$(printf %03d $((RANDOM % 250)))"
    kill -9 $pid; wait $pid 2>/dev/null
    said="$(tail -1 churn.txt)"; confirmed=$((confirmed + said))
    [ -z "$(find killed -name '.*.clawban-tmp')" ] || left=$((left + 1))
    if [ $((n % 2)) = 0 ]; then rust killed open >/dev/null || bad "Rust can't open it"; fi
    name="$(blood killed open | sed 's/.*first: //')"
    [ "$name" = "save $said" ] || [ "$name" = "save $((said + 1))" ] || { lost=$((lost + 1)); echo "      confirmed $said, found $name"; }
    [ -z "$(find killed -name '.*.clawban-tmp')" ] || bad "a leftover stayed"
done 2>/dev/null
[ $lost = 0 ] && ok "$rounds kills during $confirmed confirmed saves: none lost, none torn" || bad "$lost of $rounds kills lost a confirmed save"
[ $left -gt 0 ] && ok "$left of them landed inside a save" || bad "no kill landed inside a save, so this shows nothing"

rust demo grow 5000 >/dev/null; blood demo time 11; rust demo time 11
rm -rf "$TMP"
[ $failed = 0 ] && echo "all passed" || echo "SOME FAILED"
exit $failed
