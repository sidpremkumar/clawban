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

    # Two servers in one World, each on a port of its own, and a World of one command.
    boot_as() {
        say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$WORK_DIR" "$2")" >/dev/null
        say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":sys.argv[4]},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True}}}}))' "$WORK_DIR" "$WORK_ROOT" "$2" "$1")" >/dev/null
    }
    world_of() { say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; w=[x for x in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"] if x["id"]["id"]==sys.argv[1]]; w and print(w[0]["state"], str(w[0]["progress"])+"/"+str(w[0]["total_steps"]), w[0]["step"], w[0]["port"], w[0]["url"], w[0]["auth_token"], w[0]["error"])' "$1"; }
    is_over() { world_of "$1" | grep -qE '^(Live|Passed|Invalid) '; }
    boot_as w-two-1 '[{"name":"web","command":"/usr/bin/python3","args":["-c","import http.server,os,urllib.request as u\nclass H(http.server.BaseHTTPRequestHandler):\n  def do_GET(s): b=u.urlopen(os.environ[\"API\"]).read(); s.send_response(200); s.end_headers(); s.wfile.write(b\"via web \"+b)\nhttp.server.HTTPServer((\"127.0.0.1\",int(os.environ[\"PORT\"])),H).serve_forever()"],"kind":"server","primary":true,"depends_on":["api-server"],"env":[{"key":"API","value":"http://127.0.0.1:${STEP_API_SERVER_PORT}/api/health"}]},{"name":"api-server","command":"/usr/bin/python3","args":["server.py","--port","$PORT"],"kind":"server","ready_path":"/api/health"}]'
    until_so is_over w-two-1
    read -r two_state two_steps two_page two_port two_url two_token two_error <<<"$(world_of w-two-1)"
    is "a recipe with two servers reaches 2/2 Live on its primary one ($two_error)" "$two_state $two_steps $two_page" "Live 2/2 web"
    two_says="$(curl -s --max-time 5 -H "X-Clawban-World-Token: $two_token" "$two_url/")"
    if [[ "$two_says" == "via web "?* ]]; then ok "its page on port $two_port reached the api server on the other port"; else no "its page did not reach the api server: $two_says"; fi
    say_app '{"Workshop":{"0":{"StopWorld":{"id":{"id":"w-two-1"}}}}}' >/dev/null

    # A page of a dev server, whose api takes calls of http://localhost:* alone, and whose steps name the real PostHog.
    boot_as w-page-1 '[{"name":"web","command":"/usr/bin/python3","args":["-c","import http.server,os,urllib.request as u\nprint(\"HOSTS\",os.environ[\"POSTHOG_HOST\"],os.environ[\"VITE_PUBLIC_POSTHOG_HOST\"],flush=True)\nclass H(http.server.BaseHTTPRequestHandler):\n  def log_message(s,*a): pass\n  def do_GET(s):\n    o=s.headers.get(\"Origin\",\"\"); s.send_response(200)\n    if o.startswith(\"http://localhost:\"): s.send_header(\"Access-Control-Allow-Origin\",o)\n    s.end_headers()\n    if s.path==\"/order\": s.wfile.write(u.urlopen(u.Request(os.environ[\"POSTHOG_HOST\"]+\"/batch/\",data=b\"{\\\"batch\\\":[{\\\"event\\\":\\\"order of jane-doe@clinic.example\\\",\\\"properties\\\":{\\\"$current_url\\\":\\\"/staff/jane-doe\\\"}}]}\")).read())\nhttp.server.ThreadingHTTPServer((\"127.0.0.1\",int(os.environ[\"PORT\"])),H).serve_forever()"],"kind":"server","ready_path":"/","env":[{"key":"POSTHOG_HOST","value":"https://us.i.posthog.com"},{"key":"VITE_PUBLIC_POSTHOG_HOST","value":"https://us.i.posthog.com"}]}]'
    until_so is_over w-page-1
    read -r page_state _ _ page_port page_url page_token page_error <<<"$(world_of w-page-1)"
    is "a World's page opens at localhost ($page_error)" "$page_state ${page_url%:*}" "Live http://localhost"
    allowed="$(curl -s -D - -o /dev/null --max-time 3 -H "Origin: $page_url" "http://localhost:$page_port/api/me" | tr -d '\r' | awk 'tolower($1) == "access-control-allow-origin:" { print $2 }')"
    is "an api that takes calls of http://localhost:* alone takes those of the World's page" "$allowed" "$page_url"
    names=""
    for name in localhost 127.0.0.1; do
        at="http://$name:${page_url##*:}"
        names="$names $(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "Origin: $at" -b "__clawban_ws_${page_url##*:}=$page_token" "$at/")$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 "$at/")$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "Origin: https://evil.example" -b "__clawban_ws_${page_url##*:}=$page_token" "$at/")"
    done
    is "both names of the front door take its cookie, and refuse no token and a foreign Origin" "$names" " 200403403 200403403"
    is "and a name that only starts with localhost is refused" "$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "Host: localhost.evil.example:${page_url##*:}" -H "X-Clawban-World-Token: $page_token" "$page_url/")" "403"

    python3 - "$page_url" "$page_token" <<'EOF'
import sys, urllib.request as u
modules = [p % i for i in range(40) for p in ("/@fs/Users/jane-doe/web/src/m%d.tsx", "/@id/m%d", "/node_modules/.vite/deps/m%d.js?v=1", "/assets/m%d.js.map")]
for path in ["/staff/jane-doe", *modules, "/staff/01J9ZQ4T7V8W5X6Y3A2B1C0DEF", "/invite/q7Zk2p", "/order"]:
    u.urlopen(u.Request(sys.argv[1] + path, headers={"X-Clawban-World-Token": sys.argv[2]}), timeout=5).read()
EOF
    page_holds() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
w = [x for x in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"] if x["id"]["id"] == "w-page-1"][0]
paths, logs = [f["path"] for f in w["proxy_flows"]], " ".join(l["text"] for l in w["logs"])
at = "http://localhost:%d" % w["posthog_port"]
good = {"every request counted": w["proxy_requests"] >= 164, "calls listed": {"/staff/jane-doe", "/order"} <= set(paths), "no module listed": not any("/@" in p or ".vite" in p or ".map" in p for p in paths),
        "both PostHog hosts are the stand-in": "HOSTS %s %s" % (at, at) in logs, "one event, by its scrubbed name": w["posthog_received"] == 1 and w["posthog_events"] == ["order of [EMAIL]"]}
print(", ".join(k for k, v in good.items() if not v) or "all")'
    }
    page_settled() { [ "$(page_holds)" = all ]; }
    until_so page_settled
    is "a page load of 160 modules leaves its calls in the traffic list, and its PostHog event stays on this Mac (else: what is missing)" "$(page_holds)" "all"
    say_app '{"Workshop":{"0":{"StopWorld":{"id":{"id":"w-page-1"}}}}}' >/dev/null
    boot_as w-command-1 '[{"name":"test","command":"/bin/sh","args":["-c","echo tested"],"kind":"command"}]'
    until_so is_over w-command-1
    is "a recipe of one command passes on exit 0" "$(world_of w-command-1 | cut -d' ' -f1-3)" "Passed 1/1 test"
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$WORK_DIR" "$live_steps")" >/dev/null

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

# 6. AC-5: Pre-write Clean redactor + BloodDB World Graph (0 sentinel bytes, ERR_TORN_TAIL repair, delete+rebuild parity).
say_app '{"Workshop":{"0":{"RecordGraphSample":{"id":"root:world","target_id":"","route":"/api/patients/987654321/elena.vance@clinic.example","method":"GET","status":200,"timing_ms":1.2,"sql":"SELECT id FROM encounters WHERE email = '\''elena.vance@clinic.example'\'' AND mrn = 987654321","raw_body":"{\"patient\":\"Elena Vance-Kowalski\",\"ssn\":\"123-45-6789\"}","snapshot":""}}}}' >/dev/null
say_app '{"Workshop":{"0":{"RecordGraphSample":{"id":"hop:1","target_id":"root:world","route":"/api/orders/101","method":"POST","status":200,"timing_ms":1.4,"sql":"SELECT id FROM orders WHERE JWT_SECRET=made-up-value-1 AND POSTHOG_KEY=made-up-value-2 AND a = phc_made-up-value-3 AND b = sk_live_made-up-value-4 AND c = whsec_made-up-value-5 AND {\"password\":\"made-up-value-6\"}","raw_body":"{\"name\":\"Elena Vance-Kowalski\"}","snapshot":""}}}}' >/dev/null
say_app '{"Workshop":{"0":{"RecordGraphSample":{"id":"hop:2","target_id":"hop:1","route":"/api/orders/102","method":"POST","status":200,"timing_ms":1.6,"sql":"","raw_body":"","snapshot":""}}}}' >/dev/null
say_app '{"Workshop":{"0":{"RecordGraphSample":{"id":"hop:3","target_id":"hop:2","route":"/api/orders/103","method":"POST","status":200,"timing_ms":1.8,"sql":"","raw_body":"","snapshot":"s5-baseline"}}}}' >/dev/null

graph_seeded() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
g = json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]
sys.exit(0 if g.get("ready") and g.get("verified") and g.get("facts", 0) >= 4 and g.get("edges", 0) >= 3 and g.get("rev_edges", 0) >= 3 and g.get("latest_snapshot") == "s5-baseline" and g.get("last_query_digest") not in (None, "", sys.argv[1]) else 1)' "${four_digest:-}"
}
# The last sample changes no count, only the digest: without the wait, the digest from before it is compared with the one after a restart.
until_so graph_seeded && four_digest="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]["last_query_digest"])')"
say_app '{"Workshop":{"0":{"RecordGraphSample":{"id":"root:world","target_id":"","route":"/api/patients/987654321/elena.vance@clinic.example","method":"POST","status":201,"timing_ms":2.1,"sql":"UPDATE encounters SET status = '\''done'\'' WHERE mrn = 987654321","raw_body":"{\"ssn\":\"123-45-6789\"}","snapshot":""}}}}' >/dev/null
if until_so graph_seeded; then
    graph_before="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
