#!/usr/bin/env python3
"""Starts the trial engine as the app starts the real one, and sees how it begins, refuses and ends. Usage: check.py [--built]

Every start gets an environment made from nothing, folders of its own that go afterwards, and a time limit. Only what was started here is
ended here, by its pid. The refusal of the installed app's folder is tested in store, never with a program."""
import json, os, re, shutil, socket, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts/store"))
from state import state
APP, SERVER = (re.search(f'^pub const {name}: str = "(.+)"$', (ROOT / "engine/caller.blood").read_text(), re.M)[1] for name in ("APP", "SERVER"))


class Trial:
    """One case: a folder in /tmp, since macOS takes no path to a socket longer than 103 letters, with a bundle and a data folder in it."""

    def __init__(self):
        self.top = Path(tempfile.mkdtemp(prefix="clawban-trial.", dir="/tmp")).resolve()
        self.home = self.top / "data"
        self.started = []
        self.is_quiet, self.dies_at = False, None
        for name, built in ("clawban-engine", "engine-trial"), (APP, "engine-rounds"), (SERVER, "engine-rounds"):
            to = self.top / "app" / name
            to.parent.mkdir(exist_ok=True)
            shutil.copy(ROOT / "build" / built, to)
            subprocess.run(["codesign", "--force", "--options", "runtime", "--identifier", f"trial.{name}", "--sign", "-", to], check=True, capture_output=True, timeout=30)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        for p in self.started:
            if p.poll() is None:
                p.kill()
            p.communicate()
        shutil.rmtree(self.top)

    def env(self, home=True):
        for name in "home", "tmp":
            (self.top / name).mkdir(exist_ok=True)
        out = {"HOME": str(self.top / "home"), "TMPDIR": str(self.top / "tmp"), **({"CLAWBAN_QUIET": "1"} if self.is_quiet else {}), **({"DIES_AT": str(self.dies_at)} if self.dies_at else {})}
        return {**out, "CLAWBAN_HOME": str(self.home)} if home is True else {**out, "CLAWBAN_HOME": home} if home else out

    def start(self, home=True, **io):
        p = subprocess.Popen([self.top / "app/clawban-engine"], env=self.env(home), **{"stdin": subprocess.DEVNULL, "stdout": subprocess.PIPE, "stderr": subprocess.PIPE, **io})
        self.started.append(p)
        return p

    def app(self, *args, name=APP):
        """The test's own app, which talks to the engine. By its other name it is the MCP server."""
        p = subprocess.run([self.top / "app" / name, *args], env=self.env(), capture_output=True, text=True, timeout=50)
        assert p.returncode == 0, p.stderr
        return p.stdout

    def act(self, change, command, by="User", name=APP):
        """What the engine replies. `0` is how Blood writes a value without a name."""
        return json.loads(self.app("say", json.dumps({"Act": {"0": {"change": change, "by": by, "command": command}}}), name=name))

    def hello(self, p, within=10):
        end = time.monotonic() + within
        while time.monotonic() < end and p.poll() is None:
            try:
                with socket.socket(socket.AF_UNIX) as s:
                    s.settimeout(within)
                    s.connect(str(self.home / "engine.sock"))
                    return json.loads(s.makefile().readline())["reply"]["Hello"]
            except (FileNotFoundError, ConnectionError):
                time.sleep(0.02)
        raise AssertionError(f"no hello, exit {p.poll()}: {p.stdout.readline() if p.poll() is not None and p.stdout else None}")

    def heard(self, p, begins, count=1):
        """The first so many lines on its standard error that begin like that, waited for."""
        late = threading.Timer(20, p.kill)
        late.start()
        out = []
        while len(out) < count:
            line = p.stderr.readline().decode()
            assert line, f"only {out}"
            out += [line.strip()] if line.startswith(begins) else []
        late.cancel()
        return out

    def refusal(self, words, within=5, **how):
        """It says one line, and there is nothing about this Mac in it."""
        out, _ = self.start(**how).communicate(timeout=within)
        said = json.loads(out)
        assert out.count(b"\n") == 1 and words in said["why"], out
        assert not said.get("quoted") and str(self.top) not in out.decode() and self.started[-1].returncode == 1, out


def files(folder):
    return {str(p.relative_to(folder)): p.read_bytes() for p in folder.rglob("*") if p.is_file()}


