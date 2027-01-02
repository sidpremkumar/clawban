#!/bin/bash
# The 4th program `clawban-workshop` supervised by `clawban-engine`: hardened-runtime CDHash auth,
# `begins_clean()` inherited-FD rejection, `FD_CLOEXEC` child-spawn isolation (`lsof` 0 engine.sock FDs),
# unapproved-repo refusal, mid-boot Cancel (0 orphan PIDs), and `SIGKILL` board-survival recovery.
# Usage: check.sh [--built]
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 1
export PATH="$PATH:$HOME/.blood/bin"

if [ "${1:-}" != --built ] && ! why="$(scripts/facts.py busy)"; then echo "FAIL  busy: $why"; exit 1; fi
scripts/facts.py build "${@:1:1}" engine.rounds:engine-rounds engine.trial:engine-trial workshop.main:clawban-workshop || exit 1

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
    for one in rounds:clawban trial:clawban-engine; do
        cp "build/engine-${one%:*}" "$TMP/$1/${one#*:}" && sign "$TMP/$1/${one#*:}" --options runtime
    done
    cp build/clawban-workshop "$TMP/$1/" && sign "$TMP/$1/clawban-workshop" "${@:2}"
}

workers() { ps -axo pid=,command= | awk -v path="$TMP/$1/clawban-workshop" '$2 == path { print $1 }'; }
until_so() { for _ in $(seq 200); do if "$@"; then return 0; fi; sleep .1; done; return 1; }
has_file() { [ -s "$TMP/$1.home/workshop.json" ]; }
is_there() { [ -n "$(workers "$1")" ]; }
none_left() { [ -z "$(workers app)" ]; }
say_app() { HOME="$TMP/none" CLAWBAN_HOME="$TMP/app.home" "$TMP/app/clawban" say "$1" 2>/dev/null; }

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
hold() { WITH_WORKSHOP=1 HOME="$TMP/none" CLAWBAN_HOME="$TMP/$1.home" "$TMP/$1/clawban" hold; }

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

# 4. Synthetic fixture repo inside a Clawban-scoped worktree root ($TMP/worlds/demo), copied from scripts/workshop/fixtures/workshop-demo/.
WORK_ROOT="$TMP/worlds"
WORK_DIR="$WORK_ROOT/demo"
mkdir -p "$WORK_DIR"
cp scripts/workshop/fixtures/workshop-demo/server.py "$WORK_DIR/server.py"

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

    # Smoke front-door auth gate (full 403/cookie/Host/Origin matrices live in worlds/*_tests.blood).
    c_no_tok="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 "$front_url/")"
    is "front door rejects missing token with 403" "$c_no_tok" "403"
    c_html="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "X-Clawban-World-Token: $auth_token" "$front_url/")"
    is "front door forwards authenticated GET / with 200" "$c_html" "200"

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

# Verify startup PGID reaping automatically killed the pre-SIGKILL fixture child without manual cleanup!
if [ -n "${child_pid:-}" ]; then
    child_reaped() { ! kill -0 "$child_pid" 2>/dev/null; }
    if until_so child_reaped; then
        ok "restarted clawban-workshop automatically reaped orphaned pre-SIGKILL dev-server PGID ($child_pid)"
    else
        no "restarted clawban-workshop left orphaned pre-SIGKILL dev-server PID $child_pid alive"
        kill -9 "$child_pid" 2>/dev/null || true
    fi
fi

# 6. Cross-process smoke of pre-write Clean redactor + BloodDB World Graph (0 sentinel bytes on disk).
#    Unit-level Learn, Capsule, OTLP, MCP client, Mission Capsule, and Http Gauntlet suites run directly in
#    Blood packages (`worlds`, `workshop`, `workshop.main`, `learn`, `graph`, `capsules`, `mcpclient`).
say_app '{"Workshop":{"0":{"RecordGraphSample":{"id":"root:world","target_id":"","route":"/api/patients/987654321/elena.vance@clinic.example","method":"GET","status":200,"timing_ms":1.2,"sql":"SELECT id FROM encounters WHERE email = '\''elena.vance@clinic.example'\'' AND mrn = 987654321","raw_body":"{\"patient\":\"Elena Vance-Kowalski\",\"ssn\":\"123-45-6789\"}","snapshot":"s5-baseline"}}}}' >/dev/null
graph_seeded() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
g = json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]
sys.exit(0 if g.get("ready") and g.get("verified") and g.get("facts", 0) >= 1 and g.get("latest_snapshot") == "s5-baseline" else 1)'
}
if until_so graph_seeded; then
    bdb_file="$TMP/app.home/workshop-graph/world-graph.bdb"
    orig_file="$TMP/app.home/workshop-graph/world-graph.jsonl"
    leaks="$(python3 -c '
