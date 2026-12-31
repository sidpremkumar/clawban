#!/bin/bash
# The whole way from an engine to a phone, with real programs on this Mac: a trial engine that keeps `clawban-gate` beside itself, a relay on
# 127.0.0.1, and link-trial in the phone's place. Nothing leaves this Mac, and nothing of the installed Clawban is touched.
# Usage: check.sh [--hold]     --hold: leaves it running until ^C, and says how to pair the simulator
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
scripts/facts.py build engine.rounds:engine-rounds engine.trial:engine-trial || exit 1
mkdir -p build/link
link/build.sh "$PWD/build/link/swift" "$PWD/build/clawban-gate" || exit 1
swift build -c release --package-path link --product link-trial 2>&1 | grep -E 'error' && exit 1
PHONE="$(swift build -c release --package-path link --show-bin-path)/link-trial"

# Not in TMPDIR: macOS takes no path to a socket longer than 103 letters.
TMP="$(mktemp -d /tmp/clawban-link.XXXXXX)" && [ -n "$TMP" ] || exit 1
TMP="$(cd "$TMP" && pwd -P)"
pids=()
ended() { exec 7>&- 8>&- 2>/dev/null; for one in ${pids[@]+"${pids[@]}"}; do kill "$one" 2>/dev/null; done; wait 2>/dev/null; rm -rf "$TMP"; }
trap ended EXIT
trap 'exit 1' INT TERM
failed=0
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; failed=1; }
is() { if [ "$2" = "$3" ]; then ok "$1"; else no "$1: $2 instead of $3"; fi; }
has() { if [[ "$2" == *"$3"* ]]; then ok "$1"; else no "$1: ${2:0:300}"; fi; }
until_so() { for _ in $(seq 150); do if "$@"; then return 0; fi; sleep .1; done; return 1; }

mkdir -p "$TMP/app" "$TMP/home" "$TMP/none" "$TMP/phone"
cp build/engine-rounds "$TMP/app/clawban"; cp build/engine-trial "$TMP/app/clawban-engine"; cp build/clawban-gate "$TMP/app/"
for one in clawban clawban-engine clawban-gate; do codesign --force --options runtime --sign - "$TMP/app/$one" 2>/dev/null || exit 1; done

# As scripts/mcp/check.sh: whoever starts it with a connection to the engine can't speak there as the gate.
started_with() {
    CLAWBAN_HOME="$TMP/none" TMP="$TMP" perl -MIO::Socket::UNIX -MPOSIX -e '
        my ($n, @run) = @ARGV; my $path = "$ENV{TMP}/engine.sock"; unlink $path;
        my $l = IO::Socket::UNIX->new(Local => $path, Listen => 1) or die; my $s = IO::Socket::UNIX->new(Peer => $path) or die; my $c = $l->accept or die;
        my $pid = fork; if (!$pid) { close $c; $^F = 9; POSIX::dup2(fileno($s), $n); exec(@run) } close $s;
        my $in = ""; vec($in, fileno($c), 1) = 1; my $got = select($in, undef, undef, 5) ? sysread($c, my $b, 9) : "open";
        my $lives = 1; for (1..20) { if (waitpid($pid, WNOHANG) != 0) { $lives = 0; last } select(undef, undef, undef, 0.02); }
        kill 9, $pid if $lives; waitpid($pid, 0) if $lives;
        print defined $got && $got eq "0" ? "closed" : "open", $lives ? " and goes on" : " and ended"' "$1" "$TMP/app/clawban-gate" 2>/dev/null
}
is "clawban-gate started with engine.sock on fd 0 ends" "$(started_with 0 </dev/null)" "closed and ended"
is "clawban-gate started with engine.sock on fd 5 closes it and goes on" "$(started_with 5 </dev/null)" "closed and goes on"

port="$(python3 -c 'import socket; s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
python3 link/relay/relay.py "$port" >"$TMP/relay" 2>&1 & pids+=($!)
mkfifo "$TMP/lines"
WITH_GATE=1 HOME="$TMP/none" CLAWBAN_HOME="$TMP/home" "$TMP/app/clawban" hold <"$TMP/lines" >"$TMP/up" 2>"$TMP/err" & pids+=($!)
exec 7>"$TMP/lines"
say() { HOME="$TMP/none" CLAWBAN_HOME="$TMP/home" "$TMP/app/clawban" say "$1" 2>/dev/null; }
act() { n=$((${n:-0} + 1)); say "{\"Act\":{\"0\":{\"change\":\"link-$n\",\"by\":\"User\",\"command\":$1}}}"; }
phones() { say '{"Read":{"0":"Phones"}}'; }
said() { phones | grep -q "$1"; }
until_so said '"Phones"' || { no "the engine doesn't come up: $(tail -1 "$TMP/err")"; exit 1; }
made="$(act '{"Board":{"0":{"Create":{"name":"Linked","columns":[{"id":null,"name":"To Do","role":"todo"}],"edits":[]}}}}')"
has "a board is made" "$made" '"made"'
set="$(act "{\"App\":{\"0\":{\"Set\":{\"key\":\"iphone.relays\",\"value\":\"\\\"127.0.0.1:$port\\\"\"}}}}")"
has "the relay is set as Settings sets it" "$set" '"Did"'
if until_so said "\"relays\":\[\"127.0.0.1:$port\"\]"; then ok "the gate finds that it answers"; else no "the gate finds no relay: $(phones) $(tail -2 "$TMP/err")"; fi
act '{"App":{"0":{"Phones":{"what":"Pair"}}}}' >/dev/null
if until_so said 'clawban://link'; then ok "and shows a code"; else no "no code: $(phones)"; exit 1; fi
offer="$(phones | python3 -c 'import json, re, sys; print(re.search(r"clawban://link[^\"]*", sys.stdin.read())[0])')"

