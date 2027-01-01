#!/bin/bash
# The MCP server as the engine starts it, and the bridge that an agent's command line starts, all as programs of their own: in a
# temporary folder with made-up boards, on a port that macOS picks. Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"
if [ "${1:-}" != --built ] && ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
scripts/facts.py build "${@:1:1}" mcp || exit 1
# Not in TMPDIR: macOS takes no path to a socket longer than 103 letters.
export TMP; TMP="$(mktemp -d /tmp/clawban-mcp.XXXXXX)" && [ -n "$TMP" ] || exit 1
# As macOS says it, which is what `ps` shows.
TMP="$(cd "$TMP" && pwd -P)"
# The app ends when its input does, and the engine and the server with it.
ended() { exec 7>&- 8>&-; wait; rm -rf "$TMP"; }
trap ended EXIT
failed=0
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; failed=1; }
is() { if [ "$2" = "$3" ]; then ok "$1"; else no "$1: $2 instead of $3"; fi; }
sign() { codesign --force "${@:2}" --sign - "$1" 2>/dev/null || exit 1; }
# The app's folder, with a server that is signed as told.
bundle() {
    mkdir "$TMP/$1" "$TMP/$1.home" || exit 1
    for one in rounds:clawban trial:clawban-engine; do cp "build/engine-${one%:*}" "$TMP/$1/${one#*:}" && sign "$TMP/$1/${one#*:}" --options runtime; done
    cp build/clawban-mcp "$TMP/$1/" && cp build/clawban-mcp-server "$TMP/$1/" && sign "$TMP/$1/clawban-mcp-server" "${@:2}"
}
# The servers of this folder, by pid. There may be others on this Mac, which are nobody's business here.
servers() { ps -axo pid=,command= | awk -v path="$TMP/$1/clawban-mcp-server" '$2 == path { print $1 }'; }
# until COMMAND.. waits up to 20 seconds for it.
until_so() { for _ in $(seq 200); do if "$@"; then return 0; fi; sleep .1; done; return 1; }
has_file() { [ -s "$TMP/$1.home/mcp.json" ]; }
is_another() { local now; now="$(servers app)"; [ -n "$now" ] && [ "$now" != "$first" ] && [ "$(cat "$TMP/app.home/mcp.json")" != "$told" ]; }
is_one_other() { local now; now="$(servers app)"; [ -n "$now" ] && [ "$(echo "$now" | grep -c .)" = 1 ] && [ "$now" != "$first" ] && grep -q "\"pid\":${now}[,}]" "$TMP/app.home/mcp.json" 2>/dev/null; }
is_there() { [ -n "$(servers "$1")" ]; }
none_left() { [ -z "$(servers app)" ]; }

bundle app --options runtime
bundle open
bundle lies --options runtime
S="$TMP/app/clawban-mcp-server"

# What it was started with. Whoever listens has to be there still, or macOS doesn't say where the connection leads. The connection
# is its descriptor `n`, and nobody but the program itself has the end of it that is looked at. It closes a moment before macOS says that the program has ended.
started_with() {
    CLAWBAN_HOME="$TMP/none" perl -MIO::Socket::UNIX -MPOSIX -e '
        my ($n, @run) = @ARGV; my $path = "$ENV{TMP}/engine.sock"; unlink $path;
        my $l = IO::Socket::UNIX->new(Local => $path, Listen => 1) or die; my $s = IO::Socket::UNIX->new(Peer => $path) or die; my $c = $l->accept or die;
        my $pid = fork; if (!$pid) { close $c; $^F = 9; POSIX::dup2(fileno($s), $n); exec(@run) } close $s;
        my $in = ""; vec($in, fileno($c), 1) = 1; my $got = select($in, undef, undef, 5) ? sysread($c, my $b, 9) : "open";
        my $lives = 1; for (1 .. 50) { last unless $lives = waitpid($pid, WNOHANG) == 0; select(undef, undef, undef, .02) } kill 9, $pid if $lives; waitpid($pid, 0) if $lives; print defined $got && $got eq "0" ? "closed" : "open", $lives ? " and goes on" : " and ended"' "$1" "$S" 2>"$TMP/why"
}
mkdir "$TMP/none"
is "a server started with a connection to the engine as its input ends" "$(started_with 0 </dev/null)" "closed and ended"
if grep -q "started with a connection to the engine" "$TMP/why"; then ok "and says why"; else no "and says why: $(tail -1 "$TMP/why")"; fi
is "with one as descriptor 5 it closes that and goes on" "$(started_with 5 </dev/null)" "closed and goes on"