import pathlib, sys
sentinels = [b"Elena", b"Vance", b"Kowalski", b"elena.vance", b"123-45-6789", b"987654321"]
found = []
for p in sys.argv[1:]:
    data = pathlib.Path(p).read_bytes()
    for s in sentinels:
        if s in data: found.append(f"{p}:{s.decode()}")
print(",".join(found))' "$bdb_file" "$orig_file")"
    is "0 raw PII/SQL sentinel bytes in .bdb and world-graph.jsonl" "$leaks" ""
else
    no "World Graph did not seed cleanly: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# 7. AC-10: Native Objective-C/WebKit ShellStage Multiverse Probe across 3 scaled branch Worlds (`base`, `fix`, `missing-btn`).
#     - 3 isolated branch Worlds behind separate S4 front doors + separate WKWebsiteDataStores
#     - `WKWebView.pageZoom` (0.40 on 480pt panes -> 1200px desktop viewport, 0 mobile hamburger collapse)
#     - Shared D4 response-hold schedule -> semantic Place Order click replays across shifted `fix` layout (`2 orders` vs `1 order`)
#     - Missing target on `missing-btn` pauses cleanly (`found=false`, `testId=place-order-btn`, 0 blind clicks)
#     - D9 per-World BloodDB observation branches (`multiverse/s10/{base,fix,missing-btn}`) forked from pinned snapshot
#     - Teardown hygiene: 0 orphan WebContent PIDs, 0 orphan child World PIDs, 0 leaked listening sockets (`lsof`)
S10_ROOT="$TMP/worlds/s10"
mkdir -p "$S10_ROOT"
S10_GIT="$TMP/s10-repo"
python3 scripts/workshop/fixtures/workshop-demo/init_two_commits.py "$S10_GIT" || no "AC-10 failed to init multi-branch fixture"
for br in base fix missing-btn; do
    git -C "$S10_GIT" worktree add -q --detach "$S10_ROOT/$br" "$br" || no "AC-10 failed git worktree add $br"
done

s10_steps='[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/api/health","depends_on":[],"env":[]}]'
for br in base fix missing-btn; do
    wdir="$S10_ROOT/$br"
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$wdir" "$s10_steps")" >/dev/null
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-s10-"+sys.argv[1]},"repo":sys.argv[2],"worktree":sys.argv[2],"worktree_root":sys.argv[3],"steps":json.loads(sys.argv[4]),"approved":True,"branch":sys.argv[1]}}}}))' "$br" "$wdir" "$S10_ROOT" "$s10_steps")" >/dev/null
done

s10_all_live() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws={w["id"]["id"]:w for w in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]}
need=("w-s10-base","w-s10-fix","w-s10-missing-btn")
sys.exit(0 if all(k in ws and ws[k]["state"]=="Live" and ws[k].get("front_door_port",0)>0 for k in need) else 1)'
}
if until_so s10_all_live; then
    s10_info="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws={w["id"]["id"]:w for w in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]}
