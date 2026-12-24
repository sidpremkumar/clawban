#!/bin/bash
# Sets Blood against the app's own store, in fresh temporary folders with made-up data. Takes about a minute after the
# builds. Usage: ./check.sh [--built]   (--built: use the two programs as they are)
set -uo pipefail
cd "$(dirname "$0")" || exit 1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/Library/Caches/clawban-blood-trials/target}"
if [ "${1:-}" != --built ]; then
    blood build || exit 1
    cargo build --release --locked --quiet --manifest-path rust-check/Cargo.toml || exit 1
fi
BLOOD="$PWD/storage" RUST="$CARGO_TARGET_DIR/release/storage-rust-check"
TMPDIR="${TMPDIR:-/tmp}"
TMP="$(mktemp -d "${TMPDIR%/}/clawban-storage.XXXXXX")" && [ -n "$TMP" ] || exit 1
cd "$TMP" || exit 1
echo "in $TMP (left there to look at)"

failed=0
ok() { echo "  ok    $1"; }
bad() { echo "  FAIL  $1"; failed=1; }
check() { local what="$1"; shift; if "$@" >last.txt 2>&1; then ok "$what"; else bad "$what: $(tail -1 last.txt)"; fi; }
refuses() { local what="$1"; shift; if "$@" >last.txt 2>&1; then bad "$what: it was accepted"; else ok "$what: $(tail -1 last.txt | cut -c1-140)"; fi; }
blood() { local home="$1"; shift; [ -n "$home" ] || exit 1; CLAWBAN_HOME="$TMP/$home" "$BLOOD" "$@"; }
rust() { local home="$1"; shift; [ -n "$home" ] || exit 1; CLAWBAN_HOME="$TMP/$home" "$RUST" "$@"; }
sum() { shasum -a 256 <"$1/workspace.json"; }
same() { [ "$(sum "$1")" = "$2" ]; }
# The folder has the files the demo has, and nothing more.
clean() { [ "$(ls -A "$1")" = "$(ls -A demo)" ]; }
until_says() { for _ in $(seq 200); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.05; done; return 1; }

for kind in demo salted; do
    echo "round trip, $kind"
    CLAWBAN_HOME="$TMP/$kind" "$RUST" demo >/dev/null || exit 1
    if [ $kind = salted ]; then rust salted salt | sed 's/^/  /'; fi
    cp -Rp $kind $kind-copy; cp -Rp $kind $kind-edit
    read -r card column board < <(rust $kind pick)
    check "Blood opens it" blood $kind open; sed 's/^/        /' last.txt
    check "Blood writes it back" blood $kind-copy copy
    check "the same bytes as before" same $kind-copy "$(sum $kind)"
    check "Blood moves a card and renames a board" blood $kind-edit edit "$card" "$column" "$board" "Renamed by Blood ✅"
    check "Rust opens it" rust $kind-edit open; sed 's/^/        /' last.txt
    check "Rust finds the two edits and nothing else" rust $kind-edit compare "$TMP/$kind" "$card" "$column" "$board" "Renamed by Blood ✅"
    if grep -q "Rust writes: true" last.txt; then ok "and the bytes are what Rust writes"; else bad "the bytes differ from Rust's"; fi
done
echo "the comparison notices a difference"
for key in futureTop futureBoard futureMission futureCard futureSection dueDate; do
    cp -Rp salted-edit wrong-$key
    sed -i '' "1,/\"$key\"/s/\"$key\"/\"${key}X\"/" wrong-$key/workspace.json
    refuses "one $key spelled wrong" rust wrong-$key compare "$TMP/salted" "$card" "$column" "$board" "Renamed by Blood ✅"
done

echo "one holder at a time"
cp -Rp demo held; mkfifo pipe
hold() { # who, the other
    "$1" held hold <pipe >"held-$1.txt" 2>&1 & exec 3>pipe
    until_says "held-$1.txt" "held by" || bad "$1 didn't get the folder"
    refuses "$2 while $1 holds it" "$2" held open
    grep -qE "held by Some|Held" last.txt || bad "$2 gave another reason"
    refuses "$2 asking again" "$2" held open
    exec 3>&-; wait $!
    check "$2 once $1 let go" "$2" held open
}
hold blood rust; hold rust blood

