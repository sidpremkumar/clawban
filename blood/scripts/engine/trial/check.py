#!/usr/bin/env python3
"""Starts the trial engine as the app starts the real one, and sees how it begins, refuses and ends. Usage: check.py [--built]

Every start gets an environment made from nothing, folders of its own that go afterwards, and a time limit. Only what was started here is
ended here, by its pid. The refusal of the installed app's folder is tested in store, never with a program."""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time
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
        """The test's own app, which starts the engine beside it, talks to it and quits it or kills it. By its other name it is the MCP server."""
        p = subprocess.run([self.top / "app" / name, *args], env=self.env(), capture_output=True, text=True, timeout=50)
        assert p.returncode == 0, p.stderr
        return p.stdout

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

    def refusal(self, words, within=5, **how):
        """It says one line, and there is nothing about this Mac in it."""
        out, _ = self.start(**how).communicate(timeout=within)
        said = json.loads(out)
        assert out.count(b"\n") == 1 and words in said["why"], out
        assert not said.get("quoted") and str(self.top) not in out.decode() and self.started[-1].returncode == 1, out


def files(folder):
    return {str(p.relative_to(folder)): p.read_bytes() for p in folder.rglob("*") if p.is_file()}


def without_a_folder(t):
    t.refusal("which data folder", home=None)
    t.refusal("full path", home="boards")


def boards_it_cant_use(t):
    for name, text, words in ("store.json", "{}", "older Clawban"), ("workspace.json", "{", "can't be read"), ("settings.json", "{}", "aren't in their folder"):
        t.home = t.top / name
        t.home.mkdir()
        (t.home / name).write_text(text)
        t.refusal(words)
        # The lock is no file of the user's.
        assert {k: v for k, v in files(t.home).items() if k != "store.lock"} == {name: text.encode()}, files(t.home)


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
    # One that leaves makes room for the next, which waits for it.
    second = t.start()
    time.sleep(1)
    assert second.poll() is None
    first.kill()
    assert first.communicate(timeout=5)[0] == b""
    assert t.hello(second)["engine"]


def quits_and_is_killed(t):
    assert "gone" in t.app("quit")
    assert "each card is there once" in t.app("kill", "10")


def only_the_app_is_the_user(t):
    """What is done outside counts as the user's only when the app itself asked for it, whoever the MCP server says it is."""
    p = t.start()
    t.hello(p)
    replies = {}
    for name in APP, SERVER:
        for by in "User", "Agent":
            what = {"Agent": {"Answer": {"thread": "t-1", "request": f"{name} {by}", "picked": ["Approve once"], "text": None}}}
            replies[name, by] = json.loads(t.app("say", json.dumps({"Act": {"change": f"{name} {by}", "by": by, "command": what}}), name=name))
    # Quitting, unlike a kill, ends what it is at first.
    t.app("say", json.dumps("Quit"))
    told = p.communicate(timeout=5)[1].decode().splitlines()
    assert "Refused" in replies[APP, "Agent"] and "Refused" in replies[SERVER, "User"], replies
    errands = [line.split(": ", 1) for line in told if line.startswith("errand by ")]
    assert [(who, json.loads(what)["Agent"]["Answer"]["request"]) for who, what in errands] == [
        ("errand by the user", f"{APP} User"), ("errand by somebody else", f"{SERVER} Agent")], (told, replies)


def ends_alone(t):
    p = t.start()
    begun = time.monotonic()
    t.hello(p)
    out, _ = p.communicate(timeout=45)
    assert p.returncode == 0 and out == b"" and 29 < time.monotonic() - begun < 40, (p.returncode, out)
    assert not (t.home / "engine.sock").exists() and (t.home / "workspace.json").exists()


CASES = {
    "without a folder it says so": without_a_folder,
    "boards it can't use stay as they are": boards_it_cant_use,
    "settings of a newer Clawban stay as they are": settings_of_a_newer_one,
    "one that is led to another engine ends without a word": led_to_another_engine,
    "a folder in use is waited for, then refused": a_folder_in_use,
    "it quits at once, and nothing is lost when it is killed": quits_and_is_killed,
    "only what the app itself asked for is the user's": only_the_app_is_the_user,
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