for k in ("w-s10-base","w-s10-fix","w-s10-missing-btn"):
    w=ws[k]
    print(w["url"], w["auth_token"], w["pid"], w["front_door_port"], w["otel_port"])')"
    read -r u_base t_base p_base f_base o_base < <(sed -n '1p' <<<"$s10_info")
    read -r u_fix t_fix p_fix f_fix o_fix < <(sed -n '2p' <<<"$s10_info")
    read -r u_miss t_miss p_miss f_miss o_miss < <(sed -n '3p' <<<"$s10_info")
    ok "AC-10 booted 3 isolated branch Worlds behind separate S4 front doors ($f_base, $f_fix, $f_miss)"

    # Install identical D4 response-hold schedule (Delay 250ms on first POST /api/order) across all 3 S4 front doors.
    s10_sched='{"tier":"Owned","caps":{"maxBytes":4194304,"maxMessages":128,"maxDurationMs":15000},"rules":[{"id":1,"matchOp":{"transport":"","method":"POST","pathContains":"/api/order","occurrence":1},"action":"delay","delayMs":250,"duplicateCount":0,"enabled":true}]}'
    for br in base fix missing-btn; do
        say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"SetSchedule":{"id":{"id":"w-s10-"+sys.argv[1]},"schedule_json":sys.argv[2]}}}}))' "$br" "$s10_sched")" >/dev/null
    done
    # D9: Fork isolated BloodDB observation branches `multiverse/s10/{base,fix,missing-btn}` from a pinned snapshot.
    say_app '{"Workshop":{"0":{"StartMultiverse":{"run_id":"s10","snapshot":"mv-pin-s10","worlds":["base","fix","missing-btn"]}}}}' >/dev/null
    s10_mv_forked() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
mv=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["multiverse"]
bs=[b["obs_branch"] for b in mv.get("branches",[])]
sys.exit(0 if bs==["multiverse/s10/base","multiverse/s10/fix","multiverse/s10/missing-btn"] else 1)'
    }
    if until_so s10_mv_forked; then
        ok "AC-10 forked isolated BloodDB observation branches multiverse/s10/{base,fix,missing-btn} from pinned snapshot"
    else
        no "AC-10 did not fork multiverse observation branches: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi

    # Build and run the offscreen production `stage.m` WebKit probe against the 3 live front doors.
    S10_PROBE="$TMP/s10_probe"
    clang -fobjc-arc -O1 -framework AppKit -framework WebKit -framework Network \
        scripts/workshop/s10_probe.m shell/native/stage.m shell/native/stage_pick.m shell/native/page.m shell/native/pick.m \
        -o "$S10_PROBE" 2>"$TMP/s10_clang.err" || no "AC-10 failed to compile s10_probe: $(cat "$TMP/s10_clang.err")"
    if [ -x "$S10_PROBE" ]; then
        s10_json="$("$S10_PROBE" "$u_base" "$t_base" "$u_fix" "$t_fix" "$u_miss" "$t_miss" 2>"$TMP/s10_probe.err" || true)"
        s10_eval="$(python3 -c '
import json, sys
try:
    d = json.loads(sys.argv[1])
except Exception as e:
    print("PARSE_ERR:" + str(e)); sys.exit(0)
