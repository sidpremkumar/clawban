#!/bin/bash
# Has blood/store take over made-up boards and all else as the older app left them, samples/, in a temporary folder, and kills it 15 times
# meanwhile (override via CLAWBAN_KILL_ROUNDS). Then it kills it 20 times while it saves, and tears the end of its file off. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
if ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
scripts/facts.py build "${@:1:1}" store.rounds:rounds || exit 1
BLOOD="$PWD/build/rounds" SAMPLES="$PWD/scripts/store/samples"
export PYTHONPATH="$PWD/scripts/store" PYTHONDONTWRITEBYTECODE=1
TMP="$(mktemp -d "${TMPDIR:-/tmp}/clawban-store.XXXXXX")" && [ -n "$TMP" ] && cd "$TMP" || exit 1

failed=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; failed=1; }
check() { local what="$1"; shift; if "$@" >last.txt 2>&1; then ok "$what"; else bad "$what: $(tail -1 last.txt)"; fi; }
refuses() { local what="$1"; shift; if "$@" >last.txt 2>&1; then bad "$what: it was accepted"; else ok "$what: $(tail -1 last.txt | sed "s|$TMP/||" | cut -c1-130)"; fi; }
blood() { local home="$1"; shift; CLAWBAN_HOME="$TMP/$home" "$BLOOD" "$@"; }
says_same() { # before, after: all that the boards say, each number as it was written
    python3 -c 'import sys; from state import *; a, b = (as_written(state(p)["workspace"]) for p in sys.argv[1:]); sys.exit(None if a == b else "there are differences")' "$1" "$2"
}
holds_only() { # folder, names: nothing else is in it
    local there; there="$(cd "$1" && find . -mindepth 1 | sed 's|^./||' | grep -v '^older-clawban-' | sort | xargs)"; [ "$there" = "$2" ] || { echo "there is: $there"; return 1; }
}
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
    python3 - "$1" "$2" "$card" "$column" "$board" "Renamed by Blood ✅" <<'P'
import sys
from state import *
was, now = (as_written(state(p)["workspace"]) for p in sys.argv[1:3])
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
    check "$kind: it says all that the older app's did, each number as it was" says_same $kind $kind-copy
    check "$kind: the boards are in clawban.bdb, and in no other file" holds_only $kind-copy "clawban.bdb store.lock"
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
check "deep: it says the same" says_same deep deep-copy
python3 -c 'import sys; from state import *; n = state("deep-copy")["workspace"].count("zzNew"); print(n); sys.exit(n < 20)' >last.txt && ok "deep: $(cat last.txt) unknown keys are still there" || bad "deep: unknown keys are gone"