# What is told of a data folder, the file in it if there is a folder, and why the engine doesn't begin there.
REFUSED = [
    (None, None, "which data folder"),
    ("boards", None, "full path"),
    ("{top}/a", ("store.json", "{}"), "older Clawban"),
    ("{top}/b", ("workspace.json", "{"), "can't be read"),
    ("{top}/c", ("settings.json", "{}"), "aren't in their folder"),
]


def refused_folders(t):
    """What is there stays as it is."""
    for home, there, words in REFUSED:
        home = home and home.format(top=t.top)
        if there:
            Path(home).mkdir()
            (Path(home) / there[0]).write_text(there[1])
        t.refusal(words, home=home)
        # The lock is no file of the user's.
        assert not there or {k: v for k, v in files(Path(home)).items() if k != "store.lock"} == {there[0]: there[1].encode()}, files(Path(home))


def settings_of_a_newer_one(t):
    t.home.mkdir()
    (t.home / "workspace.json").write_text('{"schema":3,"minor":0,"boards":[],"cards":[]}')
    (t.home / "settings.json").write_text('{"schema":99}')
    t.refusal("newer Clawban")
    assert state(t.home)["settings"] == '{"schema":99}'


def a_new_user(t):
    """After a first start, some work and a second start all of it is in one file, and only what other programs read is beside it."""
    for n in range(2):
        p = t.start()
        t.hello(p)
        if n == 0:
            assert "Did" in t.act("board", {"Board": {"0": {"Create": {"name": "Pier", "columns": [], "edits": []}}}})
            assert "Did" in t.act("set", {"App": {"0": {"Set": {"key": "app.perfTimings", "value": "true"}}}})
        t.app("say", json.dumps("Quit"))
        p.communicate(timeout=30)
    there = {name for name in files(t.home) if name.endswith((".json", ".jsonl", ".html")) or ".bdb" in name}
    assert there - {"mcp.json", "workshop.json", "tokens/registry.json"} <= {"clawban.bdb", "clawban.backup.bdb"} and "clawban.bdb" in there, there
    assert '"Pier"' in state(t.home)["workspace"] and '"perfTimings":true' in state(t.home)["settings"]


def led_to_another_engine(t):
    path = str(t.top / "engine.sock")
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(path)
        listener.listen()
        for at in "stdin", "stdout", "stderr":
            with socket.socket(socket.AF_UNIX) as ours:
                ours.connect(path)
                theirs, _ = listener.accept()
                p = t.start(**{at: ours})
                assert p.wait(5) == 1
            with theirs:
                theirs.settimeout(5)
                assert theirs.recv(100) == b"", at
    assert not t.home.exists()


def quits_at_once(t):
    """While somebody outside doesn't answer, with all that was confirmed, and without leaving the program behind that listens to Rex."""
    p = t.start()
    t.hello(p)
    t.heard(p, "waiting for Linear")
    board = {"Create": {"name": "Last", "columns": [{"id": None, "name": "To Do", "role": "todo"}], "edits": []}}
    assert "Did" in t.act("last", {"Board": {"0": board}})
    assert "Did" in t.app("say", json.dumps("Quit"))
    _, said = p.communicate(timeout=30)
    assert said.decode().count("nobody listens to Rex") == 1, said
    assert '"Last"' in state(t.home)["workspace"] and not (t.home / "engine.sock").exists()


def only_the_app_is_the_user(t):
    """What is done outside counts as the user's only when the app itself asked for it, whoever the MCP server says it is."""
    p = t.start()
    t.hello(p)
    replies = {}
    for name in APP, SERVER:
        for by in "User", "Agent":
            answer = {"Answer": {"thread": "t-1", "request": f"{name} {by}", "picked": ["Approve once"], "text": None}}
            replies[name, by] = t.act(f"{name} {by}", {"Agent": {"0": answer}}, by, name)
    assert "Refused" in replies[APP, "Agent"] and "Refused" in replies[SERVER, "User"], replies
    assert sorted(t.heard(p, "answer by ", 2)) == sorted([f"answer by the user: {APP} User", f"answer by somebody else: {SERVER} Agent"])


def a_trap_leaves_nobody_waiting(t):
    """It ends the whole engine while somebody waits for what comes of a message. The next one doesn't know, and sends it no second time."""
    p = t.start()
    t.hello(p)
    send = "message", {"Agent": {"0": {"Send": {"thread": "trap", "text": "Hi", "deliver": "Steer"}}}}
    try:
        raise RuntimeError(t.act(*send))
    except AssertionError as gone:
        assert "didn't answer" in str(gone), gone
    p.communicate(timeout=5)
    assert p.returncode != 0
    next_one = t.start()
    t.hello(next_one)
    assert t.act(*send)["Refused"]["0"]["may_have_happened"] is True
    assert next_one.poll() is None


