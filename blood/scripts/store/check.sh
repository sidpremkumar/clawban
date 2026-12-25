#!/bin/bash
# Has blood/store read and write made-up boards as the older app left them, samples/, in a temporary folder, then kills it 40
# times while it saves. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
if ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
scripts/facts.py build "${@:1:1}" store.rounds:rounds || exit 1
BLOOD="$PWD/build/rounds" SAMPLES="$PWD/scripts/store/samples"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/clawban-store.XXXXXX")" && [ -n "$TMP" ] && cd "$TMP" || exit 1

failed=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; failed=1; }
check() { local what="$1"; shift; if "$@" >last.txt 2>&1; then ok "$what"; else bad "$what: $(tail -1 last.txt)"; fi; }
refuses() { local what="$1"; shift; if "$@" >last.txt 2>&1; then bad "$what: it was accepted"; else ok "$what: $(tail -1 last.txt | sed "s|$TMP/||" | cut -c1-130)"; fi; }
blood() { local home="$1"; shift; CLAWBAN_HOME="$TMP/$home" "$BLOOD" "$@"; }
same() { cmp "$1/$3" "$2/$3"; }
until_says() { for _ in $(seq 400); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.02; done; return 1; }

# As the older app's own store wrote them: unknown keys at five levels, and hard text, numbers and dates. The long
# note is in the sample once and here 20,000 times, so that a save takes long enough to be cut off.
for kind in demo salted; do
    mkdir -m 700 $kind && cp "$SAMPLES/$kind.json" $kind/workspace.json && chmod 600 $kind/workspace.json || exit 1
done
python3 - salted/workspace.json <<'P' || exit 1
import json, re, sys
text = open(sys.argv[1], newline="").read()
note = json.loads(text)["cards"][0]["notes"]
start = text.index('"notes": "', text.index('\n  "cards"')) + 10
end = text.index('",\n', start)
assert json.loads(f'"{text[start:end]}"') == note and len(note) > 100
open(sys.argv[1], "w", newline="").write(text[:start] + text[start:end] * 20_000 + text[end:])
P
card=B509B70B-3275-4961-943B-412B0B20E807 column=202E9396-FB3E-4D9F-9D05-107C41096591 board=7831AF44-9465-4776-A2A6-59D74ACDA511
only_two() { # before, after: the two edits and nothing else
    python3 - "$1/workspace.json" "$2/workspace.json" "$card" "$column" "$board" "Renamed by Blood ✅" <<'P'
import json, sys
was, now = (json.load(open(p)) for p in sys.argv[1:3])
card, column, board, name = sys.argv[3:]
[one] = [c for c in was["cards"] if c["id"] == card]
[other] = [b for b in was["boards"] if b["id"] == board]
sys.exit("the edits change nothing" if one["columnID"] == column or other["name"] == name else
         (one.update(columnID=column), other.update(name=name), None if was == now else "there are other differences")[2])
P
}
for kind in demo salted; do
    cp -Rp $kind $kind-copy; cp -Rp $kind $kind-edit
    check "$kind: Blood opens it and writes it back" blood $kind-copy copy
    check "$kind: the same bytes as the older app's" same $kind $kind-copy workspace.json
    check "$kind: Blood moves a card and renames a board" blood $kind-edit edit "$card" "$column" "$board" "Renamed by Blood ✅"
    check "$kind: these two edits are there and nothing else" only_two $kind $kind-edit
done

# Unknown keys that lie deeper, which the older app dropped.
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
python3 -c 'import sys; n = open("deep-copy/workspace.json").read().count("zzNew"); print(n); sys.exit(n < 20)' >last.txt && ok "deep: $(cat last.txt) unknown keys are still there" || bad "deep: unknown keys are gone"

cp "$SAMPLES/settings.json" demo/ && chmod 600 demo/settings.json || exit 1
cp -Rp demo prefs
check "settings: Blood reads the older app's and writes them" blood prefs prefs
set_alike() { # before, after: only what is unset is left out
    python3 - "$1/settings.json" "$2/settings.json" <<'P'
import json, sys
def is_set(x): return {k: is_set(v) for k, v in x.items() if v is not None} if isinstance(x, dict) else x
was, now = (json.load(open(p)) for p in sys.argv[1:])
sys.exit(None if is_set(was) == now else "there are other differences")
P
}
check "settings: only what is unset is left out" set_alike demo prefs

mkfifo pipe; cp -Rp demo held
holds() { # its file: Blood gets the folder and keeps it. $! is its process
    CLAWBAN_HOME="$TMP/held" "$BLOOD" hold <pipe >"$1" 2>&1 & exec 3>pipe
    until_says "$1" "held by" || bad "Blood didn't get the folder"
}
holds held.txt; refuses "blood while blood has it" blood held open
exec 3>&-; wait $!; check "blood once blood let go" blood held open
holds dead.txt; kill -9 $!; wait $! 2>/dev/null; exec 3>&-
check "blood once blood was killed with the folder in its hands" blood held open

# The first start in a folder of the older Clawban.
cp -Rp demo first; mkdir -p first/canvases; echo '[]' >first/canvases/made-up.json
copies() { find first -maxdepth 1 -name 'older-clawban-*' | wc -l | tr -d ' '; }
in_copy() { for one in workspace.json settings.json canvases/made-up.json; do cmp "$1/$one" "$(find first -maxdepth 1 -name 'older-clawban-*' | sort | tail -1)/$one" || return 1; done; }
cp -Rp first first-was
check "first: Blood starts there" blood first first
check "first: the copy has the files as the older app left them" in_copy first-was
check "first: a second start makes no other" test "$(blood first first >/dev/null; copies)" = 1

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
    name="$(blood killed open | sed 's/.*first: //')"
    [ "$name" = "save $said" ] || [ "$name" = "save $((said + 1))" ] || { lost=$((lost + 1)); echo "      confirmed $said, found $name"; }
    [ -z "$(find killed -name '.*.clawban-tmp')" ] || bad "a leftover stayed"
done 2>/dev/null
[ $lost = 0 ] && ok "$rounds kills during $confirmed confirmed saves: none lost, none torn" || bad "$lost of $rounds kills lost a confirmed save"
[ $left -gt 0 ] && ok "$left of them landed inside a save" || bad "no kill landed inside a save, so this shows nothing"

rm -rf "$TMP"
[ $failed = 0 ] && echo "all passed" || echo "SOME FAILED"
exit $failed
