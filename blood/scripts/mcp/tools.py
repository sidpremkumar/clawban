#!/usr/bin/env python3
"""Every tool of `tables.tools()` through the programs as they ship: a call over HTTP to the MCP server, which asks the engine that started
it. The boards, the panes and their tokens are made up, in a folder in /tmp, and the trial engine has nothing outside. `check.sh` built the
programs. Only what was started here is ended here."""
import collections, hashlib, http.client, json, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/store"))
from state import boards
SAMPLES = ROOT / "tables/samples"
AT = "2026-03-01T09:00:00Z"
# As the table has them now. How they differ from the recorded ones on purpose, tables/tools_tests.blood says.
TOOLS = json.loads((ROOT / "tables/generated/tools.json").read_text())["tools"]
ROLES = json.loads((SAMPLES / "roles.json").read_text())


def uid(n):
    return f"00000000-0000-4000-8000-{n:012X}"


GARDEN, HOUSE, SHED, MISSION, ROSES, TULIPS, ROOF, ATTIC, PRIVATE = map(uid, (0xB1, 0xB2, 0xB3, 0xA1, 0xD1, 0xD2, 0xD3, 0xD4, 0xD5))
# What an agent on a card waits for, which is also its thread's name in the trial engine.
WAITING = ["asks", "approval", "secret", "link"]
# Who sits in which pane, and what their token may do.
PANES = {"captain": "mate", "mate": "mate", "minion": "minion", "card": "card"}


def pane(who):
    return {"agentID": f"cb_{who}", "blockID": f"block-{who}", "cli": "claude", "sessionID": f"session-{who}", "windowID": "window-1", "worktreeKind": "none"}


def seat(who):
    return {"rex": pane(who), "runtime": "rex", "startedAt": AT, "threadID": f"rex-{who}"}


def board(n, id, name, **more):
    columns = [{"hidden": False, "id": uid(n * 16 + i), "name": word, "role": role} for i, (word, role) in enumerate([("Todo", "todo"), ("Doing", "inProgress"), ("Done", "done")])]
    return {"columns": columns, "createdAt": AT, "id": id, "name": name, "sortOrder": n, "symbol": "leaf", **more}


def card(n, id, on, title, **more):
    return {"boardID": on, "columnID": uid(n * 16), "createdAt": AT, "id": id, "sortOrder": 1, "title": title, "updatedAt": AT, **more}


def waiting(thread):
    return {"runtime": "t3", "startedAt": AT, "threadID": thread, "status": "waiting"}


def workspace():
    page = {"id": "plan", "title": "Plan", "updatedAt": AT, "version": 1}
    wish = {"createdAt": AT, "detail": "Red or white?", "id": "wish-1", "kind": "decision", "summary": "Which roses"}
    mission = {"goal": "Plant", "id": MISSION, "mate": seat("mate"), "phase": "build", "title": "Spring"}
    agent = {"rex": pane("card"), "runtime": "rex", "startedAt": AT, "threadID": "rex-card", "status": "running"}
    waits = [card(1, uid(0xE0 + i), GARDEN, f"Waits for {kind}", agent=waiting(kind)) for i, kind in enumerate(WAITING)]
    # One has an agent on another board, and one is handled by the user.
    others = [card(2, ATTIC, HOUSE, "Attic", agent=waiting("attic")), card(1, PRIVATE, GARDEN, "Private", agent=waiting("private"), handsOff=True)]
    return {
        "schema": 3, "minor": 0, "missions": {GARDEN: [mission]},
        "boards": [board(1, GARDEN, "Garden", captain=seat("captain"), minion=seat("minion"), inbox=[wish], localCanvases=[page], liveMissionID=MISSION), board(2, HOUSE, "House"), board(3, SHED, "Shed")],
        "cards": [card(1, ROSES, GARDEN, "Roses", agent=agent), card(1, TULIPS, GARDEN, "Tulips"), card(2, ROOF, HOUSE, "Roof"), *waits, *others],
    }