echo "killed during a save"
cp -Rp salted killed
read -r card first board < <(rust killed pick)
second="$(rust killed pick >/dev/null; grep -A1000 "\"columns\"" killed/workspace.json | grep -oE '"id": "[0-9A-F-]{36}"' | head -1 | cut -d'"' -f4)"
[ "$first" != "$second" ] || bad "two columns are needed"
blood killed edit "$card" "$first" "$board" Killed >/dev/null; one="$(sum killed)"
blood killed edit "$card" "$second" "$board" Killed >/dev/null; two="$(sum killed)"
[ "$one" != "$two" ] || bad "the two files should differ"
CLAWBAN_HOME="$TMP/killed" "$BLOOD" stall <pipe >stall.txt 2>&1 & exec 3>pipe
until_says stall.txt staged || bad "nothing was staged"
kill -9 $!; wait $! 2>/dev/null; exec 3>&-
check "with the new file written and not yet in place: the old one is whole" same killed "$two"
[ -n "$(find killed -name '.*.clawban-tmp')" ] || bad "it should have left a temporary file"
check "Rust opens the folder" rust killed open
check "and clears Blood's leftover" clean killed
rounds=40 torn=0 left=0 part=0 old=0 new=0 full=$(stat -f %z killed/workspace.json)
for n in $(seq $rounds); do
    CLAWBAN_HOME="$TMP/killed" "$BLOOD" churn "$card" "$first" "$second" >churn.txt 2>&1 &
    until_says churn.txt saving || bad "churn didn't start: $(cat churn.txt)"
    sleep "0.$(printf %03d $((RANDOM % 250)))"
    kill -9 $!; wait $! 2>/dev/null
    now="$(sum killed)"
    if [ "$now" = "$one" ]; then old=$((old + 1)); elif [ "$now" = "$two" ]; then new=$((new + 1)); else torn=$((torn + 1)); fi
    temp="$(find killed -name '.*.clawban-tmp')"
    if [ -n "$temp" ]; then
        left=$((left + 1)); [ "$(stat -f %z "$temp")" -lt "$full" ] && part=$((part + 1))
    fi
    if [ $((n % 2)) = 0 ]; then rust killed open >/dev/null || bad "Rust can't open it"; else blood killed open >/dev/null || bad "Blood can't open it"; fi
    clean killed || bad "a leftover stayed"
done 2>/dev/null
echo "        $rounds kills at random moments: $old with one version, $new with the other, $torn torn;"
echo "        $left left a temporary file, $part of those cut short"
[ $torn = 0 ] && ok "always one whole version" || bad "torn files"
[ $left -gt 0 ] && ok "kills did land inside a save" || bad "no kill landed inside a save, so this shows nothing"

echo "a write that fails"
cp -Rp demo full; was="$(sum full)"
# Past the limit the kernel fails the write with EFBIG, part of the way in. A full disk takes the same path.
limited() { ( trap '' XFSZ; ulimit -f 8; blood full copy ); }
refuses "the disk takes only the first 8 KB" limited
check "the old file is whole" same full "$was"
check "nothing is left beside it" clean full
cp -Rp demo closed; blood closed open >/dev/null; was="$(sum closed)"; chmod 500 closed
refuses "a folder that can't be written to" blood closed copy
check "the old file is whole" same closed "$was"
check "nothing is left beside it" clean closed
chmod 700 closed