if [ "${1:-}" = --hold ]; then
    echo "$offer" >"$TMP/offer"
    echo "Pair the simulator within two minutes:  xcrun simctl openurl booted \"\$(cat $TMP/offer)\""
    until_so() { while ! "$@"; do sleep 1; done; }
    until_so said '"asks":"'
    act '{"App":{"0":{"Phones":{"what":{"Let":{"yes":true}}}}}}' >/dev/null
    echo "allowed; ^C ends it"
    while sleep 5; do phones | grep -o '"way":"[^"]*"' || true; done
    exit 0
fi

mkfifo "$TMP/asks"
"$PHONE" phone "$TMP/phone" "$offer" --no-stun --lines <"$TMP/asks" >"$TMP/heard" 2>&1 7>&- & pids+=($!)
exec 8>"$TMP/asks"
if until_so said '"asks":"Trial iPhone"'; then ok "a phone with the code waits for the user's yes"; else no "nobody asks: $(phones) $(cat "$TMP/heard")"; exit 1; fi
act '{"App":{"0":{"Phones":{"what":{"Let":{"yes":true}}}}}}' >/dev/null
heard() { grep -q "$1" "$TMP/heard"; }
if until_so heard '^connected '; then ok "after it, the phone is connected"; else no "the phone isn't connected: $(cat "$TMP/heard")"; exit 1; fi
if until_so heard "^0 .*127.0.0.1:$port"; then ok "and is told the relays"; else no "nothing about relays: $(cat "$TMP/heard")"; fi
ask() { echo "$1" >&8; until_so heard "^${1%% *} " && grep "^${1%% *} " "$TMP/heard" | head -1; }
has "it reads the boards" "$(ask '1 {"v":1,"call":{"Read":{"0":"Boards"}}}')" '"name":"Linked"'
has "and hears the engine's news" "$(ask '2 {"v":1,"call":{"News":{"engine":"","after":0,"wait_ms":0}}}')" '"News"'
has "but no settings" "$(ask '3 {"v":1,"call":{"Read":{"0":"Settings"}}}')" '"Refused"'
echo '4 {"v":1,"call":{"Act":{"0":{"change":"x","by":"User","command":{"App":{"0":"SignIn"}}}}}}' >&8
echo '5 {"v":1,"call":{"Gate":{"0":{"Stands":{"0":{"phones":[],"relays":[]}}}}}}' >&8
ask '6 {"v":1,"call":{"Read":{"0":"Boards"}}}' >/dev/null
is "it changes nothing, and can't speak as the gate: neither gets past it" "$(grep -c '^[45] ' "$TMP/heard")" 0
if until_so said '"way":"[^"]'; then ok "the Mac says how it is connected: $(phones | grep -o '"way":"[^"]*"')"; else no "no way: $(phones)"; fi
gate() { ps -axo pid=,command= | awk -v path="$TMP/app/clawban-gate" '$2 == path { print $1 }'; }
is "phones.json is the user's alone" "$(stat -f %Lp "$TMP/home/phones.json")" 600
old="$(gate)"; kill -9 "$old"
other() { [ -n "$(gate)" ] && [ "$(gate)" != "$old" ]; }
if until_so other; then ok "a gate that ends is started again"; else no "the gate stays away"; fi
back() { : $((q = ${q:-100} + 1)); echo "$q {\"v\":1,\"call\":{\"Read\":{\"0\":\"Boards\"}}}" >&8; sleep .3; grep -q "^$q .*Linked" "$TMP/heard"; }
if until_so back; then ok "and the phone is back without a new code"; else no "the phone doesn't come back: $(tail -3 "$TMP/heard")"; fi
key="$(phones | grep -o '"key":"[^"]*"' | head -1 | cut -d'"' -f4)"
act "{\"App\":{\"0\":{\"Phones\":{\"what\":{\"Remove\":{\"key\":\"$key\"}}}}}}" >/dev/null
if until_so heard '^removed'; then ok "a phone that the user removes hears it"; else no "it isn't told: $(tail -3 "$TMP/heard")"; fi
last="$(gate)"; exec 7>&-
over() { [ -z "$(gate)" ]; }
if until_so over; then ok "the gate ends with its engine"; else no "the gate goes on: $last"; fi
exit $failed