zs = d.get("zooms", [])
br, fr, mr = d.get("base_replay", {}), d.get("fix_replay", {}), d.get("miss_replay", {})
bd, fd, md = d.get("base_dom", {}), d.get("fix_dom", {}), d.get("miss_dom", {})
errs = []
vp_b, vp_f, vp_m = bd.get("viewportWidth", 0), fd.get("viewportWidth", 0), md.get("viewportWidth", 0)
oc_b, oc_f, oc_m = bd.get("orderCount", -1), fd.get("orderCount", -1), md.get("orderCount", -1)
bx, by, fx, fy = br.get("x"), br.get("y"), fr.get("x"), fr.get("y")
if not (len(zs) == 3 and all(abs(z - 0.40) < 0.02 for z in zs)): errs.append(f"zooms={zs}")
if not (vp_b >= 1024 and vp_f >= 1024 and vp_m >= 1024): errs.append(f"vp={vp_b}/{vp_f}/{vp_m}")
if bd.get("mobileCollapsed") or fd.get("mobileCollapsed") or md.get("mobileCollapsed"): errs.append("mobile_collapsed")
if not (br.get("found") and br.get("matchedBy") == "testId"): errs.append(f"base_replay={br}")
if not (fr.get("found") and fr.get("matchedBy") == "testId"): errs.append(f"fix_replay={fr}")
if bx == fx and by == fy: errs.append(f"not_shifted={bx},{by}")
if oc_b != 2 or oc_f != 1: errs.append(f"orders={oc_b}_vs_{oc_f}")
if mr.get("found") is not False or mr.get("anchor") != "testId=place-order-btn" or oc_m != 0: errs.append(f"miss={mr}/{md}")
if d.get("orphan_web_pids", 1) != 0: errs.append("orphan_web=" + str(d.get("orphan_web_pids")))
if errs: print("FAIL:" + ";".join(errs))
else: print(f"OK zoom={zs[0]:.2f} vp={vp_b}px base=({bx},{by})->2orders fix=({fx},{fy})->1order miss=paused(0orders) web_orphans=0")' "$s10_json")"
        if [[ "$s10_eval" == OK* ]]; then
            ok "AC-10 live ShellStage probe: $s10_eval"
        else
            no "AC-10 live ShellStage probe failed ($s10_eval): $s10_json $(cat "$TMP/s10_probe.err")"
        fi

        # Record Clean per-World observations into explicit BloodDB branches and verify isolated branch diff!
        say_app '{"Workshop":{"0":{"RecordMultiverseObs":{"run_id":"s10","world":"base","route":"/api/order","method":"POST","status":200,"order_count":2,"timing_ms":265.0,"missing_anchor":""}}}}' >/dev/null
        say_app '{"Workshop":{"0":{"RecordMultiverseObs":{"run_id":"s10","world":"fix","route":"/api/order","method":"POST","status":200,"order_count":1,"timing_ms":255.0,"missing_anchor":""}}}}' >/dev/null
        say_app '{"Workshop":{"0":{"RecordMultiverseObs":{"run_id":"s10","world":"missing-btn","route":"/api/order","method":"POST","status":0,"order_count":0,"timing_ms":0.0,"missing_anchor":"testId=place-order-btn"}}}}' >/dev/null
        s10_obs_ok() {
            say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
mv=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["multiverse"]
by={b["world"]:b for b in mv.get("branches",[])}
sys.exit(0 if by.get("base",{}).get("orders")==2 and by.get("fix",{}).get("orders")==1 and by.get("missing-btn",{}).get("missing_anchor")=="testId=place-order-btn" and mv.get("branch_diffs",0)>=1 else 1)'
        }
        if until_so s10_obs_ok; then
            ok "AC-10 BloodDB per-World branches recorded isolated 2-vs-1 order divergence + missing-target pause"
        else
            no "AC-10 BloodDB multiverse observations not recorded: $(say_app '{"Read":{"0":"Workshop"}}')"
        fi
    fi

    # StopMultiverse teardown hygiene: 0 orphan child World PIDs and 0 leaked listening sockets (`lsof`)!
    say_app '{"Workshop":{"0":{"StopMultiverse":{"run_id":"s10","world_ids":[{"id":"w-s10-base"},{"id":"w-s10-fix"},{"id":"w-s10-missing-btn"}]}}}}' >/dev/null
    s10_stopped() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws={w["id"]["id"]:w for w in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]}
need=("w-s10-base","w-s10-fix","w-s10-missing-btn")
sys.exit(0 if all(ws[k]["state"]=="Suspended" for k in need) else 1)'
    }
    if until_so s10_stopped; then
        s10_orphans=0
        for p in "$p_base" "$p_fix" "$p_miss"; do
            if [ -n "$p" ] && kill -0 "$p" 2>/dev/null; then s10_orphans=$((s10_orphans + 1)); fi
        done
        s10_socks="$(lsof -nP -iTCP:"$f_base,$f_fix,$f_miss,$o_base,$o_fix,$o_miss" -sTCP:LISTEN 2>/dev/null || true)"
        is "AC-10 StopMultiverse left 0 orphan child World PIDs and 0 leaked sockets" "$s10_orphans:${#s10_socks}" "0:0"
    else
        no "AC-10 StopMultiverse did not suspend all 3 Worlds"
    fi
else
    no "AC-10 3 Multiverse Worlds did not reach Live: $(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; print([(w["id"]["id"],w["state"],w.get("error",""),w.get("step",""),w.get("front_door_port",0)) for w in ws if w["id"]["id"].startswith("w-s10-")])' 2>&1)"