g = json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]
print(g["facts"], g["edges"], g["rev_edges"], g["latest_snapshot"], g["last_query_digest"])')"
    read -r g_facts g_edges g_rev g_snap g_digest <<<"$graph_before"
    ok "World Graph seeded (facts=$g_facts edges=$g_edges rev=$g_rev snap=$g_snap digest=$g_digest)"

    # Learn read no routes yet, so no word of a path is known to be the code's.
    is "the page's calls are in the World Graph without a word of their paths" "$(grep -c '/:param/:param' "$TMP/app.home/workshop-graph/world-graph.jsonl" | sed 's/^[1-9][0-9]*$/some/')" some

    # Raw byte scan of .bdb and plain JSON originals: 0 raw PII / SQL sentinel bytes on disk!
    bdb_file="$TMP/app.home/workshop-graph/world-graph.bdb"
    orig_file="$TMP/app.home/workshop-graph/world-graph.jsonl"
    leaks="$(python3 -c '
import pathlib, sys
sentinels = [b"Elena", b"Vance", b"Kowalski", b"elena.vance", b"123-45-6789", b"987654321",
             b"jane-doe", b"/Users/", b"@fs", b".vite", b"01J9ZQ4T7V8W5X6Y3A2B1C0DEF", b"q7Zk2p", b"made-up-value"]
found = []
for p in sys.argv[1:]:
    data = pathlib.Path(p).read_bytes()
    for s in sentinels:
        if s in data: found.append(f"{p}:{s.decode()}")
print(",".join(found))' "$bdb_file" "$orig_file")"
    is "0 raw PII/SQL sentinel bytes in .bdb and world-graph.jsonl" "$leaks" ""

    # Inject ERR_TORN_TAIL bytes into .bdb and kill clawban-workshop -> supervisor restarts & repairs cleanly.
    cur_pid="$(workers app)"
    kill -9 "$cur_pid"
    until_so bash -c "test \"\$(ps -axo pid=,command= | awk -v path='$TMP/app/clawban-workshop' '\$2 == path { print \$1 }')\" != '$cur_pid'" || true
    # Wait briefly, then stop the just-restarted worker only if needed; instead inject right after kill before restart completes or via Rebuild after torn tail.
    # For deterministic torn-tail injection without racing supervisor restart, pause briefly until worker is up, then SIGSTOP/append? Better: test ERR_TORN_TAIL by stopping engine, appending torn bytes, or checking after restart.
    # Wait for restarted worker to settle, then SIGKILL + immediately append torn tail bytes before supervisor backoff finishes!
    restarted_2() {
        local now; now="$(workers app)"
        [ -n "$now" ] && [ "$now" != "$cur_pid" ] && say_app '{"Read":{"0":"Workshop"}}' | grep -q '"ready":true'
    }
    if until_so restarted_2; then
        # Supervisor has a backoff pause on consecutive restarts, giving a clean window right after SIGKILL!
        p2="$(workers app)"
        kill -9 "$p2"
        python3 -c '
import pathlib, sys
p = pathlib.Path(sys.argv[1])
with p.open("ab") as f: f.write(b"TXN2\x01\x02\x03\x04torn-tail-check")' "$bdb_file"
        torn_repaired() {
            local now; now="$(workers app)"
            [ -n "$now" ] && [ "$now" != "$p2" ] && say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
g = json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]
sys.exit(0 if g.get("ready") and g.get("verified") and g.get("recovery") == "Repaired (ERR_TORN_TAIL)" else 1)'
        }
        if until_so torn_repaired; then
            torn_digest="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]["last_query_digest"])')"
            is "ERR_TORN_TAIL repaired on clawban-workshop restart with identical query digest" "$torn_digest" "$g_digest"
        else
            no "clawban-workshop did not report Repaired (ERR_TORN_TAIL): $(say_app '{"Read":{"0":"Workshop"}}')"
        fi

        # Delete .bdb completely and restart clawban-workshop -> auto-rebuild from sorted JSON originals with 100% parity!
        p3="$(workers app)"
        kill -9 "$p3"
        rm -f "$bdb_file"
        rebuilt_ok() {
            local now; now="$(workers app)"
            [ -n "$now" ] && [ "$now" != "$p3" ] && say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
g = json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]
sys.exit(0 if g.get("ready") and g.get("verified") and g.get("recovery") == "Rebuilt (sorted JSON)" else 1)'
        }
        if until_so rebuilt_ok; then
            rebuilt_info="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json, sys
g = json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["graph"]
print(g["facts"], g["edges"], g["rev_edges"], g["latest_snapshot"], g["last_query_digest"])')"
            is "delete .bdb + restart rebuild yields 100% identical graph parity" "$rebuilt_info" "$graph_before"
        else
            no "clawban-workshop did not rebuild from sorted JSON after deleting .bdb: $(say_app '{"Read":{"0":"Workshop"}}')"
        fi
    else
        no "clawban-workshop did not settle before torn-tail test"
    fi
else
    no "World Graph did not seed cleanly: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# 7. AC-6: Probe-verified Repo Learn (Pass 1 0-spawn discovery -> Pass 2 live front-door probe -> /api/does-not-exist Failed -> guarded Merge Proven -> snapshot time-travel -> file-drift Stale -> Clean export).
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-learn-1"},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True,"branch":"feat/s6-learn"}}}}))' "$WORK_DIR" "$WORK_ROOT" "$live_steps")" >/dev/null
learn_world_live() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]
w=[x for x in ws if x["id"]["id"]=="w-learn-1"]
sys.exit(0 if w and w[0]["state"]=="Live" and w[0].get("front_door_port",0)>0 else 1)'
}
if until_so learn_world_live; then
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"StartLearn":{"repo":sys.argv[1],"extra_routes":["/api/does-not-exist"]}}}}))' "$WORK_DIR")" >/dev/null
    learn_staged() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]
sys.exit(0 if l.get("branch","").startswith("learn/") and l.get("pass1_spawns",1)==0 and len(l.get("discovered",[]))>=8 else 1)'
    }
    if until_so learn_staged; then
        ok "AC-6 Pass 1 discovered fixture routes/personas with 0 subprocesses onto learn/<id>"
        say_app '{"Workshop":{"0":{"ProbeLearn":{"world_id":{"id":"w-learn-1"}}}}}' >/dev/null
        learn_probed() {
            say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]
d=l.get("discovered",[])
bogus=[f for f in d if f["route"]=="/api/does-not-exist" and "Failed" in f["status"]]
ok_r=[f for f in d if f["route"]=="/api/health" and "Proven" in f["status"]]
sys.exit(0 if bogus and ok_r else 1)'
        }
        if until_so learn_probed; then
            ok "AC-6 Pass 2 live front-door probe marked valid routes Proven and /api/does-not-exist Failed (HTTP 404)"
            # A plain probe sends no POST. The one that the user picks is sent, and the others still aren't.
            posts() {
                say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]
p={f["route"]:f["status"] for f in l["discovered"] if f["kind"]=="route" and f["method"]!="GET"}
print(l.get("error",""), len(p)>1, "Proven" in p.get("/api/save",""), all(s=="NotTried" or "NotTried" in s for r,s in p.items() if r!="/api/save"))'
            }
            is "Probe sent no route that writes" "$(posts)" " True False True"
            say_app '{"Workshop":{"0":{"ProbeLearn":{"world_id":{"id":"w-learn-1"},"mutating_route":"route:POST:/api/save"}}}}' >/dev/null
            one_post() { [ "$(posts)" = " True True True" ]; }
            if until_so one_post; then ok "Probe sent the one POST that was picked, and no other"; else no "the picked POST wasn't probed alone: $(posts)"; fi
            heads="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]; print(l["main_head"], l["learn_head"])')"
            read -r mh lh <<<"$heads"
            # Guarded merge with stale head MUST fail closed with ERR_HEAD_CHANGED!
            say_app "{\"Workshop\":{\"0\":{\"MergeLearn\":{\"expected_head\":99999,\"expected_source\":$lh,\"snapshot_name\":\"commit-bad\"}}}}" >/dev/null
            stale_refused() { say_app '{"Read":{"0":"Workshop"}}' | grep -q 'ERR_HEAD_CHANGED'; }
            if until_so stale_refused; then ok "AC-6 guarded merge rejected stale --if-head with ERR_HEAD_CHANGED"; else no "AC-6 stale merge not refused"; fi

            # Valid guarded merge promotes ONLY Proven facts and pins named commit snapshot!
            say_app "{\"Workshop\":{\"0\":{\"MergeLearn\":{\"expected_head\":$mh,\"expected_source\":$lh,\"snapshot_name\":\"commit-s6-v1\"}}}}" >/dev/null
            learn_merged() {
                say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]
mf=l.get("merged_facts",[])
snaps=[s["name"] for s in l.get("snapshots",[])]
has_bogus=any(f["route"]=="/api/does-not-exist" for f in mf)
sys.exit(0 if mf and not has_bogus and "commit-s6-v1" in snaps else 1)'
            }
            if until_so learn_merged; then
                ok "AC-6 guarded Merge Proven promoted only Proven facts to main (excluded /api/does-not-exist) and pinned commit-s6-v1"
                # Export Clean proven routes into Clawban's data folder (never creating <repo>/.clawban/) BEFORE mutating server.py so facts are Proven.
                say_app '{"Workshop":{"0":{"ExportLearnRecipe":{}}}}' >/dev/null
                exported_path() {
                    say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"].get("exported_recipe",""))'
                }
                exported_ok() { local p; p="$(exported_path)"; [ -n "$p" ] && [ -s "$p" ]; }
                if until_so exported_ok; then
                    exp_path="$(exported_path)"
                    exp_bad="$(python3 -c 'import pathlib,sys; t=pathlib.Path(sys.argv[1]).read_text(); print("ok" if "/api/health" in t and "/api/does-not-exist" not in t and "alice" in t else "bad")' "$exp_path")"
                    is "AC-6 exported Clean route facts (Proven routes only, 0 Failed)" "$exp_bad" "ok"
                    if [ -e "$WORK_DIR/.clawban" ]; then no "AC-6 export dirtied target repo with .clawban/"; else ok "AC-6 export kept target repo free of .clawban/"; fi
                else
                    no "AC-6 did not export Clean route facts"
                fi

                # File-drift staleness: mutate server.py -> Proven flips to Stale!
                printf '\n# drifted for AC-6 check\n' >> "$WORK_DIR/server.py"
                say_app '{"Workshop":{"0":{"CheckLearnStaleness":{}}}}' >/dev/null
                stale_flipped() {
                    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]