echo "files that aren't right: what each says, and the file stays"
broken() { # name, what, whether both should refuse
    local was; was="$(sum "$1")"; cp -Rp "$1" "$1-rust"
    refuses "Blood, $2" blood "$1" open
    check "  the file is as it was" same "$1" "$was"
    rust "$1-rust" open >last.txt 2>&1; echo "        Rust: $(tail -1 last.txt | cut -c1-140)"
}
cp -Rp demo cut; head -c 20000 demo/workspace.json >cut/workspace.json; broken cut "cut off"
check "  and a copy is kept" [ "$(find cut -name 'workspace.unreadable-*' | wc -l)" -eq 1 ]
cp -Rp demo types; sed -i '' '1,/"sortOrder": [0-9.-]*/s/"sortOrder": [0-9.-]*/"sortOrder": "first"/' types/workspace.json; broken types "wrong type"
cp -Rp demo newer; sed -i '' 's/^  "schema": 3/  "schema": 4/' newer/workspace.json; broken newer "newer schema"
check "  and no copy is made" clean newer
cp -Rp demo linked; mv linked/workspace.json outside.json; ln -s "$TMP/outside.json" linked/workspace.json; broken linked "a link instead of the file"
check "  and the link stays" [ -L linked/workspace.json ]
cp -Rp demo locklink; rm -f locklink/store.lock; echo mine >note; ln -s "$TMP/note" locklink/store.lock
refuses "Blood, a link instead of the lock" blood locklink open
refuses "Rust, a link instead of the lock" rust locklink open
check "  and what it leads to is untouched" [ "$(cat note)" = mine ]
refuses "Blood, no CLAWBAN_HOME" env -u CLAWBAN_HOME "$BLOOD" open
refuses "Blood, an empty CLAWBAN_HOME" env CLAWBAN_HOME= "$BLOOD" open
echo "a known gap: a wrong type inside a part Blood carries as it is"
cp -Rp demo nested; sed -i '' '1,/"name": "To Do"/s/"name": "To Do"/"name": 7/' nested/workspace.json; cp -Rp nested nested-rust
cmp -s demo/workspace.json nested/workspace.json && bad "nothing was changed"
refuses "Rust refuses it" rust nested-rust open
if blood nested open >last.txt 2>&1; then echo "        Blood opens it"; else bad "the README says that Blood opens it: $(tail -1 last.txt)"; fi

echo "a SQLite file, read only"
mkdir sql; sqlite3 sql/t3.db >/dev/null <<'S'
CREATE TABLE threads (id TEXT PRIMARY KEY, project TEXT NOT NULL, title TEXT, updated_at INTEGER NOT NULL, archived INTEGER);
CREATE INDEX by_project ON threads (project, updated_at);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000)
INSERT INTO threads SELECT 'thread-' || i, CASE i % 2 WHEN 0 THEN 'made-up' ELSE 'other' END, 'Title 👩🏽‍💻 ' || i, i, NULL FROM n;
S
listing() { ( cd sql && shasum -a 256 * ); }
query="SELECT id, title, updated_at, ifnull(archived, 'null') FROM threads WHERE project = 'made-up' ORDER BY updated_at DESC LIMIT 3"
sql() { # what
    sqlite3 -readonly -separator ' | ' sql/t3.db "$query" >wanted.txt
    local was; was="$(listing)"
    if "$BLOOD" t3 sql/t3.db >found.txt 2>&1 && cmp -s wanted.txt found.txt; then ok "$1: as sqlite3 answers"; else bad "$1: $(head -1 found.txt), not $(head -1 wanted.txt)"; fi
    [ "$was" = "$(listing)" ] && ok "  no byte and no file changed" || bad "the folder changed: $(ls sql | tr '\n' ' ')"
}
sql "a plain file"; sed 's/^/        /' found.txt
sqlite3 sql/t3.db <pipe >writer.txt 2>&1 & exec 3>pipe
echo "PRAGMA journal_mode = wal; PRAGMA wal_autocheckpoint = 0; INSERT INTO threads VALUES ('thread-new', 'made-up', 'Only in the log', 9999, 0); SELECT 'written';" >&3
until_says writer.txt written || bad "the writer didn't start"
sql "with a writer's rows still in the write-ahead log"; sed 's/^/        /' found.txt
echo "BEGIN IMMEDIATE; UPDATE threads SET title = 'not committed'; SELECT 'halfway';" >&3
until_says writer.txt halfway || bad "the writer didn't start again"
sql "with a write under way"
exec 3>&-; wait $!

echo
[ $failed = 0 ] && echo "all checks passed" || echo "SOME CHECKS FAILED"
exit $failed