def tokens():
    out = []
    for who, role in PANES.items():
        more = {"cardID": ROSES} if who == "card" else {"missionID": MISSION} if who == "mate" else {}
        out.append({"agentID": f"cb_{who}", "blockID": f"block-{who}", "boardID": GARDEN, "role": role, "status": "active", "tokenHash": hashlib.sha256(token(who).encode()).hexdigest(), **more})
    return out


def token(who):
    return f"made-up-token-of-the-{who}"


class Clawban:
    """The app, the engine and the server in a bundle of their own, with a data folder of their own."""

    def __init__(self):
        self.top = Path(tempfile.mkdtemp(prefix="clawban-tools.", dir="/tmp")).resolve()
        self.home, app = self.top / "data", self.top / "app"
        for folder in app, self.home / "tokens", self.home / "canvases" / GARDEN, self.top / "user":
            folder.mkdir(parents=True, mode=0o700)
        for name, built in ("clawban", "engine-rounds"), ("clawban-engine", "engine-trial"), ("clawban-mcp-server", "clawban-mcp-server"), ("clawban-mcp", "clawban-mcp"):
            shutil.copy(ROOT / "build" / built, app / name)
            subprocess.run(["codesign", "--force", "--options", "runtime", "--sign", "-", app / name], check=True, capture_output=True, timeout=30)
        (self.home / "workspace.json").write_text(json.dumps(workspace()))
        (self.home / "tokens/registry.json").write_text(json.dumps(tokens()))
        # Each refusal that has to be in the log, in their order.
        self.noted = []
        self.said = open(self.top / "said", "wb")
        env = {"HOME": str(self.top / "user"), "TMPDIR": str(self.top), "CLAWBAN_HOME": str(self.home), "WITH_SERVER": "1"}
        self.app = subprocess.Popen([app / "clawban", "hold"], env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=self.said)

    def __enter__(self):
        end = time.monotonic() + 30
        while not (self.home / "mcp.json").exists():
            if time.monotonic() > end or self.app.poll() is not None:
                self.__exit__()
                raise SystemExit("FAIL  no server came up")
            time.sleep(0.05)
        self.server = json.loads((self.home / "mcp.json").read_text())
        return self

    def __exit__(self, *_):
        # The engine and the server end with it.
        self.app.stdin.close()
        try:
            self.app.wait(30)
        finally:
            if self.app.poll() is None:
                self.app.kill()
            self.said.close()
            shutil.rmtree(self.top, ignore_errors=True)

    def http(self, method, path, body=None, bearer=None, **headers):
        c = http.client.HTTPConnection("127.0.0.1", self.server["port"], timeout=30)
        c.request(method, path, body, {"Authorization": f"Bearer {bearer or self.server['token']}", **headers})
        r = c.getresponse()
        return r.status, json.loads(r.read())

    def call(self, who, tool, args=None, **context):
        """What it says, and whether that is a refusal. `user` is an agent of the user's own, which no board knows."""
        bearer = None if who == "user" else token(who)
        if who != "user" and not context:
            context = {"rexBlockId": f"block-{who}"}
        status, said = self.http("POST", "/call", json.dumps({"name": tool, "arguments": args or {}, "context": context}), bearer)
        assert status == 200, (who, tool, status, said)
        return said["content"][0]["text"], said.get("isError", False)

    def in_pane(self, block, token_file, tool, args=None):
        """The same through the bridge, as an agent in a pane of Rex starts it."""
        env = {"HOME": str(self.top / "user"), "CLAWBAN_HOME": str(self.home), "CLAWBAN_RUNTIME": "rex", "CLAWBAN_TOKEN_FILE": str(token_file), "REX_BLOCK": block}
        line = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args or {}}})
        ran = subprocess.run([self.top / "app/clawban-mcp"], input=line + "\n", env=env, capture_output=True, text=True, timeout=30)
        said = json.loads(ran.stdout)["result"]
        return said["content"][0]["text"], said["isError"]

    def house(self):
        """All there is of the board that nobody but the user's own agents may touch."""
        all = boards(self.home)
        return [b for b in all["boards"] if b["id"] == HOUSE], [c for c in all["cards"] if c["boardID"] == HOUSE]

    def told(self):
        """What the engine wrote on its standard error."""
        return (self.top / "said").read_text()

    def log(self):
        log = self.home / "logs/rex-audit.log"
        return [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []


# What each tool is asked for by an agent of the user's own.
ASKED = {
    "list_boards": {}, "get_board": {"board": "Garden"}, "list_linear_teams": {}, "list_linear_projects": {"team": "ENG"}, "list_t3_projects": {}, "list_repos": {},
    "create_board": {"name": "Greenhouse", "kind": "personal"}, "update_board": {"board": "House", "name": "House"}, "start_mate": {"board": "House"},
    "add_cards": {"board": "House", "cards": [{"title": "Walls", "notes": "Paint them."}]}, "import_linear_issue": {"issue": "ENG-12", "board": "House"},
    "import_t3_thread": {"thread": "thread-made-up", "board": "House"}, "import_rex_session": {"session_id": "session-made-up", "board": "House"},
    "update_card": {"card": ROOF, "priority": "high"}, "start_agent": {"card": ROOF}, "board_status": {"board": "Garden"}, "show_board": {"board": "Garden"},
    "set_mate": {"board": "House", "clear": True}, "open": {"board": "Garden"}, "create_due_today_board": {}, "notify_user": {"board": "Garden", "message": "It rains."},
    "tell_mate": {"board": "Garden", "message": "It rains."}, "inbox": {"board": "Garden"}, "inbox_resolve": {"board": "Garden", "item": "wish-1", "answer": "Red."},
    "tell_minion": {"board": "Garden", "message": "It rains."}, "post_to_board": {"board": "Garden", "text": "It rains."}, "ask_board_mate": {"board": "Garden", "question": "Rain?"},
    "tell_mission_mate": {"board": "Garden", "mission": MISSION, "text": "It rains."}, "watch_pr": {"board": "Garden"}, "start_mission": {"board": "House", "goal": "A new roof"},
    "mission_ask": {"board": "Garden", "mission": MISSION, "question": "How many?"}, "update_mission": {"board": "Garden", "mission": MISSION, "notes": "Wet."},
    "submit_plan": {"board": "Garden", "mission": MISSION, "summary": "Dig", "stages": [{"title": "Dig"}]}, "stage_proof": {"board": "Garden", "mission": MISSION, "proof": "Dug."},
    "review_plan": {"board": "Garden", "mission": MISSION, "verdict": "pass", "summary": "Good"}, "check_result": {"board": "Garden", "mission": MISSION, "check": "bugs", "result": "pass", "summary": "None"},
    "delete_board": {"board": "Shed", "confirm_name": "Shed"}, "set_board_icon": {"board": "House", "emoji": "🏠"}, "set_pr_labels": {"board": "House", "labels": ["roof"]},
    "canvas_publish": {"board": "House", "html": "<p>Roof</p>", "id": "roof", "title": "Roof"}, "sketch": {"board": "House", "blocks": [{"type": "note", "text": "Roof"}], "id": "drawn"},
    "canvas_get": {"board": "House", "id": "roof"}, "canvas_list": {"board": "House"}, "canvas_png": {"board": "House", "id": "roof"}, "canvas_delete": {"board": "House", "id": "drawn"},
    "grafana_datasources": {}, "grafana_query": {"datasource": "made-up", "expr": "up"}, "get_canvases": {"board": "House"}, "link_canvas": {"board": "House", "canvas": "plan"},
    "unlink_canvas": {"board": "House", "canvas": "plan"}, "send_to_agent": {"card": ROSES, "message": "Water them."}, "read_agent": {"card": ROSES}, "answer_agent": {"card": ROSES, "answers": {"Which?": "Red"}},
    "detach_agent": {"card": ROSES}, "settle_thread": {"card": ROSES},
}
# What it says no to there, and why: nothing is outside, or the board, the card or the caller isn't what the tool is for.
SAYS_NO = {
    **{tool: "This is a trial, with nothing outside." for tool in ["list_t3_projects", "list_linear_teams", "list_linear_projects", "import_linear_issue", "import_t3_thread", "create_due_today_board",
                                                                 "canvas_png", "grafana_datasources", "grafana_query", "send_to_agent", "detach_agent"]},
    "start_mate": 'Board "House" has no T3 project.', "import_rex_session": "Rex runtime is not enabled.", "start_agent": "has no T3 Code project",
    "tell_mate": "is for the board's minion", "post_to_board": "is for a mission's own mate", "tell_mission_mate": "is for the board's captain", "start_mission": '"House" has no captain',
    "submit_plan": "This mission is past approval", "stage_proof": "Which stage?", "review_plan": "has no plan waiting for approval", "check_result": "isn't in Checks",
    "read_agent": "This is a trial, with nothing outside.", "answer_agent": "Rex agents are answered directly in Rex", "settle_thread": "is still running",
}
SAYS = {
    "list_boards": '"House"', "get_board": '"Roses"', "add_cards": 'Added 1 card(s) to "House"', "update_card": 'Updated "Roof": priority.', "board_status": "Running agents (5)", "open": "Opened Clawban.", "show_board": '"path"',
    "notify_user": "Notified the user.", "inbox": "Red or white?", "inbox_resolve": "Resolved wish-1.", "tell_minion": "rex-minion", "delete_board": 'Deleted board "Shed"', "canvas_publish": "Published canvas",
    "canvas_get": "<p>Roof</p>", "canvas_list": "drawn", "canvas_delete": "drawn", "link_canvas": '"plan"',
}

# Tools that aren't about a board, or take only what is the caller's own.
ABOUT_NO_BOARD = {"list_repos", "list_t3_projects", "list_linear_teams", "list_linear_projects", "grafana_datasources", "grafana_query", "inbox_resolve"}


def allowed(who):
    return {name[8:] for name in ROLES[PANES[who]]}


def takes_board(tool):
    return any("board" in t["inputSchema"]["properties"] for t in TOOLS if t["name"] == f"clawban_{tool}")


def refused(c, who, tool, args, words, reason="", **context):
    """`reason` is what has to be in the log, "" for nothing."""
    text, is_error = c.call(who, f"clawban_{tool}", args, **context)
    assert is_error and words in text, (who, tool, args, text)
    if reason:
        c.noted.append((PANES[who], reason, f"clawban_{tool}"))


def in_order(v):
    """What is required has no order."""
    if isinstance(v, dict):
        return {k: sorted(x) if k == "required" else in_order(x) for k, x in v.items()}
    return [in_order(x) for x in v] if isinstance(v, list) else v


def lists_the_tools(c):
    """An engine or a server without tools fails here, and in `answers_everything`."""
    for bearer in None, *map(token, PANES):
        status, said = c.http("GET", "/tools", bearer=bearer)
        assert (
            status == 200
            and in_order(said["tools"][:55]) == in_order(TOOLS)
            and [t["name"][:17] for t in said["tools"][55:61]] == ["clawban_workshop_"] * 6
            and [t["name"] for t in said["tools"][61:]] == ["clawban_usage", "clawban_ui_checkpoint", "clawban_hooks", "clawban_navigate", "clawban_personas", "clawban_tell_captain", "clawban_report_papercut", "clawban_list_papercuts", "clawban_resolve_papercut"]
        )
    assert len(ASKED) == 55 and {f"clawban_{tool}" for tool in ASKED} == {t["name"] for t in TOOLS}


def lets_in_nobody_else(c):
    call = json.dumps({"name": "clawban_list_boards", "arguments": {}, "context": {}})
    host = f"127.0.0.1:{c.server['port']}"
    for good in c.server["token"], token("captain"), "made-up":
        # A page in a browser, or a name that leads here, is turned away before its token is looked at.
        for headers, why in ({"Origin": "https://example.com"}, "Cross-origin"), ({"Host": "example.com"}, "Host"), ({"Origin": f"http://{host}"}, "Cross-origin"):
            status, said = c.http("POST", "/call", call, good, **headers)
            assert status == 403 and why in said["error"], said
    for path, body in ("/call", call), ("/tools", None), ("/health", None):
        status, said = c.http("POST" if body else "GET", path, body, "made-up")
        assert status == 401 and said == {"error": "Missing or wrong bearer token."}, said
    # The hash in the list isn't the token.
    assert c.http("POST", "/call", call, hashlib.sha256(token("captain").encode()).hexdigest())[0] == 401
    # The server's own token says nothing of a pane, so whoever has it is an agent of the user's, as long as no board knows its pane or thread.
    assert not c.call("user", "clawban_list_boards", t3ThreadId="thread-nobody-knows")[1]
    # A token works in its own pane alone, whatever its bearer says of itself.
    for who in PANES:
        for context in {"rexBlockId": "block-other"}, {"t3ThreadId": "thread-nobody-knows"}:
            refused(c, who, "get_board", {}, "does not match this token's bound block", "rex_block_mismatch", **context)


def knows_a_pane_by_its_token(c):
    """Each pane has a token in a file of its own, which the bridge sends in place of the one in `mcp.json`."""
    for who, role in PANES.items():
        file = c.home / f"tokens/cb_{who}.token"
        file.write_text(token(who))
        file.chmod(0o600)
        text, is_error = c.in_pane(f"block-{who}", file, "clawban_get_board")
        assert not is_error and "Roses" in text, (who, text)
        text, is_error = c.in_pane(f"block-{who}", file, "clawban_delete_board", {"board": "Garden", "confirm_name": "Garden"})
        assert is_error and ("is restricted to interactive callers" in text or "is not allowed for role" in text), (who, text)
        c.noted.append((role, "interactive_only" if "clawban_delete_board" in ROLES["interactive_only"] else "role_allowlist", "clawban_delete_board"))
        # Taken to another pane it is good for nothing.
        text, is_error = c.in_pane("block-other", file, "clawban_get_board")
        assert is_error and "does not match this token's bound block" in text, (who, text)
        c.noted.append((role, "rex_block_mismatch", "clawban_get_board"))
    # A pane whose token is no good never gets the rights of the user's own agents instead.
    for name, held, why in ("empty", "", "is empty"), ("wrong", "made-up", "was rejected"), ("missing", None, "missing"):
        file = c.top / f"user/{name}.token"
        if held is not None:
            file.write_text(held)
        text, is_error = c.in_pane("block-captain", file, "clawban_list_boards")
        assert is_error and why in text and "refusing fallback" in text, (name, text)


def gives_each_role_its_tools(c):
    for who, role in PANES.items():
        for tool, args in ASKED.items():
            if tool in allowed(who):
                continue
            only_user = f"clawban_{tool}" in ROLES["interactive_only"]
            says = f"`clawban_{tool}` is restricted to interactive callers." if only_user else f'Tool "clawban_{tool}" is not allowed for role "{role}".'
            # What it was asked for isn't read: nonsense gets the same answer.
            for asked in args, {"board": 7, "card": [], "message": {}}:
                refused(c, who, tool, asked, says, "interactive_only" if only_user else "role_allowlist")
        text, is_error = c.call(who, "clawban_made_up")
        assert is_error and "made_up" in text
        c.noted.append((role, "role_allowlist", "clawban_made_up"))


def keeps_each_on_its_board(c):
    for who, role in PANES.items():
        for tool in allowed(who) - ABOUT_NO_BOARD:
            # A mission's mate starts none.
            if (who, tool) == ("mate", "start_mission"):
                continue
            for other in HOUSE, f"clawban://board/{HOUSE}", f"clawban://card/{ROOF}":
                refused(c, who, tool, {**ASKED[tool], "board": other}, f"Access denied: this {role} caller is scoped to its own board.", "cross_board")
            # By its name it isn't even found.
            refused(c, who, tool, {**ASKED[tool], "board": "House"}, 'Access denied or board "House" not found in caller\'s scope.')
        text, _ = c.call(who, "clawban_get_board", {"board": "Garden"})
        assert "Roses" in text and "Roof" not in text and "House" not in text
    for who in set(PANES) - {"card"}:
        for tool in allowed(who):
            if "card" in ASKED[tool]:
                text, is_error = c.call(who, f"clawban_{tool}", {**ASKED[tool], "card": ROOF})
                assert is_error and "House" not in text and "Roof" not in text, (who, tool, text)


def keeps_what_is_the_users(c):
    refused(c, "card", "update_card", {"card": TULIPS, "priority": "high"}, "a card agent can only access its own card", "cross_card")
    refused(c, "card", "update_card", {"card": ROSES, "auto_move": False}, "Card agents cannot change `auto_move`.", "card_cannot_toggle_auto_move")
    assert not c.call("card", "clawban_update_card", {"card": ROSES, "priority": "high"})[1]
    (c.top / "user/leaf.png").write_bytes(b"\x89PNG made up")
    for who in "captain", "mate", "minion":
        refused(c, who, "set_board_icon", {"image_path": str(c.top / "user/leaf.png")}, "`image_path` is restricted to interactive callers.", "image_path_interactive_only")
    assert not c.call("user", "clawban_set_board_icon", {"board": "House", "image_path": str(c.top / "user/leaf.png")})[1]
    assert len(list((c.home / "icons").iterdir())) == 1
    for ask in {"answer": "Red.", "by": "user"}, {"answer": "Red.", "by": "captain"}, {"hold": True}:
        refused(c, "minion", "inbox_resolve", {"item": "wish-1", **ask}, "The minion can only withdraw its own inbox items", "minion_cannot_approve_or_hold")
    # An approval, a secret and a sign-in are for the user in the app, whoever says that the user said so. A question may be passed on.
    for i, kind in enumerate(WAITING):
        ask = {"card": uid(0xE0 + i), "answers": {f"r-{kind}": "Yes"}}
        for who in "user", "captain", "mate":
            if kind != "asks":
                refused(c, who, "answer_agent", ask, "Only the user can answer that, with the card's Answer button in Clawban.")
    for who in "minion", "card":
        refused(c, who, "answer_agent", ask, "is not allowed for role", "role_allowlist")
    assert "answer by" not in c.told()
    c.call("captain", "clawban_answer_agent", {"card": uid(0xE0), "answers": {"r-asks": "Yes"}})
    assert c.told().count("answer by") == 1 and "answer by somebody else: r-asks" in c.told()


def reads_no_chat_of_others(c):
    """Who is held to a board is refused another board's card before its agent's chat is asked for, and nobody gets that of a card the user handles."""
    of_agents = [tool for tool, args in ASKED.items() if "card" in args and tool != "update_card"]
    assert len(of_agents) == 6
    before = c.told().count("chat of")
    for who in PANES:
        for tool in allowed(who).intersection(of_agents):
            for other in ATTIC, f"clawban://card/{ATTIC}", "Attic":
                refused(c, who, tool, {**ASKED[tool], "card": other}, f'No card "{other}" on board "Garden".')
    for who in "user", "captain", "mate":
        for tool in of_agents:
            text, is_error = c.call(who, f"clawban_{tool}", {**ASKED[tool], "card": PRIVATE})
            assert is_error and "hands-off: The user handles this card themselves" in text, (who, tool, text)
    assert c.told().count("chat of") == before
    # An agent of the user's own may read there, which shows that a read is seen.
    c.call("user", "clawban_read_agent", {"card": ATTIC})
    assert "chat of attic" in c.told() and "chat of private" not in c.told()


def answers_everything(c):
    """Each tool as an agent of the user's own asks for it. With nothing outside, some can only say that."""
    for tool, args in ASKED.items():
        text, is_error = c.call("user", f"clawban_{tool}", args)
        assert "no tools yet" not in text.lower(), (tool, text)
        assert is_error == (tool in SAYS_NO) and {**SAYS_NO, **SAYS}.get(tool, "") in text, (tool, is_error, text)


def lets_the_crew_talk(c):
    for who, tool, args, words in [
        ("minion", "tell_mate", {"message": "Rain is near."}, ""), ("mate", "post_to_board", {"text": "Beds are dug."}, ""), ("captain", "tell_mission_mate", {"mission": MISSION, "text": "Go on."}, ""),
        ("captain", "tell_minion", {"message": "Hold it."}, "rex-minion"), ("card", "board_status", {}, "Roses"),
    ]:
        text, is_error = c.call(who, f"clawban_{tool}", args)
        assert not is_error and words in text, (who, tool, text)


def records_paper_cuts(c):
    text, is_error = c.call("captain", "clawban_report_papercut", {
        "scope": "project", "category": "tooling", "severity": "slowed",
        "title": "Build script drops cache", "detail": "Rebuilds every module on a whitespace edit.",
    })
    assert not is_error and "pc-1" in text, text
    text, is_error = c.call("user", "clawban_list_papercuts", {"scope": "project"})
    assert not is_error and "pc-1" in text and "Build script drops cache" in text, text
    # A board agent cannot dismiss a paper cut; resolving with a note succeeds.
    text, is_error = c.call("captain", "clawban_resolve_papercut", {"id": "pc-1", "status": "dismissed"})
    assert is_error and "user" in text.lower(), text
    text, is_error = c.call("captain", "clawban_resolve_papercut", {"id": "pc-1", "status": "resolved", "note": "Fixed cache key."})
    assert not is_error and "pc-1" in text, text


def logs_each_refusal(c):
    # A busy Mac takes longer: it goes on as long as new lines come, for a minute at most.
    end, had, log = time.monotonic() + 60, time.monotonic(), c.log()
    while len(log) < len(c.noted) and time.monotonic() < min(end, had + 10):
        time.sleep(0.05)
        more = c.log()
        had, log = time.monotonic() if len(more) > len(log) else had, more
    # Calls come one after the other here, but each is told to the engine on a connection of its own.
    left, missing = collections.Counter((e["role"], e["reason"], e["tool"]) for e in log), []
    for i, refusal in enumerate(c.noted):
        left[refusal] -= 1
        if left[refusal] < 0:
            missing.append((i, *refusal))
    assert not missing and len(log) == len(c.noted), f"{len(log)} of {len(c.noted)} refusals in the log, missing by place: {missing}, too many: {+left}"
    assert all(e["event"] == "auth_deny" and e["agent_id"].startswith("cb_") and e["board_id"] == GARDEN for e in log)
    assert "made-up-token" not in json.dumps(log) and c.server["token"] not in json.dumps(log)


def main():
    began = time.monotonic()
    with Clawban() as c:
        # The first save writes the file in the engine's own form.
        assert not c.call("user", "clawban_update_board", {"board": "House", "name": "House"})[1]
        house = c.house()
        for check in lists_the_tools, lets_in_nobody_else, knows_a_pane_by_its_token, gives_each_role_its_tools, keeps_each_on_its_board:
            check(c)
        assert c.house() == house, "somebody changed another board"
        for check in reads_no_chat_of_others, keeps_what_is_the_users, lets_the_crew_talk, records_paper_cuts, answers_everything, logs_each_refusal:
            check(c)
    print(f"ok    the {len(TOOLS)} tools through the real server, in {time.monotonic() - began:.1f} s")


if __name__ == "__main__":
    main()