sys.exit(0 if any("Stale" in f["status"] for f in l.get("merged_facts",[])) else 1)'
                }
                if until_so stale_flipped; then ok "AC-6 file drift flipped merged Proven facts to Stale"; else no "AC-6 file drift did not flip facts to Stale"; fi

                # Commit snapshot historical query still returns exact prior Proven routes after Stale mutation!
                say_app '{"Workshop":{"0":{"QuerySnapshot":{"snapshot":"commit-s6-v1"}}}}' >/dev/null
                snap_ok() {
                    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
l=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["learn"]
r=l.get("snapshot_routes",[])
sys.exit(0 if l.get("active_snapshot")=="commit-s6-v1" and "GET /api/health" in r and "GET /api/list" in r and "GET /api/does-not-exist" not in r else 1)'
                }
                if until_so snap_ok; then ok "AC-6 commit-s6-v1 snapshot query returned exact historical routes cleanly"; else no "AC-6 commit snapshot query failed"; fi
            else
                no "AC-6 guarded merge failed: $(say_app '{"Read":{"0":"Workshop"}}')"
            fi
        else
            no "AC-6 live probe did not finish: $(say_app '{"Read":{"0":"Workshop"}}')"
        fi
    else
        no "AC-6 Pass 1 discovery did not stage learn/<id>: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi
    say_app '{"Workshop":{"0":{"StopWorld":{"id":{"id":"w-learn-1"}}}}}' >/dev/null
else
    no "AC-6 world w-learn-1 did not reach Live"
fi

# 8. AC-7: Isolated Pin Mode Capsule Freeze + Clawban 3x Base Red -> 3x Head Green + Unapproved/Tamper/Crash/Flaky gates.
CAP_REPO="$TMP/cap-repo"
python3 scripts/workshop/fixtures/workshop-demo/init_two_commits.py "$CAP_REPO" || no "failed to init two-commit S7 fixture"
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"FreezeCapsule":{"id":"cap-s7-live","repo":sys.argv[1],"commit":"base","persona":"alice","start_route":"/","anchor":"testId=rendered-note","schedule_json":"{\"rules\":[{\"action\":\"holdUntil\",\"matchOp\":{\"method\":\"POST\",\"pathContains\":\"/api/save\"},\"releaseAfter\":{\"method\":\"GET\",\"pathContains\":\"/api/list\"}}]}","assertion_name":"stale_refetch_synced","expected":"synced"}}}}))' "$CAP_REPO")" >/dev/null
cap_frozen() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("id")=="cap-s7-live" and len(c.get("check_digest",""))==64 else 1)'
}
if until_so cap_frozen; then
    ok "AC-7 Capsule frozen in clawban-workshop with 64-hex SHA-256 check_digest"
    # 8.0 Unapproved repo MUST fail closed BEFORE approving boot recipe!
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"fix","tamper_check":""}}}}))' "$CAP_REPO")" >/dev/null
    cap_unapproved() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("verdict")=="Blocked" and "unapproved or missing boot recipe" in c.get("reason","") else 1)'
    }
    if until_so cap_unapproved; then ok "O4 unapproved repo failed closed on RunCapsule (Blocked · unapproved or missing boot recipe)"; else no "O4 unapproved repo did not fail closed: $(say_app '{"Read":{"0":"Workshop"}}')"; fi

    # Approve CAP_REPO's real boot recipe so WorldCapsuleExecutor boots detached worktrees behind S4 front door.
    cap_steps='[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/api/health","depends_on":[],"env":[]}]'
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$CAP_REPO" "$cap_steps")" >/dev/null

    # 8a. Tamper refusal (mutating expected check after freezing check_digest MUST fail closed -> Blocked).
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"fix","tamper_check":"softened"}}}}))' "$CAP_REPO")" >/dev/null
    cap_tampered() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("verdict")=="Blocked" and "ERR_CHECK_TAMPERED" in c.get("reason","") and len(c.get("runs",[]))==0 else 1)'
    }
    if until_so cap_tampered; then ok "AC-7 tampered check_digest refused (Blocked · ERR_CHECK_TAMPERED, 0 runs)"; else no "AC-7 tamper check was not refused"; fi

    # 8b. Base crash is NOT valid red -> Blocked.
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"crash","head_ref":"fix","tamper_check":""}}}}))' "$CAP_REPO")" >/dev/null
    cap_crashed() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("verdict")=="Blocked" and "crash does not count as valid red" in c.get("reason","") else 1)'
    }
    if until_so cap_crashed; then ok "AC-7 base crash refused as valid red (Blocked)"; else no "AC-7 base crash was not refused"; fi

    # 8c. Mixed 2/3 run -> Inconclusive (Flaky), never Passing.
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"flaky","tamper_check":""}}}}))' "$CAP_REPO")" >/dev/null
    cap_flaky() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("verdict")=="Inconclusive" and c.get("flaky") is True else 1)'
    }
    if until_so cap_flaky; then ok "AC-7 2/3 mixed run classified Inconclusive (Flaky), never Passed"; else no "AC-7 2/3 flaky run not marked Inconclusive"; fi

    # 8d. Real two-commit base -> fix: 3/3 base FAIL (stale_refetch_synced) -> 3/3 fix PASS!
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"fix","tamper_check":""}}}}))' "$CAP_REPO")" >/dev/null
    cap_passed() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]
runs=c.get("runs",[])
b_fail=sum(1 for r in runs if r["phase"]=="base" and r["status"]=="FAIL")
h_pass=sum(1 for r in runs if r["phase"]=="head" and r["status"]=="PASS")
sys.exit(0 if c.get("verdict")=="Passed" and not c.get("flaky") and b_fail==3 and h_pass==3 and c.get("failing_assertion")=="stale_refetch_synced" else 1)'
    }
    # 8e. The run is on a thread of its own: an order is answered while it goes on. This one, another check under the frozen id, is refused.
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"FreezeCapsule":{"id":"cap-s7-live","repo":sys.argv[1],"commit":"base","persona":"alice","start_route":"/","anchor":"testId=rendered-note","schedule_json":"","assertion_name":"stale_refetch_synced","expected":"anything"}}}}))' "$CAP_REPO")" >/dev/null
    cap_answers_beside_run() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("verdict")=="Running" and "ERR_CAPSULE_FROZEN" in c.get("error","") else 1)'
    }
    if until_so cap_answers_beside_run; then ok "P1 an order is answered while a Capsule runs, and a frozen capsule_id refuses another check (ERR_CAPSULE_FROZEN)"; else no "P1 no answer while the Capsule ran: $(say_app '{"Read":{"0":"Workshop"}}')"; fi
    if until_so cap_passed; then
        cap_wts="$(git -C "$CAP_REPO" worktree list --porcelain | grep -c '^worktree ' || true)"
        is "AC-7 live two-commit Capsule passed via WorldCapsuleExecutor (3/3 base red -> 3/3 fix green, 0 leaked worktrees)" "$cap_wts" "1"
    else
        no "AC-7 live 3x red -> 3x green did not pass: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi
else
    no "AC-7 Capsule did not freeze: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# 9. AC-8: Authenticated Local OTLP/HTTP Receiver (401/403), SQL Literal Scrubbing (0 PII on disk/.bdb), Exact traceparent Join, and Clean Non-OTel Fallback.
OTEL_DIR="$WORK_ROOT/otel-demo"
mkdir -p "$OTEL_DIR"
cp scripts/workshop/fixtures/workshop-demo/server.py "$OTEL_DIR/server.py"
otel_steps='[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/api/health","depends_on":[],"env":[]}]'
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$OTEL_DIR" "$otel_steps")" >/dev/null
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-otel-1"},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True,"branch":"feat/s8-otel"}}}}))' "$OTEL_DIR" "$WORK_ROOT" "$otel_steps")" >/dev/null
otel_world_live() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]
w=[x for x in ws if x["id"]["id"]=="w-otel-1"]
sys.exit(0 if w and w[0]["state"]=="Live" and w[0].get("front_door_port",0)>0 and w[0].get("otel_port",0)>0 else 1)'
}
if until_so otel_world_live; then
    otel_info="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]
w=[x for x in ws if x["id"]["id"]=="w-otel-1"][0]
print(w["front_door_port"], w["otel_port"], w["url"], w["auth_token"])')"
    read -r o_front o_port o_url o_tok <<<"$otel_info"

    # 9a. Unauthenticated POST -> 401, wrong bearer -> 401, bad Host -> 403, foreign Origin -> 403, 0 spans inserted!
    o_noauth="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H 'Content-Type: application/json' -d '{"resourceSpans":[]}' "http://127.0.0.1:$o_port/v1/traces")"
    is "AC-8 unauthenticated POST /v1/traces rejected with 401" "$o_noauth" "401"
    o_badtok="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H 'Authorization: Bearer badtoken000000000000000000000000' -d '{"resourceSpans":[]}' "http://127.0.0.1:$o_port/v1/traces")"
    is "AC-8 bad bearer token POST /v1/traces rejected with 401" "$o_badtok" "401"
    o_badhost="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H "Host: evil.example:$o_port" -d '{"resourceSpans":[]}' "http://127.0.0.1:$o_port/v1/traces")"
    is "AC-8 bad Host POST /v1/traces rejected with 403" "$o_badhost" "403"
    o_spans_before="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; w=[x for x in ws if x["id"]["id"]=="w-otel-1"][0]; print(len(w.get("otel_spans",[])))')"
    is "AC-8 rejected OTLP requests inserted 0 spans" "$o_spans_before" "0"

    # 9b. Trigger POST /api/order through S4 front door -> exact traceparent join + SQL literal scrubbing!
    o_hdrs="$TMP/otel-order-hdrs.txt"
    o_ord_code="$(curl -s -D "$o_hdrs" -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H "X-Clawban-World-Token: $o_tok" -H 'Content-Type: application/json' -d '{"item":"Widget Alpha","note":"s8-pii-sentinel-4419"}' "$o_url/api/order")"
    is "AC-8 POST /api/order through Owned front door returned 200" "$o_ord_code" "200"
    o_tp="$(grep -i '^traceparent:' "$o_hdrs" | head -1 | awk '{print $2}' | tr -d '\r\n')"
    o_tid="$(echo "$o_tp" | cut -d- -f2)"
    if [ "${#o_tp}" -eq 55 ] && [ "${#o_tid}" -eq 32 ]; then ok "AC-8 front door injected W3C traceparent ($o_tp)"; else no "AC-8 missing W3C traceparent header: $o_tp"; fi

    otel_joined() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