fi

# 8. Zero auto-merge paths in Mission Capsule & Workshop handlers + clean engine shutdown.
s11_merges="$(grep -rn '\.Merge\b' missions/capsule.blood engine/workshop_auth.blood mcp/tools/workshop.blood 2>/dev/null | grep -v '///' || true)"
is "AC-11 zero auto-merge paths in Mission Capsule & Workshop handlers" "${#s11_merges}" "0"

# Clean shutdown of engine tears down clawban-workshop and workshop.json.
exec 7>&-
if until_so none_left; then ok "no clawban-workshop worker left when engine exits"; else no "clawban-workshop worker still running"; fi
if has_file app; then no "workshop.json was left behind"; else ok "workshop.json removed cleanly"; fi

# 14. F4 P1 Live Regression: measure real idle dial rate of `clawban-workshop` over 3.2s after settling idle (must be <= 4 dials, not 11 Hz / ~35 dials!).
idle_dials="$(python3 -c '
import json, os, re, socket, subprocess, sys, time
tmp, ws_bin, eng_blood = sys.argv[1], sys.argv[2], sys.argv[3]
m = re.search(r"pub const BUILD:\s*str\s*=\s*\"([^\"]+)\"", open(eng_blood).read())
build = m.group(1) if m else "dev"
home = os.path.join(tmp, "idle.home")
os.makedirs(home, exist_ok=True)
sock_path = os.path.join(home, "engine.sock")
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
srv.bind(sock_path)
srv.listen(16)
srv.settimeout(0.2)
env = dict(os.environ, CLAWBAN_HOME=home, HOME=os.path.join(tmp, "none"))
proc = subprocess.Popen([ws_bin], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
hello = (json.dumps({"v": 1, "reply": {"Hello": {"build": build, "engine": "idle-probe"}}}) + "\n").encode()
ok_rep = (json.dumps({"v": 1, "reply": {"Workshop": {"0": "Ok"}}}) + "\n").encode()
ord_rep = (json.dumps({"v": 1, "reply": {"Workshop": {"0": {"Orders": {"0": []}}}}}) + "\n").encode()
# It settles in turns, not in seconds: ten polls and then a Heartbeat, however slowly a busy Mac takes them. What comes after that
# Heartbeat is idle. This waits at most 30 s for it, and counts nothing when it never comes, which fails.
measure_end = time.monotonic() + 30
polls = 0
settled = False
idle_count = 0
total_count = 0
try:
    while time.monotonic() < measure_end:
        try:
            c, _ = srv.accept()
        except socket.timeout:
            continue
        total_count += 1
        if settled:
            idle_count += 1
        try:
            c.settimeout(1.0)
            c.sendall(hello)
            f = c.makefile("rb")
            _ = f.readline()
            c.sendall(hello)
            line = f.readline()
            if b"PollOrders" in line:
                polls += 1
                c.sendall(ord_rep)
            else:
                c.sendall(ok_rep)
                if polls >= 10 and not settled:
                    settled = True
                    measure_end = time.monotonic() + 3.2
            f.close()
        except Exception:
            pass
        finally:
            c.close()
finally:
    srv.close()
    try:
        os.unlink(sock_path)
    except Exception:
        pass
    try:
        proc.wait(timeout=3)
    except Exception:
        proc.kill()
        proc.wait(timeout=2)
print(f"{idle_count}:{total_count}")' "$TMP" "$W" "data/engine.blood" 2>/dev/null || echo "999:0")"
idle_cnt="${idle_dials%%:*}"
if [ "$idle_cnt" -ge 1 ] && [ "$idle_cnt" -le 4 ]; then
    ok "F4 P1 idle clawban-workshop dial rate backed off cleanly ($idle_cnt dials in 3.2s vs ~35 at 11 Hz; total=${idle_dials#*:})"
else
    no "F4 P1 idle clawban-workshop dial rate out of bounds: $idle_dials (expected 1..4 dials in 3.2s)"
fi

wait "$strange" || failed=1
wait "$lied" || failed=1
cat "$TMP/stranger" "$TMP/lied"
exit $failed
