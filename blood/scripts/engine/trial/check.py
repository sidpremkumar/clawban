#!/usr/bin/env python3
"""Starts the trial engine as the app starts the real one, and sees how it begins, refuses and ends. Usage: check.py [--built]

Every start gets an environment made from nothing, folders of its own that go afterwards, and a time limit. Only what was started here is
ended here, by its pid. The refusal of the installed app's folder is tested in store, never with a program."""
import json, os, re, shutil, socket, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
APP, SERVER = (re.search(f'^pub const {name}: str = "(.+)"$', (ROOT / "engine/caller.blood").read_text(), re.M)[1] for name in ("APP", "SERVER"))


class Trial:
    """One case: a folder in /tmp, since macOS takes no path to a socket longer than 103 letters, with a bundle and a data folder in it."""

    def __init__(self):
        self.top = Path(tempfile.mkdtemp(prefix="clawban-trial.", dir="/tmp")).resolve()
        self.home = self.top / "data"
        self.started = []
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
        out = {"HOME": str(self.top / "home"), "TMPDIR": str(self.top / "tmp")}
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
        raise AssertionError(f"no hello, exit {p.poll()}")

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
    p = t.start()
    t.hello(p)
    p.kill()
    p.wait(5)
    (t.home / "settings.json").write_text('{"schema":99}')
    t.refusal("newer Clawban")
    assert (t.home / "settings.json").read_text() == '{"schema":99}'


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


def a_folder_in_use(t):
    first = t.start()
    assert t.hello(first)["build"] == "dev"
    begun = time.monotonic()
    t.refusal("Another Clawban", within=12)
    assert time.monotonic() - begun >= 4.5
    renders = t.home / "renders"
    renders.mkdir(exist_ok=True)
    for name, days in ("canvas-old.png", 8), ("canvas-new.png", 6):
        (renders / name).write_bytes(b"x")
        os.utime(renders / name, (time.time() - days * 86_400,) * 2)
    # One that leaves makes room for the next, which waits for it, and clears away what nobody fetched.
    second = t.start()
    time.sleep(1)
    assert second.poll() is None
    first.kill()
    assert first.communicate(timeout=5)[0] == b""
    assert t.hello(second)["engine"]
    assert [p.name for p in renders.iterdir()] == ["canvas-new.png"]


def quits_at_once(t):
    """While somebody outside doesn't answer, and with all that was confirmed."""
    p = t.start()
    t.hello(p)
    t.heard(p, "waiting for Linear")
    board = {"Create": {"name": "Last", "columns": [{"id": None, "name": "To Do", "role": "todo"}], "edits": []}}
    assert "Did" in t.act("last", {"Board": {"0": board}})
    assert "Did" in t.app("say", json.dumps("Quit"))
    p.communicate(timeout=30)
    assert '"Last"' in (t.home / "workspace.json").read_text() and not (t.home / "engine.sock").exists()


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


def ends_alone(t):
    p = t.start()
    begun = time.monotonic()
    t.hello(p)
    out, _ = p.communicate(timeout=45)
    assert p.returncode == 0 and out == b"" and 29 < time.monotonic() - begun < 40, (p.returncode, out)
    assert not (t.home / "engine.sock").exists() and (t.home / "workspace.json").exists()


CASES = {
    "without a folder it can use it says so, and leaves it as it is": refused_folders,
    "settings of a newer Clawban stay as they are": settings_of_a_newer_one,
    "one that is led to another engine ends without a word": led_to_another_engine,
    "a folder in use is waited for, then refused": a_folder_in_use,
    "it quits at once, whoever doesn't answer it": quits_at_once,
    "only what the app itself asked for is the user's": only_the_app_is_the_user,
    "after a trap nobody waits, and nothing is done twice": a_trap_leaves_nobody_waiting,
    "without an app it ends by itself": ends_alone,
}


def run(case):
    with Trial() as t:
        case(t)


def main():
    if "--built" not in sys.argv:
        (ROOT / "build/db").mkdir(parents=True, exist_ok=True)
        for what, to in ("engine.trial.main", "engine-trial"), ("engine.rounds.main", "engine-rounds"):
            subprocess.run(["nice", "blood", "--db", "build/db/build", "build", what, "-o", f"build/{to}"], cwd=ROOT, check=True, stdin=subprocess.DEVNULL)
    failed = 0
    with ThreadPoolExecutor() as pool:
        for name, done in [(name, pool.submit(run, case)) for name, case in CASES.items()]:
            why = done.exception()
            failed += why is not None
            print(f"FAIL  {name}: {why!r}" if why else f"ok    {name}")
    sys.exit(failed > 0)


if __name__ == "__main__":
    main()