tid=sys.argv[1]
ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]
w=[x for x in ws if x["id"]["id"]=="w-otel-1"][0]
sp=w.get("otel_spans",[])
has_req=any(s["trace_id"]==tid and s["name"]=="POST /api/order" and "scripts/workshop/fixtures/workshop-demo/server.py:" in s.get("file_line","") for s in sp)
has_sql=any(s["trace_id"]==tid and s.get("table")=="orders" and "VALUES (?, ?, ?, ?)" in s.get("normalized_sql","") for s in sp)
sys.exit(0 if has_req and has_sql and w.get("otel_rejected",0)>=3 else 1)' "$o_tid"
    }
    if until_so otel_joined; then
        ok "AC-8 exact traceparent joined POST /api/order -> OTel span waterfall -> normalized SQL (?) -> server.py:line"
    else
        no "AC-8 OTel spans did not join traceparent $o_tid: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi

    # 9c. Raw disk byte scan on .bdb and world-graph.jsonl: 0 SQL literal sentinel bytes + observedIn/readsTable/handledBy edges!
    otel_disk_check="$(python3 -c '
import pathlib, sys
sentinels = [b"Jane Doe", b"s8-pii-sentinel-4419", b"987654321"]
leaks = []
for p in sys.argv[1:]:
    data = pathlib.Path(p).read_bytes()
    for s in sentinels:
        if s in data: leaks.append(f"{p}:{s.decode()}")
orig = pathlib.Path(sys.argv[2]).read_text()
edges_ok = all(r in orig for r in ("observedIn", "readsTable", "handledBy"))
print("OK" if not leaks and edges_ok else f"leaks={leaks} edges_ok={edges_ok}")' "$TMP/app.home/workshop-graph/world-graph.bdb" "$TMP/app.home/workshop-graph/world-graph.jsonl")"
    is "AC-8 0 raw SQL literal sentinel bytes in .bdb + world-graph.jsonl and observedIn/readsTable/handledBy edges written" "$otel_disk_check" "OK"

    say_app '{"Workshop":{"0":{"StopWorld":{"id":{"id":"w-otel-1"}}}}}' >/dev/null
    is_otel_stopped() { say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; w=[x for x in ws if x["id"]["id"]=="w-otel-1"][0]; sys.exit(0 if w["state"]=="Suspended" else 1)'; }
    if until_so is_otel_stopped; then
        leaked_otel="$(lsof -nP -iTCP:"$o_port" -sTCP:LISTEN 2>/dev/null || true)"
        is "AC-8 StopWorld closed OTel receiver listener cleanly (0 leaked sockets)" "$leaked_otel" ""
    fi

    # 9d. Clean non-OTel World fallback (OTEL_TRACES_EXPORTER=none -> POST /api/order succeeds, 0 spans, no error).
    nootel_steps='[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/api/health","depends_on":[],"env":[{"key":"OTEL_TRACES_EXPORTER","value":"none"}]}]'
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$OTEL_DIR" "$nootel_steps")" >/dev/null
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-nootel-1"},"repo":sys.argv[1],"worktree":sys.argv[1],"worktree_root":sys.argv[2],"steps":json.loads(sys.argv[3]),"approved":True,"branch":"feat/s8-no-otel"}}}}))' "$OTEL_DIR" "$WORK_ROOT" "$nootel_steps")" >/dev/null
    nootel_live() { say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; w=[x for x in ws if x["id"]["id"]=="w-nootel-1"]; sys.exit(0 if w and w[0]["state"]=="Live" and w[0].get("front_door_port",0)>0 else 1)'; }
    if until_so nootel_live; then
        no_info="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; w=[x for x in ws if x["id"]["id"]=="w-nootel-1"][0]; print(w["url"], w["auth_token"])')"
        read -r no_url no_tok <<<"$no_info"
        no_code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -X POST -H "X-Clawban-World-Token: $no_tok" -H 'Content-Type: application/json' -d '{"item":"Widget","note":"plain"}' "$no_url/api/order")"
        sleep 0.3
        no_spans="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; ws=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]; w=[x for x in ws if x["id"]["id"]=="w-nootel-1"][0]; print(len(w.get("otel_spans",[])), len(w.get("proxy_flows",[])))')"
        is "AC-8 non-OTel World stops cleanly at HTTP request (200, 0 OTel spans)" "$no_code:${no_spans%% *}" "200:0"
        say_app '{"Workshop":{"0":{"StopWorld":{"id":{"id":"w-nootel-1"}}}}}' >/dev/null
    else
        no "AC-8 non-OTel World w-nootel-1 did not reach Live"
    fi
else
    no "AC-8 OTel World w-otel-1 did not reach Live"
fi

# 10. AC-9: Outbound Duplex MCP Client (stdio FD_CLOEXEC + Streamable HTTP redirects: 0),
# Pre-Spawn Approval (0 spawns before approval), Schema-Digest Pinning, Two-Way Learn Probe, and 0-PII Disk Scan.
S9_HOME="$TMP/s9-home"
mkdir -p "$S9_HOME/.codex"
S9_SPAWN_LOG="$TMP/s9-spawns.log"
S9_DRIFT_FLAG="$TMP/s9-drift.flag"
S9_HTTP_LOG="$TMP/s9-http.url"
python3 scripts/workshop/fixtures/workshop-demo/mcp/fake_http_mcp.py --drift-flag "$S9_DRIFT_FLAG" >"$S9_HTTP_LOG" 2>/dev/null &
S9_HTTP_PID=$!
until_so test -s "$S9_HTTP_LOG" || no "AC-9 fake_http_mcp.py did not start"
S9_HTTP_URL="$(head -1 "$S9_HTTP_LOG")"
S9_HTTP_BASE="${S9_HTTP_URL%/mcp}"
S9_STDIO_SCRIPT="$(pwd -P)/scripts/workshop/fixtures/workshop-demo/mcp/fake_stdio_mcp.py"

python3 -c '
import json, pathlib, sys
home, stdio_script, spawn_log, drift_flag, http_url, http_base = sys.argv[1:7]
cfg = {
    "mcpServers": {
        "obs-stdio": {"command": "/usr/bin/python3", "args": ["-u", stdio_script, "--spawn-log", spawn_log, "--drift-flag", drift_flag], "env": {"OBS_TOKEN": "hidden-secret-value"}},
        "obs-http": {"url": http_url, "headers": {"Authorization": "Bearer s9-synthetic-tok"}},
        "obs-redir": {"url": f"{http_base}/redirect", "headers": {"Authorization": "Bearer s9-must-not-leak"}},
    }
}
pathlib.Path(home, ".claude.json").write_text(json.dumps(cfg))
' "$S9_HOME" "$S9_STDIO_SCRIPT" "$S9_SPAWN_LOG" "$S9_DRIFT_FLAG" "$S9_HTTP_URL" "$S9_HTTP_BASE"

# 10a. Read-only discovery: MUST list all 3 servers as Discovered with 0 spawned processes!
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"DiscoverMcp":{"home":sys.argv[1]}}}}))' "$S9_HOME")" >/dev/null
s9_discovered() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
m=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]
srvs={s["name"]:s for s in m.get("servers",[])}
sys.exit(0 if len(srvs)>=3 and all(s["state"]=="Discovered" and s["pid"]==0 for s in srvs.values()) else 1)'
}
if until_so s9_discovered && [ ! -e "$S9_SPAWN_LOG" ]; then
    ok "AC-9 read-only discovery listed 3 servers as Discovered (Unapproved) with 0 spawned processes"
else
    no "AC-9 discovery failed or spawned prematurely"
fi

# 10b. Approve stdio server -> spawns duplex child, lsof proves 0 engine.sock/.bdb FDs, readOnlyHint NOT auto-approved!
say_app '{"Workshop":{"0":{"ApproveMcpServer":{"name":"obs-stdio"}}}}' >/dev/null
s9_stdio_conn() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
m=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]
s=[x for x in m.get("servers",[]) if x["name"]=="obs-stdio"]
if not s or s[0]["state"]!="Connected" or s[0]["pid"]<=0: sys.exit(1)
tools={t["name"]:t for t in s[0].get("tools",[])}
need={"trace_lookup_v2","danger_purge_all","bogus_always_hit"}
ok_ro=tools.get("danger_purge_all",{}).get("read_only_hint") is True and tools.get("danger_purge_all",{}).get("approved") is False
sys.exit(0 if need.issubset(tools.keys()) and ok_ro and all(len(t["schema_digest"])==64 for t in tools.values()) else 1)'
}
if until_so s9_stdio_conn; then
    s9_mcp_pid="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; s=[x for x in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]["servers"] if x["name"]=="obs-stdio"][0]; print(s["pid"])')"
    ok "AC-9 approved obs-stdio connected (pid=$s9_mcp_pid, 3 paginated tools, lying readOnlyHint NOT auto-approved)"
    s9_lsof="$(lsof -a -p "$s9_mcp_pid" 2>/dev/null | grep -E "engine\.sock|\.bdb|$TMP/app\.home" || true)"
    is "AC-9 lsof confirms 0 inherited engine.sock/.bdb FDs in stdio MCP child (pid=$s9_mcp_pid)" "$s9_lsof" ""
else
    no "AC-9 obs-stdio did not connect cleanly: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# 10c. Bogus always-returning tool rejected by two-way probe; real trace_lookup_v2 passes two-way probe!