# The app, which starts the engine, which starts the server.
hold() { WITH_SERVER=1 HOME="$TMP/none" CLAWBAN_HOME="$TMP/$1.home" "$TMP/$1/clawban" hold; }
# The engine hears only from a server that nobody can have loaded code into. Beside all the rest.
stranger() {
    mkfifo "$TMP/open.lines"
    hold open <"$TMP/open.lines" >/dev/null 2>"$TMP/open.err" &
    exec 6>"$TMP/open.lines"
    # The engine's own tries are too short for `ps` to see, so one is started here as well. Beside no engine at all it would stay.
    if until_so test -S "$TMP/open.home/engine.sock"; then
        HOME="$TMP/none" CLAWBAN_HOME="$TMP/open.home" perl -e 'alarm 20; exec @ARGV' "$TMP/open/clawban-mcp-server" </dev/null >/dev/null 2>"$TMP/open.why"
        is "the server that is signed without the hardened runtime ends by itself" "$? $(tail -1 "$TMP/open.why")" "0 "
        # Negative wait: covers keep_server's initial attempt and its 1s FIRST_PAUSE retry, failing fast if mcp.json appears.
        for _ in $(seq 15); do if has_file open; then break; fi; sleep .1; done
    else no "the engine beside the server without the hardened runtime didn't start"; fi
    if has_file open; then no "a server without the hardened runtime got in"; else ok "a server without the hardened runtime is no server of the engine's"; fi
    exec 6>&-
    wait
    exit $failed
}
# An engine that is lied to about where it is, by its name, its arguments and its environment, still takes its server from its own
# folder, and lets it in.
lied_to() {
    (cd "$TMP/open" && export WITH_SERVER=1 HOME="$TMP/none" CLAWBAN_HOME="$TMP/lies.home" PWD="$TMP/open" PATH="$TMP/open" _="$TMP/open/clawban-engine" ENGINE="$TMP/open/clawban-engine"
        exec -a "$TMP/open/clawban-engine" "$TMP/lies/clawban-engine" serve "$TMP/open/clawban-engine" "$TMP/open") </dev/null >/dev/null 2>&1 & local engine=$!
    if until_so has_file lies && is_there lies; then ok "an engine that is lied to about its folder starts the server beside it, and knows it"; else no "an engine that is lied to about its folder has no server"; fi
    # Killed, an engine can tell nobody. Its server ends all the same, and nobody starts another.
    kill -9 "$engine"; wait "$engine" 2>/dev/null
    gone() { [ -z "$(servers lies)" ] && ! has_file lies; }
    if until_so gone; then ok "the server of an engine that is killed ends, and its mcp.json goes"; else no "the server of a killed engine is still there"; for left in $(servers lies); do kill "$left"; done; fi
    exit $failed
}
# Every tool for every caller, with boards and an engine of its own.
if ! python3 -B scripts/mcp/tools.py; then failed=1; fi
stranger >"$TMP/stranger" & strange=$!
lied_to >"$TMP/lied" & lied=$!

mkfifo "$TMP/lines" "$TMP/asks" "$TMP/told"
hold app <"$TMP/lines" >"$TMP/up" 2>"$TMP/err" &
exec 7>"$TMP/lines"
until_so has_file app || { no "no server came up: $(tail -1 "$TMP/err")"; exit 1; }
first="$(servers app)" told="$(cat "$TMP/app.home/mcp.json" 2>/dev/null)"
is "the engine has one server" "$(echo "$first" | grep -c .)" 1
case "$told" in *'"port":47821'*) no "it took the installed app's port" ;; *) ok "on a port of its own" ;; esac

# One bridge, as an agent has it, for all that follows.
CLAWBAN_HOME="$TMP/app.home" "$TMP/app/clawban-mcp" <"$TMP/asks" >"$TMP/told" 2>/dev/null &
exec 8>"$TMP/asks" 9<"$TMP/told"
ask() { echo "$1" >&8; answer=""; IFS= read -r -t 60 answer <&9; }
tools() { ask "{\"jsonrpc\":\"2.0\",\"id\":$1,\"method\":\"tools/list\"}"; echo "$answer" | grep -c '"clawban_get_board"'; }
ask '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"made up","version":"1"}}}'
case "$answer" in *serverInfo*) ok "the bridge says who it is" ;; *) no "the bridge doesn't answer: $answer" ;; esac
is "it has the server's tools" "$(tools 2)" 1

echo next >&7
until_so is_another || no "no other server came"
until_so is_one_other
is "after another engine there is one server again" "$(servers app | grep -c .)" 1
is "and the same bridge goes on" "$(tools 3)" 1
kill -9 "$(servers app)"
first=""; told="$(cat "$TMP/app.home/mcp.json")"
until_so is_another || no "no server came for the one that died"
is "a server that dies gets one in its place" "$(servers app | grep -c .)" 1
is "and the bridge still goes on" "$(tools 4)" 1
exec 7>&- 8>&-
if until_so none_left; then ok "no server is left when the engine is gone"; else no "a server is left"; fi
if has_file app; then no "its mcp.json is left"; else ok "nor its mcp.json"; fi

wait "$strange" || failed=1
wait "$lied" || failed=1
cat "$TMP/stranger" "$TMP/lied"
exit $failed