def left_by_an_older_one(t):
    """A folder as an older Clawban leaves it, without a word of this one's in it: name -> bytes."""
    p = t.start()
    t.hello(p)
    board = t.act("pier", {"Board": {"0": {"Create": {"name": "Pier", "columns": [{"id": None, "name": "To Do", "role": "todo"}], "edits": []}}}})["Did"]["0"]["made"][0]["Board"]["0"]
    cards = [{"title": f"card {n}", "column": None, "local_only": True, "edits": []} for n in range(300)]
    assert "Did" in t.act("cards", {"Card": {"0": {"Add": {"board": board, "cards": cards}}}})
    t.app("say", json.dumps("Quit"))
    p.communicate(timeout=30)
    now = state(t.home)
    out = {"workspace.json": now["workspace"].encode(), "workspace.backup.json": now["workspace"].encode(), "settings.json": now.get("settings", "{}").encode()}
    assert b'"before"' not in out["workspace.json"]
    return {**out, "ui-state.json": b"{}", "rex-state/pane.json": b"{}", "canvases/made-up.json": b"[1]", "secrets.json": b"{}", "logs/engine.log": b"old\n"}


def lay_out(home, older):
    """New files, so that no mark of this Clawban is on them."""
    if home.exists():
        shutil.rmtree(home)
    for name, body in older.items():
        (home / name).parent.mkdir(parents=True, exist_ok=True)
        (home / name).write_bytes(body)


def copies(home, older):
    """How many copies there are. Each is whole, and no key is in one."""
    all_of_them = list(home.glob("older-clawban-*"))
    for copy in all_of_them:
        there = files(copy)
        listed = {one["name"] for one in json.loads(there.pop("copy.json"))["files"]}
        assert there == {name: older[name] for name in listed} and listed == set(older) - {"secrets.json", "logs/engine.log"}, listed
    return len(all_of_them)


def ids(workspace):
    return [one["id"] for what in ("boards", "cards") for one in json.loads(workspace)[what]]


def the_first_start_cut_off(t, rounds=100):
    """Killed anywhere in it, the older files are there or in a whole copy, and the next start is a first one until one was done."""
    older = left_by_an_older_one(t)
    lay_out(t.home, older)
    began = time.monotonic()
    t.hello(t.start())
    takes, seen = time.monotonic() - began, {"before the copy": 0, "with half of it": 0, "with the copy only": 0, "after the save": 0}
    t.started[-1].kill()
    t.started[-1].wait(5)
    for n in range(rounds):
        lay_out(t.home, older)
        p = t.start()
        time.sleep(takes * n / rounds)
        p.kill()
        p.communicate()
        count, is_saved = copies(t.home, older), (t.home / "clawban.bdb").exists()
        assert is_saved or (t.home / "workspace.json").read_bytes() == older["workspace.json"], f"round {n}"
        assert count == 1 or not is_saved, f"round {n}: changed without a copy"
        seen["after the save" if is_saved else "with the copy only" if count else "with half of it" if list(t.home.glob(".older*")) else "before the copy"] += 1
        for again in range(2):
            p = t.start()
            t.hello(p)
            text = state(t.home)["workspace"]
            boards, now = json.loads(text), ids(text)
            since = boards["before"]["since"] if again == 0 else since
            assert boards["before"]["since"] == since and now == ids(older["workspace.json"]) and copies(t.home, older) == 1, f"round {n}, start {again}"
            p.kill()
            p.communicate()
    print(f"      {rounds} kills of a first start: {seen}")
    assert seen["after the save"] and seen["before the copy"]


TEXT = "Unsent, made up"


def with_a_message(t):
    """An older folder with a captain and a message to them that never went out."""
    out = left_by_an_older_one(t)
    boards = json.loads(out["workspace.json"])
    boards["boards"][0]["captain"] = {"threadID": "made-up-thread", "startedAt": boards["boards"][0]["createdAt"]}
    message = {"version": 2, "pending": {"made-up-thread": [{"text": TEXT}]}, "batches": []}
    return {**out, "settings.json": (ROOT / "scripts/store/samples/settings.json").read_bytes(), "workspace.json": json.dumps(boards).encode(), "outbox.json": json.dumps(message).encode()}


def places_of_the_message(home):
    now = state(home)
    return ["what the older one left"] * (TEXT in now.get("rust-outbox", "")) + ["the boards"] * (TEXT in json.dumps(json.loads(now["workspace"]).get("outbox", [])))