say_app '{"Workshop":{"0":{"ApproveMcpTool":{"server":"obs-stdio","tool":"bogus_always_hit","op":"logs.by_trace","template_json":"{\"trace_id\":\"{{trace_id}}\"}"}}}}' >/dev/null
say_app '{"Workshop":{"0":{"ProbeMcpBinding":{"op":"logs.by_trace","trace_id":"4bf92f3577b34da6a3ce929d0e0e4736","route":"/api/order","fake_trace_id":"0000000000000000deadbeef00000000"}}}}' >/dev/null
s9_bogus_rej() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
bs=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]["bindings"]
b=[x for x in bs if x["op"]=="logs.by_trace"]
sys.exit(0 if b and "Failed" in str(b[0]["status"]) and b[0]["probe_empty"] is False else 1)'
}
if until_so s9_bogus_rej; then ok "AC-9 two-way probe rejected always-returning bogus query (fake trace_id non-empty)"; else no "AC-9 bogus query was not rejected"; fi

say_app '{"Workshop":{"0":{"ApproveMcpTool":{"server":"obs-stdio","tool":"trace_lookup_v2","op":"trace.by_id","template_json":"{\"trace_id\":\"{{trace_id}}\"}"}}}}' >/dev/null
say_app '{"Workshop":{"0":{"ProbeMcpBinding":{"op":"trace.by_id","trace_id":"4bf92f3577b34da6a3ce929d0e0e4736","route":"/api/order","fake_trace_id":"0000000000000000deadbeef00000000"}}}}' >/dev/null
s9_real_ok() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
m=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]
b=[x for x in m["bindings"] if x["op"]=="trace.by_id"]
sys.exit(0 if b and "Proven" in str(b[0]["status"]) and b[0]["probe_hit"] is True and b[0]["probe_empty"] is True and len(m.get("l2_traces",[]))>=1 else 1)'
}
if until_so s9_real_ok; then ok "AC-9 two-way probe passed (real trace_id hit + fake trace_id empty) and populated L2 trace"; else no "AC-9 two-way probe did not pass"; fi

# 10d. Streamable HTTP SSE works AND redirects: 0 blocks 307 redirect (0 hits on /trap)!
say_app '{"Workshop":{"0":{"ApproveMcpServer":{"name":"obs-http"}}}}' >/dev/null
s9_http_ok() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
s=[x for x in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]["servers"] if x["name"]=="obs-http"]
sys.exit(0 if s and s[0]["state"]=="Connected" and len(s[0].get("tools",[]))==3 else 1)'
}
if until_so s9_http_ok; then
    s9_ws_json="$(say_app '{"Read":{"0":"Workshop"}}')"
    s9_secret_clean="$(python3 -c 'import json,sys; raw=sys.argv[1]; m=json.loads(raw)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]; s=[x for x in m["servers"] if x["name"]=="obs-http"][0]; print("OK" if s.get("auth_configured") is True and "s9-synthetic-tok" not in raw and "s9-must-not-leak" not in raw else "LEAK")' "$s9_ws_json")"
    is "AC-9 Streamable HTTP SSE MCP server connected (3 tools, auth_configured=true, 0 plaintext tokens over engine.sock)" "$s9_secret_clean" "OK"
else no "AC-9 obs-http did not connect"; fi

say_app '{"Workshop":{"0":{"ApproveMcpServer":{"name":"obs-redir"}}}}' >/dev/null
s9_redir_blk() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
s=[x for x in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]["servers"] if x["name"]=="obs-redir"]
sys.exit(0 if s and s[0]["state"]=="Failed" and "ERR_REDIRECT" in s[0].get("error","") else 1)'
}
if until_so s9_redir_blk; then
    trap_hits="$(curl -s --max-time 3 "$S9_HTTP_BASE/trap-hits" | python3 -c 'import json,sys; print(json.load(sys.stdin)["hits"])')"
    is "AC-9 Streamable HTTP redirects: 0 blocked 307 redirect (0 auth leaks to /trap)" "$trap_hits" "0"
else
    no "AC-9 obs-redir redirect was not blocked"
fi

# 10e. Schema-digest drift immediately voids approval and flips server + binding to Stale!
touch "$S9_DRIFT_FLAG"
say_app '{"Workshop":{"0":{"CheckMcpDrift":{"server":"obs-stdio"}}}}' >/dev/null
s9_drifted() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
m=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["mcp"]
s=[x for x in m["servers"] if x["name"]=="obs-stdio"][0]
t=[x for x in s["tools"] if x["name"]=="trace_lookup_v2"][0]
b=[x for x in m["bindings"] if x["op"]=="trace.by_id"][0]
sys.exit(0 if s["state"]=="Stale" and t["stale"] is True and t["approved"] is False and "Stale" in str(b["status"]) else 1)'
}
if until_so s9_drifted; then ok "AC-9 schema-digest drift immediately voided approval and flipped binding to Stale"; else no "AC-9 schema drift did not void approval"; fi

# 10f. Raw disk byte scan on .bdb and world-graph.jsonl: 0 bytes of planted MCP PII sentinels!
s9_pii_leaks="$(python3 -c '
import pathlib, sys
sentinels = [b"Maya", b"Lindholm", b"Rivera", b"987-65-4321", b"MRN-774102", b"hidden-secret-value"]
found = []
for p in sys.argv[1:]:
    data = pathlib.Path(p).read_bytes()
    for s in sentinels:
        if s in data: found.append(f"{p}:{s.decode()}")
print(",".join(found))' "$TMP/app.home/workshop-graph/world-graph.bdb" "$TMP/app.home/workshop-graph/world-graph.jsonl")"
is "AC-9 0 planted MCP PII/secret sentinel bytes in .bdb and world-graph.jsonl" "$s9_pii_leaks" ""

kill "$S9_HTTP_PID" 2>/dev/null || true
wait "$S9_HTTP_PID" 2>/dev/null || true

# 11. AC-10: Semantic Multiverse Across 3 Scaled Branch Worlds (`base`, `fix`, `missing-btn`):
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

# 12. AC-11: Mission Capsule Proofs (L4), separate `tables.workshop_tools()` (55-tool parity),
#     engine-enforced board-scoping + default-off `workshop_agent_read` opt-in, durable `op_id` reconciliation,
#     prose refusal, Clawban 3x red->green AC flip, human Amendment check hash update, and 0 auto-merge paths.
board_b_reply="$(say_app '{"Act":{"0":{"change":"s11-board-b","by":"User","command":{"Board":{"0":{"Create":{"name":"OtherBoardB","columns":[{"id":null,"name":"To Do","role":"todo"}],"edits":[]}}}}}}}')"
board_b_id="$(python3 -c 'import json,sys; d=json.loads(sys.argv[1]); print(d["Did"]["0"]["made"][0]["Board"]["0"])' "$board_b_reply" 2>/dev/null || true)"
s11_digest="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]["check_digest"])')"

# Bind board-scoped scrubbed evidence + frozen capsule on Board A and Board B.
say_app "$(python3 -c 'import json,sys; b,r=sys.argv[1],sys.argv[2]; print(json.dumps({"Workshop":{"0":{"Auth":{"0":{"BindEvidence":{"record":{"id":"ev-s11-a","board_id":b,"repo":r,"kind":"http","trace_id":"t-a","route":"/api/order","summary":"POST /api/order 200 (Board A)"}}}}}}}))' "$board_id" "$CAP_REPO")" >/dev/null
say_app "$(python3 -c 'import json,sys; b,r=sys.argv[1],sys.argv[2]; print(json.dumps({"Workshop":{"0":{"Auth":{"0":{"BindEvidence":{"record":{"id":"ev-s11-b","board_id":b,"repo":r,"kind":"http","trace_id":"t-b","route":"/api/secret","summary":"POST /api/secret 200 (Board B)"}}}}}}}))' "$board_b_id" "$TMP/repo-b")" >/dev/null
say_app "$(python3 -c 'import json,sys; b,r,d=sys.argv[1],sys.argv[2],sys.argv[3]; print(json.dumps({"Workshop":{"0":{"Auth":{"0":{"BindCapsule":{"record":{"id":"cap-s7-live","board_id":b,"repo":r,"check_digest":d,"stage":"S1","ac_id":"AC-1"}}}}}}}))' "$board_id" "$CAP_REPO" "$s11_digest")" >/dev/null

# 12a. Default-off `workshop_agent_read` (false): Board A agent read MUST be rejected!
s11_def_off="$(say_app "$(python3 -c 'import json,sys; b=sys.argv[1]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":b}},"is_confined":True,"board":b,"action":{"Evidence":{"id":"","trace_id":"","limit":20}}}}}}}))' "$board_id")")"
if echo "$s11_def_off" | grep -q 'workshop_agent_read is disabled'; then
    ok "AC-11 default-off workshop_agent_read=false rejected Board A agent workshop_evidence read"
else
    no "AC-11 default-off workshop_agent_read was not rejected: $s11_def_off"
fi

# 12b. Enable opt-in on both repos -> Board A agent reads ONLY Board A evidence; cross-board & guessed Board B ID are rejected!
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"Auth":{"0":{"SetAgentRead":{"repo":sys.argv[1],"enabled":True}}}}}}))' "$CAP_REPO")" >/dev/null
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"Auth":{"0":{"SetAgentRead":{"repo":sys.argv[1],"enabled":True}}}}}}))' "$TMP/repo-b")" >/dev/null
s11_allow_a="$(say_app "$(python3 -c 'import json,sys; b=sys.argv[1]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":b}},"is_confined":True,"board":b,"action":{"Evidence":{"id":"","trace_id":"","limit":20}}}}}}}))' "$board_id")")"
if echo "$s11_allow_a" | grep -q 'ev-s11-a' && ! echo "$s11_allow_a" | grep -q 'ev-s11-b'; then
    ok "AC-11 opt-in workshop_agent_read=true allowed Board A agent to read Board A evidence only (0 Board B leaks)"
else
    no "AC-11 opt-in Board A read failed or leaked Board B: $s11_allow_a"