cp "$SAMPLES/settings.json" demo/ && chmod 600 demo/settings.json || exit 1
cp -Rp demo prefs
check "settings: Blood reads the older app's and writes them" blood prefs prefs
set_alike() { # before, after: only what is unset is left out, and only settings that came after the older app are new, as they are at first
    python3 - "$1" "$2" <<'P'
import sys
from state import *
def is_set(x): return {k: is_set(v) for k, v in x.items() if v is not None} if isinstance(x, dict) else x
was, now = (as_written(state(p)["settings"]) for p in sys.argv[1:])
if now["appearance"].pop("effects", None) is not True: sys.exit("the effects aren't on at first")
if now["review"].pop("chunkSize", None) != "50": sys.exit("review chunkSize isn't 50 at first")
if now["review"].pop("enabled", None) is not True: sys.exit("review enabled isn't on at first")
if now["review"].pop("filter", None) != "": sys.exit("review filter isn't empty at first")
if now["review"].pop("scope", None) != "allOpen": sys.exit("review scope isn't allOpen at first")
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

# A new user.
mkdir -m 700 fresh
check "fresh: Blood starts in an empty folder" blood fresh start
check "fresh: and saves settings" blood fresh prefs
check "fresh: there is clawban.bdb and the lock, and no JSON file" holds_only fresh "clawban.bdb store.lock"

# Everything an older Clawban had beside the boards, on its way into the one file.
cp -Rp salted whole
python3 - whole "$board" "$SAMPLES/settings.json" <<'P'
import json, sys
from pathlib import Path
home, board = Path(sys.argv[1]), sys.argv[2]
for one in "canvases", "journal", "tokens": (home / one).mkdir()
(home / "settings.json").write_bytes(Path(sys.argv[3]).read_bytes())
(home / "ui-state.json").write_text('{"schema":1}')
(home / "outbox.json").write_text('{"version": 2, "pending": {"t-1": [{"text": "Unsent, made up"}]}, "batches": []}')
(home / "session-restarts.json").write_text('{"version": 1, "threads": {"t-1": {"n": 1}}}')
(home / "tokens/registry.json").write_text("[]")
for n in range(40): (home / f"canvases/Plan-{n}.html").write_text(f"<p>Bärlauch {n} \\u0000 🌿</p>" * 2000)
row = lambda n: json.dumps({"at": "2026-03-01T09:00:00Z", "board": board, "kind": "decision", "seq": n, "text": f"Row {n}"}, separators=(",", ":")) + "\n"
(home / f"journal/{board}.jsonl.1").write_text("".join(row(n) for n in range(1, 301)))
(home / f"journal/{board}.jsonl").write_text("".join(row(n) for n in range(301, 501)))
(home / "journal/seen.json").write_text('{"through_seq":7,"ranges":[]}')
P
all_over() { # before, after: each value is as it was in its file
    python3 - "$1" "$2" <<'P'
import json, sys
from pathlib import Path
from state import *
was, home = Path(sys.argv[1]), sys.argv[2]
pages = [f"canvases/plan-{n}.html" for n in range(40)]
now = state(home, *pages)
bad = [key for key, name in FORMER.items() if key != "workspace" and now.get(key) != (was / name).read_text()]
bad += [key for key in pages if now.get(key) != (was / key.replace("plan", "Plan")).read_text()]
if as_written(now["workspace"]) != as_written((was / "workspace.json").read_text()): bad.append("the boards")
if (Path(home) / "clawban.bdb").exists() and [row["text"] for row in json.loads(now["journal"])] != [f"Row {n}" for n in range(1, 501)]: bad.append("the journal")
sys.exit(f"other than before: {bad}" if bad else None)
P
}
STAYS="clawban.bdb store.lock tokens tokens/registry.json ui-state.json"
cp -Rp whole taken
check "all of it: Blood takes it over" blood taken start
check "all of it: boards, settings, pages, journal, restarts and unsent text are as they were" all_over whole taken
check "all of it: no file of it is left but what stays one" holds_only taken "$STAYS"
check "all of it: the older copy has Catch Up as it was" diff -r whole/journal "$(find taken -maxdepth 1 -name 'older-clawban-*')/journal"
rounds="${CLAWBAN_KILL_ROUNDS:-15}" early=0 late=0 wrong=0
for n in $(seq 0 $rounds); do
    rm -rf cut; cp -Rp whole cut
    python3 -c 'import time; print(time.time())' >began.txt
    CLAWBAN_HOME="$TMP/cut" "$BLOOD" start >started.txt 2>&1 & pid=$!
    # The first one isn't killed, and says how long it takes.
    if [ "$n" = 0 ]; then wait $pid; takes="$(python3 -c 'import sys, time; print(time.time() - float(open("began.txt").read()))')"; continue; fi
    sleep "$(python3 -c 'import sys; print(float(sys.argv[1]) * int(sys.argv[2]) / int(sys.argv[3]))' "$takes" "$n" "$rounds")"
    kill -9 $pid; wait $pid 2>/dev/null
    if [ -e cut/clawban.bdb ]; then late=$((late + 1)); else
        early=$((early + 1))
        for one in workspace.json settings.json outbox.json session-restarts.json canvases journal; do diff -r "whole/$one" "cut/$one" >/dev/null || { wrong=$((wrong + 1)); echo "      $one isn't as it was"; }; done
    fi
    blood cut start >/dev/null && all_over whole cut && holds_only cut "$STAYS" || wrong=$((wrong + 1))
done 2>/dev/null
[ $wrong = 0 ] && ok "$rounds kills while files are taken over: before the new file had its name each older one was as it was, and the next start had it all" || bad "$wrong of $rounds kills while files are taken over went wrong"
[ $early -gt 0 ] && ok "$early of them were before it had its name, $late after" || bad "no kill was early enough, so this shows nothing"

# A file that a Clawban built with an older Blood left. samples/blood-0.0.20.bdb is what `rounds start` of 0.0.20 made of demo.json, settings.json,
# one page and forty rows of journal. Each update of Blood has to open it as it is.
mkdir -m 700 aged && cp "$SAMPLES/blood-0.0.20.bdb" aged/clawban.bdb && chmod 600 aged/clawban.bdb || exit 1
cp -Rp aged aged-was
aged_whole() { # folder: its boards are those of demo.json, and the page and the journal are there
    python3 - "$1" "$SAMPLES/demo.json" <<'P'
import json, sys
from pathlib import Path
from state import *
now = state(sys.argv[1], "canvases/plan-0.html")
bad = [] if as_written(now["workspace"]) == as_written(Path(sys.argv[2]).read_text()) else ["the boards"]
if now.get("canvases/plan-0.html") != "<p>Bärlauch 🌿 made up</p>\n": bad.append("the page")
if [row["text"] for row in json.loads(now["journal"])] != [f"Row {n}" for n in range(1, 41)]: bad.append("the journal")
sys.exit(f"other than before: {bad}" if bad else None)
P
}
check "aged: a file of Blood 0.0.20 opens" blood aged open
check "aged: its boards, page and journal are as they were" aged_whole aged
check "aged: and opening it changed nothing" cmp aged/clawban.bdb aged-was/clawban.bdb
check "aged: a card is moved and a board renamed in it" blood aged edit "$card" "$column" "$board" "Renamed by Blood ✅"
check "aged: these two edits are there and nothing else" only_two aged-was aged

# What a crash leaves behind the last commit.
cp -Rp taken torn
printf 'TXN2\001\002\003\004torn' >>torn/clawban.bdb
check "torn: Blood drops the torn end" blood torn start
check "torn: and has all that was confirmed" all_over whole torn
check "torn: and leaves nothing of it" holds_only torn "$STAYS"

# A name is a small commit, and one is confirmed every few milliseconds.
cp -Rp demo killed
rounds="${CLAWBAN_KILL_ROUNDS:-20}" lost=0 left=0 confirmed=0
for n in $(seq $rounds); do
    # The new process empties it only once it runs, and until then the last one's numbers would count.
    rm -f churn.txt
    CLAWBAN_HOME="$TMP/killed" "$BLOOD" churn >churn.txt 2>&1 & pid=$!
    until_says churn.txt "^1$" || bad "it didn't start saving: $(tail -1 churn.txt)"
    sleep "0.$(printf %03d $((RANDOM % 250)))"
    kill -9 $pid; wait $pid 2>/dev/null
    said="$(tail -1 churn.txt)"; confirmed=$((confirmed + said))
    was="$(ls -i killed/clawban.bdb)" tmp="$(find killed -name '.*.clawban-tmp')"
    name="$(blood killed open | sed 's/.*first: //')"
    [ "$name" = "save $said" ] || [ "$name" = "save $((said + 1))" ] || { lost=$((lost + 1)); echo "      confirmed $said, found $name"; }
    # A file whose end was torn off is mended as a new one.
    [ -z "$tmp" ] && [ "$(ls -i killed/clawban.bdb)" = "$was" ] || left=$((left + 1))
    [ -z "$(find killed -name '.*.clawban-tmp')" ] || bad "a leftover stayed"
done 2>/dev/null
[ $lost = 0 ] && ok "$rounds kills during $confirmed confirmed saves: none lost, none torn" || bad "$lost of $rounds kills lost a confirmed save"
[ $left -gt 0 ] && ok "$left of them landed inside a save" || bad "no kill landed inside a save, so this shows nothing"

rm -rf "$TMP"
[ $failed = 0 ] && echo "all passed" || echo "SOME FAILED"
exit $failed
