#!/bin/bash
# The 4th program `clawban-workshop` supervised by `clawban-engine`: hardened-runtime CDHash auth,
# `begins_clean()` inherited-FD rejection, `FD_CLOEXEC` child-spawn isolation (`lsof` 0 engine.sock FDs),
# unapproved-repo refusal, mid-boot Cancel (0 orphan PIDs), and `SIGKILL` board-survival recovery.
# Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"

if [ "${1:-}" != --built ]; then
    if ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
    mkdir -p build/db
    for one in engine.rounds:engine-rounds engine.trial:engine-trial workshop.main:clawban-workshop; do
        nice blood --db build/db/build build "${one%:*}.main" -o "build/${one#*:}" || exit 1
    done
fi

# Not in TMPDIR: macOS takes no path to a socket longer than 103 letters.
export TMP; TMP="$(mktemp -d /tmp/clawban-ws.XXXXXX)" && [ -n "$TMP" ] || exit 1
TMP="$(cd "$TMP" && pwd -P)"
ended() { exec 7>&- 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$TMP"; }
trap ended EXIT

failed=0
ok() { echo "ok    $1"; }
no() { echo "FAIL  $1"; failed=1; }
is() { if [ "$2" = "$3" ]; then ok "$1"; else no "$1: $2 instead of $3"; fi; }
sign() { codesign --force "${@:2}" --sign - "$1" 2>/dev/null || exit 1; }

bundle() {
    mkdir -p "$TMP/$1" "$TMP/$1.home" || exit 1
    for one in rounds:Clawban trial:clawban-engine; do
        cp "build/engine-${one%:*}" "$TMP/$1/${one#*:}" && sign "$TMP/$1/${one#*:}" --options runtime
    done
    cp build/clawban-workshop "$TMP/$1/" && sign "$TMP/$1/clawban-workshop" "${@:2}"
}

workers() { ps -axo pid=,command= | awk -v path="$TMP/$1/clawban-workshop" '$2 == path { print $1 }'; }
until_so() { for _ in $(seq 200); do if "$@"; then return 0; fi; sleep .1; done; return 1; }
has_file() { [ -s "$TMP/$1.home/workshop.json" ]; }
is_there() { [ -n "$(workers "$1")" ]; }
none_left() { [ -z "$(workers app)" ]; }
say_app() { HOME="$TMP/none" CLAWBAN_HOME="$TMP/app.home" "$TMP/app/Clawban" say "$1" 2>/dev/null; }

bundle app --options runtime
bundle open
bundle lies --options runtime
W="$TMP/app/clawban-workshop"
mkdir -p "$TMP/none"

# 1. `begins_clean()` inherited-FD tests (mirrors scripts/mcp/check.sh).
started_with() {
    CLAWBAN_HOME="$TMP/none" perl -MIO::Socket::UNIX -MPOSIX -e '
        my ($n, @run) = @ARGV; my $path = "$ENV{TMP}/engine.sock"; unlink $path;
        my $l = IO::Socket::UNIX->new(Local => $path, Listen => 1) or die; my $s = IO::Socket::UNIX->new(Peer => $path) or die; my $c = $l->accept or die;
        my $pid = fork; if (!$pid) { close $c; $^F = 9; POSIX::dup2(fileno($s), $n); exec(@run) } close $s;
        my $in = ""; vec($in, fileno($c), 1) = 1; my $got = select($in, undef, undef, 5) ? sysread($c, my $b, 9) : "open";
        my $lives = 1; for (1..20) { if (waitpid($pid, WNOHANG) != 0) { $lives = 0; last } select(undef, undef, undef, 0.02); }
        kill 9, $pid if $lives; waitpid($pid, 0) if $lives;
        print defined $got && $got eq "0" ? "closed" : "open", $lives ? " and goes on" : " and ended"' "$1" "$W" 2>"$TMP/why"
}
is "clawban-workshop started with engine.sock on fd 0 closes it and ends" "$(started_with 0 </dev/null)" "closed and ended"
if grep -q "started with a connection to the engine" "$TMP/why"; then ok "and explains why"; else no "and explains why: $(tail -1 "$TMP/why")"; fi
is "clawban-workshop started with engine.sock on fd 5 closes fd 5 and continues" "$(started_with 5 </dev/null)" "closed and goes on"

# 2. Hardened-runtime CDHash auth rejection + lied-to folder test in parallel.
hold() { WITH_WORKSHOP=1 HOME="$TMP/none" CLAWBAN_HOME="$TMP/$1.home" "$TMP/$1/Clawban" hold; }

stranger() {
    mkfifo "$TMP/open.lines"
    hold open <"$TMP/open.lines" >/dev/null 2>"$TMP/open.err" &
    exec 6>"$TMP/open.lines"
    if until_so is_there open; then sleep 5; else no "non-hardened clawban-workshop did not start"; fi
    if has_file open; then no "clawban-workshop without hardened runtime was accepted"; else ok "clawban-workshop without hardened runtime is rejected by Own.workshop"; fi
    exec 6>&-
    wait
    exit $failed
}

lied_to() {
    (cd "$TMP/open" && export WITH_WORKSHOP=1 HOME="$TMP/none" CLAWBAN_HOME="$TMP/lies.home" PWD="$TMP/open" PATH="$TMP/open" _="$TMP/open/clawban-engine" ENGINE="$TMP/open/clawban-engine"
        exec -a "$TMP/open/clawban-engine" "$TMP/lies/clawban-engine" serve "$TMP/open/clawban-engine" "$TMP/open") </dev/null >/dev/null 2>&1 & local engine=$!
    if until_so has_file lies && is_there lies; then ok "lied-to engine starts and authenticates clawban-workshop beside itself"; else no "lied-to engine has no authenticated clawban-workshop"; fi
    kill -9 "$engine"; wait "$engine" 2>/dev/null
    gone() { [ -z "$(workers lies)" ] && ! has_file lies; }
    if until_so gone; then ok "clawban-workshop exits and removes workshop.json when its engine is killed"; else no "clawban-workshop stayed alive after engine kill"; for left in $(workers lies); do kill -9 "$left" 2>/dev/null; done; fi
    exit $failed
}

stranger >"$TMP/stranger" & strange=$!
lied_to >"$TMP/lied" & lied=$!

# 3. Live supervision stack: Clawban app + clawban-engine + clawban-workshop.
mkfifo "$TMP/lines"
hold app <"$TMP/lines" >"$TMP/up" 2>"$TMP/err" &
exec 7>"$TMP/lines"
until_so has_file app || { no "clawban-workshop did not come up: $(tail -1 "$TMP/err")"; exit 1; }
first_pid="$(workers app)"
is "engine supervises one clawban-workshop worker" "$(echo "$first_pid" | grep -c .)" 1

# Create a board so we can verify board operations stay responsive across SIGKILL.
board_reply="$(say_app '{"Act":{"0":{"change":"ws-board","by":"User","command":{"Board":{"0":{"Create":{"name":"WorkshopCheck","columns":[{"id":null,"name":"To Do","role":"todo"}],"edits":[]}}}}}}}')"
board_id="$(python3 -c 'import json,sys; d=json.loads(sys.argv[1]); print(d["Did"]["0"]["made"][0]["Board"]["0"])' "$board_reply" 2>/dev/null || true)"
if [ -n "$board_id" ]; then ok "board created ($board_id)"; else no "could not create board: $board_reply"; fi

# 4. Synthetic fixture repo inside a Clawban-scoped worktree root ($TMP/worlds/demo), copied from fixtures/workshop-demo/.
WORK_ROOT="$TMP/worlds"
WORK_DIR="$WORK_ROOT/demo"
mkdir -p "$WORK_DIR"
cp fixtures/workshop-demo/server.py "$WORK_DIR/server.py"

# 4a. Unapproved repo MUST refuse to boot and present pending_approval.
boot_unapproved="$(python3 -c 'import json,sys; w,r=sys.argv[1],sys.argv[2]; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-check-1"},"repo":w,"worktree":w,"worktree_root":r,"steps":[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/","depends_on":[],"env":[]}],"approved":False}}}}))' "$WORK_DIR" "$WORK_ROOT")"
let_boot="$(say_app "$boot_unapproved")"
ws_page="$(say_app '{"Read":{"0":"Workshop"}}')"
if echo "$ws_page" | grep -q '"pending_approval"' && echo "$ws_page" | grep -q '"Cold"'; then
    ok "unapproved repo refuses to boot and presents approval payload"
else
    no "unapproved repo did not show pending_approval: $ws_page"
fi

# 4b. Approve + Cancel mid-boot (2-step build -> serve recipe, verifying 0 orphan child PIDs).
slow_steps='[{"name":"build","command":"/bin/sh","args":["-c","sleep 45 & echo BG_CHILD=$!; wait"],"cwd":"","ready_path":"","depends_on":[],"env":[]},{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/","depends_on":["build"],"env":[]}]'
approve_slow="$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$WORK_DIR" "$slow_steps")"
boot_slow="$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-cancel-1"},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True}}}}))' "$WORK_DIR" "$WORK_ROOT" "$slow_steps")"
say_app "$approve_slow" >/dev/null
say_app "$boot_slow" >/dev/null
has_bg_pid() { say_app '{"Read":{"0":"Workshop"}}' | grep -q 'BG_CHILD='; }
if until_so has_bg_pid; then
    bg_pid="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,re,sys; d=json.load(sys.stdin); m=re.search(r"BG_CHILD=(\d+)", json.dumps(d)); print(m.group(1) if m else "")')"
    say_app '{"Workshop":{"0":{"CancelWorld":{"id":{"id":"w-cancel-1"}}}}}' >/dev/null
    is_suspended() { say_app '{"Read":{"0":"Workshop"}}' | grep -q '"Suspended"'; }
    if until_so is_suspended && ! kill -0 "$bg_pid" 2>/dev/null; then
        ok "Cancel mid-boot tore down process group with 0 orphan PIDs (child $bg_pid gone)"
    else
        no "Cancel mid-boot left orphan child PID $bg_pid"
        kill -9 "$bg_pid" 2>/dev/null || true
    fi