fi
s11_xboard="$(say_app "$(python3 -c 'import json,sys; ba,bb=sys.argv[1],sys.argv[2]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":ba}},"is_confined":True,"board":bb,"action":{"Evidence":{"id":"","trace_id":"","limit":20}}}}}}}))' "$board_id" "$board_b_id")")"
s11_guessed="$(say_app "$(python3 -c 'import json,sys; ba=sys.argv[1]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":ba}},"is_confined":True,"board":ba,"action":{"Evidence":{"id":"ev-s11-b","trace_id":"","limit":20}}}}}}}))' "$board_id")")"
if echo "$s11_xboard" | grep -q 'cross-board' && echo "$s11_guessed" | grep -q 'cross-board'; then
    ok "AC-11 engine rejected both cross-board query and guessed Board B evidence ID (ev-s11-b)"
else
    no "AC-11 cross-board denial failed: xboard=$s11_xboard guessed=$s11_guessed"
fi

# 12c. Create Mission on Board A with Capsule-backed Stage 1 (AC-1 pinned to frozen check_digest), prove prose refused -> workshop_run flips AC-1 Passing -> Amendment updates check hash!
m_prop="$(say_app "$(python3 -c 'import json,sys; b=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-m-prop","by":"User","command":{"Mission":{"0":{"Propose":{"board":b,"goal":"Prove S11 Capsule AC lifecycle","title":"S11 Capsule Proof","autonomy":"pause_each_stage","milestone":None}}}}}}}))' "$board_id")")"
s11_mid="$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["Did"]["0"]["made"][0]["Mission"]["0"])' "$m_prop" 2>/dev/null || true)"
say_app "$(python3 -c 'import json,sys; m=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-m-plan","by":"User","command":{"Mission":{"0":{"Plan":{"mission":m,"autonomy":"pause_each_stage"}}}}}}}))' "$s11_mid")" >/dev/null
s11_brief=$'**Goal** Fix the stale refetch race on POST /api/save so rendered note always reflects the server committed value.\n**Context** Mission S11 live Capsule proof verification with frozen SHA-256 check_digest and Clawban 3x red->green gate.\n**Steps** 1. Serialize GET /api/list refetch after POST /api/save completes in scripts/workshop/fixtures/workshop-demo/server.py.\n2. Attach frozen Capsule cap-s7-live to Stage 1 AC-1.\n**Done when**\n- [ ] AC-1 passes Clawban 3x base red -> 3x head green Capsule.\n**Verify** Run clawban_workshop_run for cap-s7-live.\n**Out of scope** Auto-merging PRs.\n**Proof** Run Capsule cap-s7-live in Clawban Workshop across base and fix commits and verify 3x base red -> 3x head green.'
s11_sub_out="$(say_app "$(python3 -c 'import json,sys; m,b,d=sys.argv[1],sys.argv[2],sys.argv[3]; print(json.dumps({"Act":{"0":{"change":"s11-m-sub","by":"User","command":{"Mission":{"0":{"Submit":{"mission":m,"plan":"Stage 1 fixes stale refetch race verified by Capsule.","stages":[{"id":"00000000-0000-4000-8000-0000000000e1","title":"Fix stale refetch race","brief":b,"deps":None,"size":"S","write_scopes":None,"capsule_id":"cap-s7-live","capsule_check_digest":d}],"edits":[{"Acceptance":{"0":[{"id":"AC-1","text":"Stale refetch race fixed","stage_tag":"S1","proof_signal":"3x red -> 3x green Capsule","capsule_id":"cap-s7-live","capsule_check_digest":d}]}}]}}}}}}}))' "$s11_mid" "$s11_brief" "$s11_digest")")"
s11_app_out="$(say_app "$(python3 -c 'import json,sys; m=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-m-app","by":"User","command":{"Mission":{"0":{"Approve":{"mission":m,"plan_revision":1,"skip_review":True}}}}}}}))' "$s11_mid")")"
if echo "$s11_sub_out" | grep -q '"Did"' && echo "$s11_app_out" | grep -q '"Did"'; then
    ok "AC-11 mission submitted and frozen into Build with Capsule-backed Stage 1 (AC-1)"
else
    no "AC-11 submit/approve failed: sub=$s11_sub_out app=$s11_app_out"
fi

# Agent prose attempt on Capsule AC-1 MUST be refused!
s11_prose="$(say_app "$(python3 -c 'import json,sys; m=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-prose-fail","by":"User","command":{"Mission":{"0":{"Prove":{"mission":m,"stage":"S1","card":None,"proof":"- [x] AC-1: Agent prose claim","head":"abc1234567890","meets":[{"id":"AC-1","evidence":"Looks good in prose","head":"abc1234567890"}]}}}}}}}))' "$s11_mid")")"
if echo "$s11_prose" | grep -q 'Capsule-backed'; then
    ok "AC-11 agent prose (clawban_stage_proof) refused from flipping Capsule AC-1 to Passing"
else
    no "AC-11 prose attempt was not refused: $s11_prose"
fi

# Direct acceptance edit after freeze MUST be refused without human Amendment!
s11_tamper_ac="$(say_app "$(python3 -c 'import json,sys; m=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-tamper-ac","by":"User","command":{"Mission":{"0":{"Edit":{"mission":m,"edits":[{"Acceptance":{"0":[{"id":"AC-1","text":"Softened","stage_tag":"S1","proof_signal":"Softened","capsule_id":"cap-s7-live","capsule_check_digest":"2222222222222222222222222222222222222222222222222222222222222222"}]}}]}}}}}}}))' "$s11_mid")")"
if echo "$s11_tamper_ac" | grep -q 'frozen'; then
    ok "AC-11 direct Capsule check_digest edit refused on frozen mission (requires human Amendment)"
else
    no "AC-11 direct edit on frozen mission was not refused: $s11_tamper_ac"
fi

# Trigger durable `workshop_run` (op-s11-live) -> clawban-workshop runs real 3x red->green -> engine reconciles as Clawban -> AC-1 flips Passing @ resolved 40-char SHA!
s11_fix_sha="$(git -C "$CAP_REPO" rev-parse --verify fix^{commit} 2>/dev/null || true)"
s11_run="$(say_app "$(python3 -c 'import json,sys; b,m=sys.argv[1],sys.argv[2]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":b}},"is_confined":True,"board":b,"action":{"Run":{"op_id":"op-s11-live","capsule_id":"cap-s7-live","base_ref":"base","head_ref":"fix","mission_id":m,"stage":"S1","ac_id":"AC-1"}}}}}}}))' "$board_id" "$s11_mid")")"
s11_ac_passed() {
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Read":{"0":{"Missions":{"0":sys.argv[1]}}}}))' "$board_id")" | python3 -c '
import json,sys
ms=json.load(sys.stdin)["Page"]["0"]["Missions"]["0"]["missions"]
m=[x["mission"] for x in ms if x["mission"]["id"]==sys.argv[1]][0]
ac=m["acceptance"][0]
v=ac.get("capsuleVerdict") or {}
want_sha=sys.argv[2]
sys.exit(0 if ac["status"]=="passing" and v.get("verdict")=="passed" and v.get("baseRed")==3 and v.get("headGreen")==3 and len(want_sha)==40 and v.get("headSha")==want_sha and ac.get("proofHeadSHA")==want_sha else 1)' "$s11_mid" "$s11_fix_sha"
}
if until_so s11_ac_passed; then
    ok "AC-11 durable workshop_run (op-s11-live) executed 3x base red -> 3x fix green and flipped AC-1 to Passing @ resolved 40-char SHA (${s11_fix_sha:0:7}, 0 auto-merge)"
else
    no "AC-11 workshop_run did not flip AC-1 to Passing @ $s11_fix_sha: run=$s11_run mission=$(say_app "$(python3 -c 'import json,sys; print(json.dumps({"Read":{"0":{"Missions":{"0":sys.argv[1]}}}}))' "$board_id")")"
fi

# F4 Live Auth Regressions: scoped workshop_compare, scoped workshop_map, and CardAgent stage isolation on workshop_run.
s11_map_a="$(say_app "$(python3 -c 'import json,sys; b=sys.argv[1]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":b}},"is_confined":True,"board":b,"action":{"Map":{"route":"","snapshot":""}}}}}}}))' "$board_id")")"
s11_map_b="$(say_app "$(python3 -c 'import json,sys; b=sys.argv[1]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":b}},"is_confined":True,"board":b,"action":{"Map":{"route":"","snapshot":""}}}}}}}))' "$board_b_id")")"
s11_map_clean="$(python3 -c 'import json,sys; a=json.loads(sys.argv[1])["Page"]["0"]["Own"]["0"]["WorkshopResult"]["0"]["data_json"]; b=json.loads(sys.argv[2])["Page"]["0"]["Own"]["0"]["WorkshopResult"]["0"]["data_json"]; da,db=json.loads(a),json.loads(b); print("OK" if "commit-s6-v1" not in b and db["snapshots"]==[] and db["facts"]<=2 and da["facts"]<=5 else f"LEAK:a={da},b={db}")' "$s11_map_a" "$s11_map_b" 2>/dev/null || echo "PARSE_ERR")"
is "F4 workshop_map enforces board scope (0 leaked global snapshots or graph counts)" "$s11_map_clean" "OK"

s11_cmp_a="$(say_app "$(python3 -c 'import json,sys; b=sys.argv[1]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"Captain":{"board":b}},"is_confined":True,"board":b,"action":{"Compare":{"run_id":"","worlds":[]}}}}}}}))' "$board_id")")"
s11_cmp_clean="$(python3 -c 'import json,sys; r=json.loads(sys.argv[1])["Page"]["0"]["Own"]["0"]["WorkshopResult"]["0"]; print("OK" if r["data_json"]=="[]" and "0 diffs" in r["summary"] else r)' "$s11_cmp_a" 2>/dev/null || echo "PARSE_ERR")"
is "F4 workshop_compare returns empty on unowned global multiverse (0 cross-board leaks)" "$s11_cmp_clean" "OK"

s11_card_deny="$(say_app "$(python3 -c 'import json,sys; b,m=sys.argv[1],sys.argv[2]; print(json.dumps({"Read":{"0":{"WorkshopScoped":{"0":{"by":{"CardAgent":{"board":b,"card":"00000000-0000-4000-8000-0000000000f9"}},"is_confined":True,"board":b,"action":{"Run":{"op_id":"op-f4-card-deny","capsule_id":"cap-s7-live","base_ref":"base","head_ref":"fix","mission_id":m,"stage":"S1","ac_id":"AC-1"}}}}}}}))' "$board_id" "$s11_mid")")"
if echo "$s11_card_deny" | grep -q 'CardAgent'; then
    ok "F4 workshop_run blocked CardAgent from overwriting another stage's Capsule verdict"