def named(workspace):
    boards = json.loads(workspace)
    return {b["id"]: b["name"] for b in boards["boards"]}, {c["id"]: (c["title"], c["boardID"], c["columnID"]) for c in boards["cards"]}


def every_step_of_a_first_start(t):
    """It kills itself before each single change to the disk, one after the other. Each time the boards are whole and the unsent message is
    somewhere, and an ordinary start goes on from there."""
    def ends(p):
        t.app("say", json.dumps("Quit"))
        p.communicate(timeout=30)
        assert p.returncode == 0

    older = with_a_message(t)
    names, steps, seen, saved = named(older["workspace.json"]), 0, {}, set()
    while True:
        lay_out(t.home, older)
        steps += 1
        t.dies_at = steps
        p = t.start()
        try:
            # Some of its changes come after the hello, and the last ones when it is told to end. A hello it didn't finish is an empty line.
            t.hello(p)
            ends(p)
            break
        except (AssertionError, ValueError):
            p.communicate(timeout=30)
            assert p.returncode == -9, f"step {steps}: it ended with {p.returncode} by itself"
        finally:
            t.dies_at = None
        text, count = state(t.home)["workspace"], copies(t.home, older)
        saved.add(text)
        assert named(text) == names, f"step {steps}"
        assert count == 1 or text.encode() == older["workspace.json"], f"step {steps}: changed without a copy"
        where = " and ".join(places_of_the_message(t.home))
        assert where, f"step {steps}: the message is gone"
        seen[where] = seen.get(where, 0) + 1
        p = t.start()
        t.hello(p)
        ends(p)
        now = json.loads(state(t.home)["workspace"])
        lines = [line["text"] for letter in now["outbox"] for line in letter["lines"]]
        assert named(json.dumps(now)) == names and lines == [TEXT] and places_of_the_message(t.home) == ["the boards"], f"after step {steps}: {lines}"
        assert now["outbox"][0]["givenUp"] and now["before"]["since"], f"after step {steps}"
    print(f"      killed before each of {steps - 1} changes. Where the unsent message was then: {seen}")
    assert steps > 20 and len(saved) > 1


PNG = bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360000002000001e221bc330000000049454e44ae426082")
# What may be new or other after a day's work: the files in the copy, what is this Clawban's own, and what only says how it is reached.
WRITTEN = r"(workspace|workspace\.backup|settings|session-restarts|outbox|mcp)\.json|clawban(\.backup)?\.bdb|(icons|canvases|journal|rex-state|rex-prompts|logs|recovery)/.*|store\.lock|older-clawban-.*"


def a_full_folder(t):
    """One file of every kind, all so old that whatever clears by age would take it. Its files, its boards and the board that goes in a day's work."""
    older = left_by_an_older_one(t)
    boards = json.loads(older["workspace.json"])
    shed = json.loads(json.dumps(boards["boards"][0]))
    shed.update(id="0B000000-0000-4000-8000-000000000002", name="Shed", icon={"image": {"fileName": "shed.png"}},
                localCanvases=[{"id": "c1", "title": "Plan", "updatedAt": shed["createdAt"], "version": 1}], columns=[{**c, "id": "0C" + c["id"][2:]} for c in shed["columns"]])
    boards["boards"].append(shed)
    pier = boards["boards"][0]["id"]
    row = lambda n: json.dumps({"seq": n, "at": shed["createdAt"], "board": pier, "kind": "decision", "text": f"Row {n}"}).encode() + b"\n"
    older = {
        **older, "workspace.json": json.dumps(boards).encode(), "workspace.backup.json": older["workspace.json"], "settings.json": b'{"schema":1,"later":{"a":[1]}}',
        "ui-state.json": b'{"later":1}', "session-restarts.json": b"{}", "outbox.json": b'{"messages":[]}', "store.json": b"{}", "t3-token": b"made up",
        "secrets.json": b'{"linear":"made up","later":1}', "tokens/registry.json": b"[]", "tokens/cb_1.token": b"made up", "icons/shed.png": PNG, "canvases/c1.html": b"<p>Plan",
        f"journal/{pier}.jsonl.1": row(1), f"journal/{pier}.jsonl": row(2) + row(3), "journal/seen.json": b'{"through_seq":1,"ranges":[]}',
        "rex-state/pane.json": b"{}", "rex-prompts/one.md": b"Hello", "digests/one.md": b"Done", "renders/canvas-c1.png": PNG, "attachments/" + "a" * 32 + "/image.png": PNG, "attachments/" + "a" * 32 + "/unsent": b"",
        "logs/moves.log": b"old\n", "later.json": b"{}", "later/file": b"1",
    }
    lay_out(t.home, older)
    # So old that whatever clears by age would take it.
    for one in t.home.rglob("*"):
        os.utime(one, (time.time() - 40 * 86400,) * 2)
    return older, boards, shed