else
    no "slow build step did not stream BG_CHILD"
fi

# 4c. Approve + Boot real loopback fixture server behind authenticated reverse-proxy front door (AC-4) and verify FD_CLOEXEC via lsof.
live_steps='[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/api/health","depends_on":[],"env":[]}]'
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$WORK_DIR" "$live_steps")" >/dev/null
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-live-1"},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True,"branch":"feat/s4-check"}}}}))' "$WORK_DIR" "$WORK_ROOT" "$live_steps")" >/dev/null

is_live() { say_app '{"Read":{"0":"Workshop"}}' | grep -q '"Live"'; }
if until_so is_live; then
    ws_live="$(say_app '{"Read":{"0":"Workshop"}}')"
    child_info="$(python3 -c '
import json,sys
d=json.loads(sys.argv[1])
worlds=d["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]
w=[x for x in worlds if x["id"]["id"]=="w-live-1"][0]
print(w["pid"], w["port"], w["front_door_port"], w["url"], w["auth_token"])' "$ws_live")"
    read -r child_pid child_port front_port front_url auth_token <<<"$child_info"
    ok "fixture world reached Live at $front_url (front_door=$front_port -> app=$child_port pid=$child_pid)"
    if [ "$child_port" = "47821" ] || [ "$front_port" = "47821" ]; then no "allocated reserved port 47821"; else ok "loopback ports $front_port / $child_port are Clawban-allocated (not 47821)"; fi

    # AC-4 Security gate: missing token, foreign Origin, and DNS-rebinding Host MUST all return 403 and NEVER forward upstream.
    c_no_tok="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 "$front_url/")"
    is "front door rejects missing token with 403" "$c_no_tok" "403"
    c_evil_origin="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "X-Clawban-World-Token: $auth_token" -H "Origin: https://evil.example" "$front_url/")"
    is "front door rejects foreign Origin with 403" "$c_evil_origin" "403"
    c_bad_host="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "Host: evil.example:$front_port" -H "X-Clawban-World-Token: $auth_token" "$front_url/")"
    is "front door rejects DNS-rebinding Host with 403" "$c_bad_host" "403"

    # AC-4 HttpOnly; SameSite=Strict cookie bootstrap + 5/5 fixture requests captured (HTML, JS, /api/pixel.gif, POST /api/order, POST /api/save).
    cookie_jar="$TMP/cookies.txt"
    hdr_out="$TMP/hdrs.txt"
    c_html="$(curl -s -D "$hdr_out" -c "$cookie_jar" -o /dev/null -w '%{http_code}' --max-time 3 -H "X-Clawban-World-Token: $auth_token" "$front_url/")"
    is "front door bootstraps GET / (HTML) with 200" "$c_html" "200"
    if grep -qiE "Set-Cookie: __clawban_ws_${front_port}=.*HttpOnly; SameSite=Strict" "$hdr_out"; then
        ok "front door issues HttpOnly; SameSite=Strict session cookie"
    else
        no "front door missing HttpOnly; SameSite=Strict Set-Cookie: $(cat "$hdr_out")"
    fi
    c_js="$(curl -s -b "$cookie_jar" -o /dev/null -w '%{http_code}' --max-time 3 "$front_url/app.js")"
    c_gif="$(curl -s -b "$cookie_jar" -o /dev/null -w '%{http_code}' --max-time 3 "$front_url/api/pixel.gif")"
    c_ord="$(curl -s -b "$cookie_jar" -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H 'Content-Type: application/json' -d '{"item":"Widget","note":"s4"}' "$front_url/api/order")"
    c_sav="$(curl -s -b "$cookie_jar" -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H 'Content-Type: application/json' -d '{"note":"v2-fresh"}' "$front_url/api/save")"
    is "5/5 fixture requests via HttpOnly cookie return 200" "$c_html/$c_js/$c_gif/$c_ord/$c_sav" "200/200/200/200/200"

    has_5of5() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
d = json.load(sys.stdin)
worlds = d["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]
w = [x for x in worlds if x["id"]["id"] == "w-live-1"][0]
paths = {f["path"] for f in w.get("proxy_flows", [])}
need = {"/", "/app.js", "/api/pixel.gif", "/api/order", "/api/save"}
sys.exit(0 if need.issubset(paths) and w.get("proxy_rejected", 0) >= 3 else 1)'
    }
    if until_so has_5of5; then
        ok "front door captured all 5/5 fixture requests (/, /app.js, /api/pixel.gif, /api/order, /api/save) + 403 rejections"
    else
        no "front door did not report all 5/5 proxy_flows: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi

    # Mandatory AC-3 FD_CLOEXEC check via lsof: child dev server MUST inherit 0 engine.sock or data FDs.
    lsof_out="$(lsof -a -p "$child_pid" 2>/dev/null || true)"
    leaked="$(echo "$lsof_out" | grep -E "engine\.sock|\.bdb|$TMP/app\.home" || true)"
    if [ -z "$leaked" ]; then
        ok "lsof confirms 0 inherited engine.sock or data FDs in child dev server (pid=$child_pid)"
    else
        no "child dev server inherited forbidden FDs: $leaked"
    fi

    # AC-4 Clean StopWorld teardown: 0 leaked listening sockets on front_door_port in lsof!
    say_app '{"Workshop":{"0":{"StopWorld":{"id":{"id":"w-live-1"}}}}}' >/dev/null
    is_stopped() { say_app '{"Read":{"0":"Workshop"}}' | grep -q '"Stopped"'; }
    if until_so is_stopped; then
        leaked_sock="$(lsof -nP -iTCP:"$front_port" -sTCP:LISTEN 2>/dev/null || true)"
        if [ -z "$leaked_sock" ]; then
            ok "StopWorld closed front-door listener cleanly (lsof 0 sockets on 127.0.0.1:$front_port)"
        else
            no "front-door listener socket leaked after StopWorld: $leaked_sock"
        fi
    else
        no "StopWorld did not transition w-live-1 to Stopped"
    fi

    # Re-boot w-live-1 briefly before Section 5 so SIGKILL recovery verifies Live -> Invalid reconciliation.
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-live-1"},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True}}}}))' "$WORK_DIR" "$WORK_ROOT" "$live_steps")" >/dev/null
    if until_so is_live; then
        child_pid="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; print([x for x in ws if x["id"]["id"]=="w-live-1"][0]["pid"])')"
    fi
else
    no "fixture world did not reach Live: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# 5. SIGKILL `clawban-workshop`: boards + engine MUST remain responsive, world marked Invalid, worker restarts cleanly.
kill -9 "$first_pid"
card_reply="$(say_app "{\"Act\":{\"0\":{\"change\":\"ws-survive\",\"by\":\"User\",\"command\":{\"Card\":{\"0\":{\"Add\":{\"board\":\"$board_id\",\"cards\":[{\"title\":\"Board Survived SIGKILL\",\"column\":null,\"local_only\":true,\"edits\":[]}]}}}}}}}")"
if echo "$card_reply" | grep -q '"Did"'; then
    ok "board mutation succeeded immediately after SIGKILLing clawban-workshop"
else
    no "board mutation failed after SIGKILLing clawban-workshop: $card_reply"
fi

restarted() {
    local now; now="$(workers app)"
    [ -n "$now" ] && [ "$now" != "$first_pid" ] && say_app '{"Read":{"0":"Workshop"}}' | grep -q '"restarts":1'
}
if until_so restarted; then
    ws_after="$(say_app '{"Read":{"0":"Workshop"}}')"
    if echo "$ws_after" | grep -q '"Invalid"'; then
        ok "clawban-workshop restarted (new pid=$(workers app)) and reconciled stale world to Invalid"
    else
        no "restarted worker did not mark stale world Invalid: $ws_after"
    fi
else
    no "clawban-workshop did not recover after SIGKILL: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# Stop any fixture child left from before SIGKILL (since SIGKILL bypasses defer, clean up test fixture pid if still alive).
if [ -n "${child_pid:-}" ] && kill -0 "$child_pid" 2>/dev/null; then
    kill -9 "$child_pid" 2>/dev/null || true
fi

# Clean shutdown of engine tears down clawban-workshop and workshop.json.
exec 7>&-
if until_so none_left; then ok "no clawban-workshop worker left when engine exits"; else no "clawban-workshop worker still running"; fi
if has_file app; then no "workshop.json was left behind"; else ok "workshop.json removed cleanly"; fi

wait "$strange" || failed=1
wait "$lied" || failed=1
cat "$TMP/stranger" "$TMP/lied"
exit $failed