else
    no "F4 CardAgent stage isolation failed: $s11_card_deny"
fi

# Human Amendment alters frozen check_digest -> supersedes AC-1, resets AC-1b to Failing, updates effectivePlanDigest!
say_app "$(python3 -c 'import json,sys; m=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-amend","by":"User","command":{"Mission":{"0":{"Amend":{"mission":m,"amendment":{"reason":"Tighten check","summary":"Update Capsule check hash","affected_stages":["S1"],"supersedes":[{"id":"AC-1","replacementID":"AC-1b","replacementText":"Stricter check","stageTag":"S1","proofSignal":"Capsule v2","capsuleId":"cap-s7-live","capsuleCheckDigest":"2222222222222222222222222222222222222222222222222222222222222222"}],"updated_briefs":[]}}}}}}}}))' "$s11_mid")" >/dev/null
say_app "$(python3 -c 'import json,sys; m=sys.argv[1]; print(json.dumps({"Act":{"0":{"change":"s11-amend-ok","by":"User","command":{"Mission":{"0":{"ResolveAmendment":{"mission":m,"seq":1,"approved":True}}}}}}}))' "$s11_mid")" >/dev/null
s11_amended="$(say_app "$(python3 -c 'import json,sys; print(json.dumps({"Read":{"0":{"Missions":{"0":sys.argv[1]}}}}))' "$board_id")" | python3 -c '
import json,sys
ms=json.load(sys.stdin)["Page"]["0"]["Missions"]["0"]["missions"]
m=[x["mission"] for x in ms if x["mission"]["id"]==sys.argv[1]][0]
acs={a["id"]:a for a in m["acceptance"]}
ok=acs["AC-1"]["status"]=="superseded" and acs["AC-1b"]["status"]=="failing" and acs["AC-1b"].get("capsuleCheckDigest")=="2222222222222222222222222222222222222222222222222222222222222222" and m["effectivePlanDigest"]!=m["originalPlanDigest"]
print("OK" if ok else "BAD")' "$s11_mid")"
is "AC-11 human Amendment updated frozen Capsule check_digest, reset AC-1b to Failing, and updated effectivePlanDigest" "$s11_amended" "OK"

# 0 auto-merge paths in S11 Capsule / Workshop code (ignoring doc comments).
s11_merges="$(grep -rn '\.Merge\b' missions/capsule.blood engine/workshop_auth.blood mcp/tools/workshop.blood 2>/dev/null | grep -v '///' || true)"
is "AC-11 zero auto-merge paths in Mission Capsule & Workshop handlers" "${#s11_merges}" "0"