def times(folder):
    """What a quiet start may not change: each file with its content and time. The lock and the socket are no files of the user's."""
    return {str(p.relative_to(folder)): (p.read_bytes(), p.stat().st_mtime_ns) for p in folder.rglob("*") if p.is_file() and p.name not in ("store.lock", "mcp.json")}


def a_quiet_start(t, rounds=100):
    """On a folder where everything waits to be copied, held, sent or cleared, a quiet engine changes no file, also when it is killed anywhere in it. The next ordinary one is a first start."""
    older, boards, _ = a_full_folder(t)
    was = times(t.home)
    t.is_quiet = True
    p = t.start()
    began = time.monotonic()
    t.hello(p)
    takes = time.monotonic() - began
    pier = boards["boards"][0]["id"]
    for n, command in enumerate([
        {"App": {"0": {"Set": {"key": "app.perfTimings", "value": "true"}}}},
        {"App": {"0": {"SetSecret": {"name": "linear", "value": "made up"}}}},
        {"Board": {"0": {"Edit": {"board": pier, "edits": [{"Name": {"0": "Quay"}}]}}}},
        {"Board": {"0": {"Delete": {"board": pier}}}},
        {"Crew": {"0": {"FromBefore": {"0": "Close"}}}},
    ]):
        for by, name in ("User", APP), ("Agent", SERVER):
            said = t.act(f"quiet {n} {by}", command, by, name)
            assert "Clawban is quiet" in json.dumps(said) or by == "Agent" and "Refused" in said, (command, said)
    time.sleep(2)
    t.app("say", json.dumps("Quit"))
    p.communicate(timeout=30)
    assert p.returncode == 0 and times(t.home) == was
    for n in range(rounds):
        p = t.start()
        time.sleep(takes * n / rounds)
        p.kill()
        p.communicate()
        assert times(t.home) == was, f"round {n}"
    t.is_quiet = False
    p = t.start()
    t.hello(p)
    # What is in it the next case looks at.
    assert len(list(t.home.glob("older-clawban-*"))) == 1 and json.loads(state(t.home)["workspace"])["before"]["since"]


def every_older_file(t):
    """After a first start, ordinary work and another start each older file is as it was, or in the copy as it was; keys and tokens are as they were."""
    older, boards, shed = a_full_folder(t)
    (t.top / "icon.png").write_bytes(PNG)
    pier = boards["boards"][0]["id"]
    p = t.start()
    t.hello(p)
    for n, command in enumerate([
        {"App": {"0": {"Set": {"key": "app.perfTimings", "value": "true"}}}},
        {"Board": {"0": {"Edit": {"board": pier, "edits": [{"Name": {"0": "Quay"}}]}}}},
        {"Board": {"0": {"Edit": {"board": pier, "edits": [{"IconFrom": {"path": str(t.top / "icon.png")}}]}}}},
        {"Board": {"0": {"Delete": {"board": shed["id"]}}}},
        {"Card": {"0": {"Delete": {"card": boards["cards"][0]["id"]}}}},
        {"Crew": {"0": {"FromBefore": {"0": "Close"}}}},
    ]):
        said = t.act(f"work {n}", command)
        assert "Did" in said, (command, said)
    t.app("say", json.dumps("Quit"))
    p.communicate(timeout=30)
    t.hello(t.start())
    t.app("say", json.dumps("Quit"))
    t.started[-1].communicate(timeout=30)
    there = files(t.home)
    [copy] = t.home.glob("older-clawban-*")
    kept = files(copy)
    for name, body in older.items():
        assert there.get(name) == body or kept.get(name) == body, f"{name} is lost"
        assert there.get(name) == body or not re.match("secrets|tokens|t3-token", name), f"{name} was written"
        assert not re.match("secrets|tokens|t3-token|mcp", name) or name not in kept, f"{name} is in the copy"
    changed = {name for name in there if older.get(name) != there[name]} | {name for name in older if name not in there}
    assert {"workspace.json", "settings.json", "icons/shed.png", "canvases/c1.html", "journal/seen.json"} <= changed, changed
    assert all(re.fullmatch(WRITTEN, name) for name in changed), f"a new kind of file, which has to be in the copy or left alone: {changed}"
    assert json.loads(state(t.home)["settings"])["later"] == {"a": [1]}