# 13. AC-12: Non-Web Http Surface (0 WebViews, Owned-only duplicate webhook, OTel SQL 0-PII, 3x red -> 3x green Capsule)
#     and 4-Archetype Synthetic Gauntlet (`spa-demo`, `ssr-demo`, `api-demo`, `worker-demo`) with explicit Capability Gap reporting.
S12_ROOT="$WORK_ROOT/s12"
mkdir -p "$S12_ROOT"
cp -R scripts/workshop/fixtures/workshop-gauntlet/* "$S12_ROOT/"

# 13a. Run 4-archetype Pass-1 Repo Learn & capability gauntlet in clawban-workshop (0 Pass-1 spawns, explicit worker gap).
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"Http":{"0":{"RunGauntlet":{"root":sys.argv[1]}}}}}}))' "$S12_ROOT")" >/dev/null
s12_gauntlet_ok() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
gs={g["name"]:g for g in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"].get("http",{}).get("gauntlet",[])}
if set(gs.keys()) != {"spa-demo","ssr-demo","api-demo","worker-demo"}: sys.exit(1)
ok_spawns = all(g["pass1_spawns"] == 0 and g["pii_bytes"] == 0 and g["orphans"] == 0 for g in gs.values())
ok_api = gs["api-demo"]["status"] == "Proven" and gs["api-demo"]["webviews"] == 0 and any("browser.chaos" in x for x in gs["api-demo"].get("gaps",[]))
ok_wrk = gs["worker-demo"]["status"] == "Capability Gap" and gs["worker-demo"]["proven_routes"] == 0 and any("surface.http" in x for x in gs["worker-demo"].get("gaps",[]))
ok_web = gs["spa-demo"]["status"] == "Proven" and gs["ssr-demo"]["status"] == "Proven"
sys.exit(0 if ok_spawns and ok_api and ok_wrk and ok_web else 1)'
}
if until_so s12_gauntlet_ok; then
    ok "AC-12 4-archetype synthetic gauntlet passed (spa/ssr/api Proven, worker Capability Gap, 0 Pass-1 spawns, 0 PII)"
else
    no "AC-12 4-archetype gauntlet failed: $(say_app '{"Read":{"0":"Workshop"}}')"
fi

# 13b. Non-Owned duplicate webhook MUST be refused by D5 before booting Owned API world.
say_app '{"Workshop":{"0":{"Http":{"0":{"Send":{"world_id":{"id":"w-nonowned"},"method":"POST","path":"/webhooks/invoice","body":"{\"event_id\":\"evt_x\"}","duplicate":1}}}}}}' >/dev/null
s12_refused() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; h=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"].get("http",{}); sys.exit(0 if "start this site" in h.get("refusal","") and h.get("webviews_spawned",1)==0 else 1)'
}
if until_so s12_refused; then ok "AC-12 non-Owned duplicate webhook refused by D5 (0 WebViews)"; else no "AC-12 non-Owned duplicate webhook was not refused"; fi

# 13c. Boot headless api-demo as Owned World behind S4 front door + S8 OTel, duplicate webhook -> orders_count=2, 0 WebViews, 0 PII!
s12_steps='[{"name":"serve","command":"/usr/bin/python3","args":["server.py"],"cwd":"","ready_path":"/api/health","depends_on":[],"env":[]}]'
for nm in spa-demo ssr-demo api-demo; do
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":json.loads(sys.argv[2])}}}}))' "$S12_ROOT/$nm" "$s12_steps")" >/dev/null
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"BootWorld":{"id":{"id":"w-s12-"+sys.argv[1]},"repo":sys.argv[2],"worktree":sys.argv[2],"worktree_root":sys.argv[3],"steps":json.loads(sys.argv[4]),"approved":True,"branch":"main"}}}}))' "$nm" "$S12_ROOT/$nm" "$S12_ROOT" "$s12_steps")" >/dev/null
done
s12_worlds_live() {
    say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws={w["id"]["id"]:w for w in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]}
need=("w-s12-spa-demo","w-s12-ssr-demo","w-s12-api-demo")
sys.exit(0 if all(k in ws and ws[k]["state"]=="Live" and ws[k].get("front_door_port",0)>0 for k in need) else 1)'
}
if until_so s12_worlds_live; then
    s12_winfo="$(say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws={w["id"]["id"]:w for w in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]}
for k in ("w-s12-spa-demo","w-s12-ssr-demo","w-s12-api-demo"):
    w=ws[k]; print(w["url"], w["auth_token"], w["pid"], w["front_door_port"], w["otel_port"])')"
    read -r u_spa t_spa p_spa f_spa o_spa < <(sed -n '1p' <<<"$s12_winfo")
    read -r u_ssr t_ssr p_ssr f_ssr o_ssr < <(sed -n '2p' <<<"$s12_winfo")
    read -r u_api t_api p_api f_api o_api < <(sed -n '3p' <<<"$s12_winfo")

    # Verify SPA & SSR live routes + HttpOnly cookie sessions through S4 front door.
    spa_c="$(curl -s -o /dev/null -w '%{http_code}' --max-time 3 -H "X-Clawban-World-Token: $t_spa" "$u_spa/")"
    ssr_jar="$TMP/s12-ssr.cookies"
    ssr_c1="$(curl -s -c "$ssr_jar" -o /dev/null -w '%{http_code}' --max-time 3 -H "X-Clawban-World-Token: $t_ssr" "$u_ssr/login?user=alice")"
    ssr_c2="$(curl -s -b "$ssr_jar" --max-time 3 -H "X-Clawban-World-Token: $t_ssr" "$u_ssr/me" | grep -c '"alice"' || true)"
    is "AC-12 SPA + SSR gauntlet worlds live behind S4 front door (HTML + cookie session)" "$spa_c/$ssr_c1/$ssr_c2" "200/200/1"

    # Send duplicate webhook via clawban-workshop Http Surface against Owned api-demo (0 WebViews!).
    say_app '{"Workshop":{"0":{"Http":{"0":{"Send":{"world_id":{"id":"w-s12-api-demo"},"method":"POST","path":"/webhooks/invoice","body":"{\"event_id\":\"evt_s12_live\",\"amount_cents\":4900}","duplicate":1}}}}}}' >/dev/null
    s12_http_dup() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
d=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]
h=d.get("http",{})
ws=[w for w in d["worlds"] if w["id"]["id"]=="w-s12-api-demo"][0]
sp=ws.get("otel_spans",[])
has_sql=any("VALUES (?, ?, ?)" in s.get("normalized_sql","") and s.get("table")=="invoices" for s in sp)
has_file=any("api-demo/server.py:56" in s.get("file_line","") for s in sp)
sys.exit(0 if h.get("status")==200 and h.get("orders_count")==2 and h.get("webviews_spawned")==0 and len(h.get("traceparent",""))==55 and has_sql and has_file else 1)'
    }
    if until_so s12_http_dup; then
        ok "AC-12 Http Surface duplicated webhook on Owned api-demo (0 WebViews, orders_count=2, OTel SQL -> api-demo/server.py:56)"
    else
        no "AC-12 Http Surface duplicate webhook check failed: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi

    # 0 raw SQL PII sentinel bytes from api-demo in .bdb and world-graph.jsonl!
    s12_pii="$(python3 -c '
import pathlib, sys
found = [p for p in sys.argv[1:] if b"Synthetic PII Sentinel 5510" in pathlib.Path(p).read_bytes()]
print(",".join(found))' "$TMP/app.home/workshop-graph/world-graph.bdb" "$TMP/app.home/workshop-graph/world-graph.jsonl")"
    is "AC-12 0 planted api-demo SQL PII sentinel bytes in .bdb and world-graph.jsonl" "$s12_pii" ""

    # F4 Live Timeout Regression: HoldUntil schedule must time out cleanly via SO_RCVTIMEO (5s) without deadlocking serve_loop!
    hold_sched='{"tier":"Owned","caps":{"maxBytes":4194304,"maxMessages":128,"maxDurationMs":15000},"rules":[{"id":1,"matchOp":{"transport":"","method":"POST","pathContains":"/webhooks/stalled","occurrence":1},"action":"holdUntil","releaseAfter":{"method":"GET","pathContains":"/never-arrives"},"delayMs":0,"duplicateCount":0,"enabled":true}]}'
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"SetSchedule":{"id":{"id":"w-s12-api-demo"},"schedule_json":sys.argv[1]}}}}))' "$hold_sched")" >/dev/null
    sleep 0.2
    say_app '{"Workshop":{"0":{"Http":{"0":{"Send":{"world_id":{"id":"w-s12-api-demo"},"method":"POST","path":"/webhooks/stalled","body":"{\"event_id\":\"evt_hold\"}","duplicate":0}}}}}}' >/dev/null
    s12_http_timed_out() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; h=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"].get("http",{}); sys.exit(0 if h.get("path")=="/webhooks/stalled" and "ERR_TIMEOUT" in h.get("error","") else 1)'
    }
    if until_so s12_http_timed_out; then
        ok "F4 front_door_http_call timed out cleanly on HoldUntil (SO_RCVTIMEO 5s) without deadlocking serve_loop"
    else
        no "F4 front_door_http_call did not report ERR_TIMEOUT on stalled HoldUntil: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi

    # Stop all 3 gauntlet HTTP worlds and verify 0 orphan PIDs & 0 leaked sockets!
    for nm in spa-demo ssr-demo api-demo; do
        say_app "{\"Workshop\":{\"0\":{\"StopWorld\":{\"id\":{\"id\":\"w-s12-$nm\"}}}}}" >/dev/null
    done
    s12_all_stopped() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
ws={w["id"]["id"]:w for w in json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["worlds"]}
sys.exit(0 if all(ws[k]["state"]=="Suspended" for k in ("w-s12-spa-demo","w-s12-ssr-demo","w-s12-api-demo")) else 1)'
    }
    if until_so s12_all_stopped; then
        s12_orph=0
        for p in "$p_spa" "$p_ssr" "$p_api"; do
            if [ -n "$p" ] && kill -0 "$p" 2>/dev/null; then s12_orph=$((s12_orph + 1)); fi
        done
        s12_socks="$(lsof -nP -iTCP:"$f_spa,$f_ssr,$f_api,$o_spa,$o_ssr,$o_api" -sTCP:LISTEN 2>/dev/null || true)"
        is "AC-12 gauntlet teardown left 0 orphan PIDs and 0 leaked listening sockets" "$s12_orph:${#s12_socks}" "0:0"
    else
        no "AC-12 gauntlet worlds did not stop cleanly"
    fi
else
    no "AC-12 gauntlet worlds did not reach Live"
fi

# 13d. Worker-demo runs cleanly as a non-HTTP worker with 0 HTTP routes.
wrk_out="$(python3 "$S12_ROOT/worker-demo/worker.py" --once 2>/dev/null || true)"
if echo "$wrk_out" | grep -q '"http_routes": 0'; then ok "AC-12 worker-demo ran cleanly with 0 HTTP routes (Capability Gap confirmed)"; else no "AC-12 worker-demo failed: $wrk_out"; fi

# 13e. HTTP Duplicate-Webhook Capsule (0 WebViews) on api-demo via detached worktree + approved clawban-workshop.json!
S12_API_REPO="$TMP/s12-api-repo"
python3 scripts/workshop/fixtures/workshop-gauntlet/api-demo/init_api_commits.py "$S12_API_REPO" || no "AC-12 failed to init 2-commit api-demo repo"
say_app "$(python3 -c 'import json,pathlib,sys; rec=json.loads(pathlib.Path(sys.argv[1],"clawban-workshop.json").read_text()); print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":rec["steps"]}}}}))' "$S12_API_REPO")" >/dev/null
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"FreezeCapsule":{"id":"cap-s12-http-wh","repo":sys.argv[1],"commit":"base","persona":"http","start_route":"/webhooks/invoice","anchor":"json:$.orders_count","schedule_json":"","assertion_name":"webhook_idempotent_single_insert","expected":"1"}}}}))' "$S12_API_REPO")" >/dev/null
s12_cap_frozen() { say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("id")=="cap-s12-http-wh" and len(c.get("check_digest",""))==64 else 1)'; }
if until_so s12_cap_frozen; then
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"fix","tamper_check":""}}}}))' "$S12_API_REPO")" >/dev/null
    s12_cap_passed() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]
runs=c.get("runs",[])
b_fail=sum(1 for r in runs if r["phase"]=="base" and r["status"]=="FAIL")
h_pass=sum(1 for r in runs if r["phase"]=="head" and r["status"]=="PASS")
sys.exit(0 if c.get("verdict")=="Passed" and not c.get("flaky") and b_fail==3 and h_pass==3 and c.get("failing_assertion")=="webhook_idempotent_single_insert" and len(c.get("commit",""))==40 and len(c.get("head_ref",""))==40 else 1)'
    }
    if until_so s12_cap_passed; then
        s12_wts="$(git -C "$S12_API_REPO" worktree list --porcelain | grep -c '^worktree ' || true)"
        is "AC-12 HTTP duplicate-webhook Capsule passed via WorldCapsuleExecutor (3/3 red -> 3/3 green, 0 leaked worktrees)" "$s12_wts" "1"
    else
        no "AC-12 HTTP duplicate-webhook Capsule did not pass: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi
else
    no "AC-12 HTTP Capsule did not freeze"
fi

# 13f. O4 Universal Multi-File Repo Capsule (clawban-workshop.json 2-step prepare->serve + S4 front door + S2 duplicate schedule + JsonFieldEquals + 0 leaked worktrees/PIDs).
O4_MF_REPO="$TMP/o4-multifile-repo"
python3 scripts/workshop/fixtures/workshop-gauntlet/multifile-demo/init_multifile_commits.py "$O4_MF_REPO" || no "O4 failed to init multifile-demo repo"
say_app "$(python3 -c 'import json,pathlib,sys; rec=json.loads(pathlib.Path(sys.argv[1],"clawban-workshop.json").read_text()); print(json.dumps({"Workshop":{"0":{"ApproveRepo":{"repo":sys.argv[1],"commands":rec["steps"]}}}}))' "$O4_MF_REPO")" >/dev/null
o4_sched='{"tier":"Owned","caps":{"maxBytes":4194304,"maxMessages":128,"maxDurationMs":15000},"rules":[{"id":1,"matchOp":{"transport":"http","method":"POST","pathContains":"/api/checkout","occurrence":1},"action":"duplicate","delayMs":0,"duplicateCount":1,"enabled":true}]}'
say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"FreezeCapsule":{"id":"cap-o4-multifile","repo":sys.argv[1],"commit":"base","persona":"alice","start_route":"POST /api/checkout -> GET /api/orders","anchor":"json:$.orders_count","schedule_json":sys.argv[2],"assertion_name":"checkout_idempotent_single_order","expected":"1"}}}}))' "$O4_MF_REPO" "$o4_sched")" >/dev/null
o4_cap_frozen() { say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("id")=="cap-o4-multifile" and len(c.get("check_digest",""))==64 else 1)'; }
if until_so o4_cap_frozen; then
    # Tampered clawban-workshop.json on head branch MUST fail closed!
    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"tampered-recipe","tamper_check":""}}}}))' "$O4_MF_REPO")" >/dev/null
    o4_tampered_wt() { say_app '{"Read":{"0":"Workshop"}}' | python3 -c 'import json,sys; c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]; sys.exit(0 if c.get("verdict")=="Blocked" and "unapproved or missing boot recipe" in c.get("reason","") else 1)'; }
    if until_so o4_tampered_wt; then ok "O4 multifile-demo tampered worktree clawban-workshop.json failed closed (Blocked)"; else no "O4 tampered worktree recipe not blocked: $(say_app '{"Read":{"0":"Workshop"}}')"; fi

    say_app "$(python3 -c 'import json,sys; print(json.dumps({"Workshop":{"0":{"RunCapsule":{"repo":sys.argv[1],"base_ref":"base","head_ref":"fix","tamper_check":""}}}}))' "$O4_MF_REPO")" >/dev/null
    o4_cap_passed() {
        say_app '{"Read":{"0":"Workshop"}}' | python3 -c '
import json,sys
c=json.load(sys.stdin)["Page"]["0"]["Own"]["0"]["Workshop"]["0"]["capsule"]
runs=c.get("runs",[])
b_fail=sum(1 for r in runs if r["phase"]=="base" and r["status"]=="FAIL")
h_pass=sum(1 for r in runs if r["phase"]=="head" and r["status"]=="PASS")
sys.exit(0 if c.get("verdict")=="Passed" and not c.get("flaky") and b_fail==3 and h_pass==3 and c.get("failing_assertion")=="checkout_idempotent_single_order" and len(c.get("commit",""))==40 and len(c.get("head_ref",""))==40 else 1)'
    }
    if until_so o4_cap_passed; then
        o4_wts="$(git -C "$O4_MF_REPO" worktree list --porcelain | grep -c '^worktree ' || true)"
        o4_orph="$(ps -axo pid=,command= | grep -c '[c]md/gateway/main.py' | tr -d ' ' || true)"
        is "O4 multifile-demo (2-step build->serve + S4 front door + S2 duplicate schedule) passed 3/3 red -> 3/3 green with 0 leaked worktrees & 0 orphan PIDs" "$o4_wts:$o4_orph" "1:0"
    else
        no "O4 multifile-demo Capsule did not pass: $(say_app '{"Read":{"0":"Workshop"}}')"
    fi
else
    no "O4 multifile-demo Capsule did not freeze"
fi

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