def a_full_disk(t):
    """No room for the copy: the reason is said and nothing changes. With room again the start goes on, and what is refused later for want of room is done once there is some."""
    older = left_by_an_older_one(t)
    image, disk = t.top / "disk.dmg", t.top / "disk"
    run = lambda *args: subprocess.run(["hdiutil", *args], check=True, capture_output=True, timeout=60)
    run("create", "-size", "8m", "-fs", "HFS+", "-volname", "made-up", image)
    run("attach", image, "-nobrowse", "-mountpoint", disk)
    try:
        t.home = disk / "data"
        lay_out(t.home, older)

        def fill():
            with open(disk / "filler", "ab", buffering=0) as f:
                for size in 65536, 4096, 512:
                    try:
                        while f.write(bytes(size)):
                            pass
                    except OSError:
                        pass

        fill()
        # The lock and its note need a little.
        with open(disk / "filler", "r+b") as f:
            f.truncate((disk / "filler").stat().st_size - 16384)
        t.refusal("The disk is full: make room for", home=str(t.home), within=20)
        assert {name: body for name, body in files(t.home).items() if name in older} == older and not list(t.home.glob("*older-clawban*"))
        (disk / "filler").unlink()
        p = t.start()
        t.hello(p)
        assert copies(t.home, older) == 1
        fill()
        p.kill()
        p.communicate()
        # Without any room at all macOS makes no socket, so no engine starts, not even a quiet one. The user reads why, and nothing changes.
        was = files(t.home)
        for t.is_quiet in True, False:
            t.refusal("because the disk is full", within=20)
            assert {k: v for k, v in files(t.home).items() if k != "store.lock"} == {k: v for k, v in was.items() if k != "store.lock"}
        # With a little a quiet one does, and the boards can be read.
        with open(disk / "filler", "r+b") as f:
            f.truncate((disk / "filler").stat().st_size - 65536)
        t.is_quiet = True
        p = t.start()
        t.hello(p)
        assert "Pier" in t.app("say", json.dumps({"Read": {"0": "Boards"}}))
        p.kill()
        p.communicate()
        t.is_quiet = False
        p = t.start()
        t.hello(p)
        fill()
        was = state(t.home)["workspace"]
        board = "last", {"Board": {"0": {"Create": {"name": "Last", "columns": [{"id": None, "name": "To Do", "role": "todo"}], "edits": []}}}}
        assert "Refused" in t.act(*board) and state(t.home)["workspace"] == was
        (disk / "filler").unlink()
        assert "Did" in t.act(*board) and state(t.home)["workspace"].count('"Last"') == 1
        p.kill()
        p.communicate()
    finally:
        run("detach", disk, "-force")


CASES = {
    "without a folder it can use it says so, and leaves it as it is": refused_folders,
    "a new user gets one file, and no JSON but what other programs read": a_new_user,
    "settings of a newer Clawban stay as they are": settings_of_a_newer_one,
    "one that is led to another engine ends without a word": led_to_another_engine,
    "it quits at once, whoever doesn't answer it": quits_at_once,
    "only what the app itself asked for is the user's": only_the_app_is_the_user,
    "a first start that is killed loses nothing, and stays a first start until it is done": the_first_start_cut_off,
    "a first start that is killed before any one of its changes loses no board and no unsent message, and the next one goes on": every_step_of_a_first_start,
    "after a first start and a day's work every older file is as it was or in the copy": every_older_file,
    "a quiet start changes no file, whatever it is asked and wherever it is killed, and the next one is a first start": a_quiet_start,
    "with a full disk nothing is changed, and with room it goes on": a_full_disk,
    "after a trap nobody waits, and nothing is done twice": a_trap_leaves_nobody_waiting,
}


def run(case):
    with Trial() as t:
        case(t)


def main():
    if subprocess.run([ROOT / "scripts/facts.py", "build", *sys.argv[1:], "engine"]).returncode:
        sys.exit(1)
    failed = 0
    with ThreadPoolExecutor() as pool:
        for name, done in [(name, pool.submit(run, case)) for name, case in CASES.items()]:
            why = done.exception()
            failed += why is not None
            print(f"FAIL  {name}: {why!r}" if why else f"ok    {name}")
    sys.exit(failed > 0)


if __name__ == "__main__":
    main()
