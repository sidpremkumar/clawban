#!/usr/bin/env python3
"""Keeps Blood's databases between the runs of ci.yml, so that a pull request only computes what it changes. It does that only when KEPT names a folder,
which ci.yml does and no release, and only where `allowed` says so. So nothing that a release reads or signs comes from a pull request.

kept.py run STEP COMMAND..  runs it with a copy of what is kept of build/db/STEP, or from nothing. When it fails with a copy and no test failed, or takes too
                            long, it runs once more from nothing, and that counts: whatever is wrong with what was kept turns no check red
kept.py keep                after a green check: what is in build/db takes the place of what was kept. The oldest go until all of it is within MOST
kept.py room GB             all that is kept goes when less than this is free

A run works on a copy, so one that fails, or is killed, changes nothing of what is kept. What is kept is only taken when each file is as it was
written, by the same Blood on the same macOS with the same clang. Both runners share the folder: check.sh runs once at a time on a Mac."""
import contextlib
import ctypes
import hashlib
import json
import os
import pathlib
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent
# In this order they are kept, so when all of it is too much the first of them go first: the tests take longest from nothing.
STEPS = ("ubsan", "asan", "build", "lint", "check", "test-1", "test-2", "test-3")
# In bytes, for all of it. A copy shares its blocks with what it was copied from, so while one takes the place of another both together need little more.
MOST = 8 * 1024 ** 3
# Seconds for a run with a copy, which takes much less on a free Mac, and for any other step. Blood 0.0.20 may never come to an end with a database of before and code that has a wrong type.
LONGEST = dict.fromkeys(STEPS, 2400) | {"check": 300, "lint": 300, "build": 600}
# What the folder has to be called, so that a wrong KEPT never makes this remove anything else.
NAME = "clawban-blood-kept"
ODD = (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError, shutil.Error)


def say(*words):
    """Beside what the command says, which grouped.py reads."""
    print("kept ", *words, file=sys.stderr, flush=True)


def allowed(env=os.environ):
    """Why nothing is taken or kept, or None. On GitHub it is only for the first run of a pull request of this repository itself without the label
    `release`: what goes to every copy, and what somebody runs again, is looked at from nothing."""
    if not env.get("KEPT"):
        return "KEPT isn't set"
    if not env.get("GITHUB_ACTIONS"):
        return None
    try:
        pull = json.loads(pathlib.Path(env["GITHUB_EVENT_PATH"]).read_text())["pull_request"] if env["GITHUB_EVENT_NAME"] == "pull_request" else None
        if not pull:
            return "this is no pull request"
        if pull["head"]["repo"]["full_name"] != env["GITHUB_REPOSITORY"]:
            return "this pull request is from a fork"
        if any(label["name"] == "release" for label in pull["labels"]):
            return "this pull request is a release"
        if env["GITHUB_RUN_ATTEMPT"] != "1":
            return "it runs again"
    except ODD as why:
        return f"what this run is for can't be told: {why!r}"


def home(folder):
    """The folder, made when it isn't there. Never through a link, and never one of another name."""
    kept = pathlib.Path(folder)
    if not kept.is_absolute() or kept.name != NAME or ".." in kept.parts:
        raise ValueError(f"KEPT has to be a whole path that ends with {NAME}")
    if any(one.is_symlink() for one in (kept, *kept.parents)):
        raise ValueError("the way to KEPT has a link in it")
    kept.mkdir(mode=0o700, parents=True, exist_ok=True)
    return kept


def fits():
    """What a database is good for. Another one isn't looked at: Blood itself doesn't check all of it when it opens one."""
    told = lambda *command: subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()
    return ["1", told("blood", "--version"), told("sw_vers", "-buildVersion"), told("uname", "-m"), told("xcrun", "clang", "--version"), sdk(pathlib.Path(told("xcrun", "--show-sdk-path")))]


def sdk(at):
    """The SDK by its own files, as xcrun can't tell the build of each. The first has to be there."""
    said = [at / "SDKSettings.json", at / "System/Library/CoreServices/SystemVersion.plist"]
    return [[hashlib.sha256(one.read_bytes()).hexdigest(), one.stat().st_mtime_ns] for one in said if one == said[0] or one.exists()]


def files(folder):
    """Path -> [length, SHA-256] of each file. A link or anything else that is neither file nor folder is an error."""
    found = []

    def fails(why):
        raise why
    for at, folders, names in os.walk(folder, onerror=fails):
        for one in (*folders, *names):
            path = pathlib.Path(at, one)
            mode = path.lstat().st_mode
            if stat.S_ISREG(mode):
                found.append(path)
            elif not stat.S_ISDIR(mode):
                raise OSError(f"{path.relative_to(folder)} is no file")

    def of(path):
        size, digest = 0, hashlib.sha256()
        with open(path, "rb") as f:
            while part := f.read(1 << 20):
                size += len(part)
                digest.update(part)
        return str(path.relative_to(folder)), [size, digest.hexdigest()]
    with ThreadPoolExecutor(4) as pool:
        return dict(pool.map(of, found))


def copy(what, to):
    """As APFS copies: at once, and without taking room for what stays the same."""
    subprocess.run(["cp", "-cRp", str(what), str(to)], check=True, capture_output=True)


def gone(path):
    """Whether it was there. A link goes, and never what it leads to."""
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    elif path.is_symlink() or path.exists():
        path.unlink()
    else:
        return False
    return True


def take(kept, to, now):
    """Puts a copy at `to`, and says whether there is one. What doesn't fit goes."""
    old = kept / to.name
    try:
        if not old.exists():
            say(f"{to.name}: from nothing, as none is kept")
            return False
        made = json.loads((old / "made.json").read_text())
        if made["fits"] != now:
            raise ValueError("it is of another Blood, macOS or clang")
        copy(old / "db", to)
        if files(to) != made["files"]:
            raise ValueError("it isn't as it was written")
        say(f"{to.name}: {made['size'] / 1e9:.1f} GB taken")
        return True
    except ODD as why:
        say(f"{to.name}: from nothing, as what was kept isn't good: {why}")
        gone(to)
        gone(old)
        return False


def end(pid):
    """Ends a process and all that it started, from the last one on, and the group that is its own, if it has one: there is what lost its parent."""
    with contextlib.suppress(ProcessLookupError):
        os.kill(pid, signal.SIGSTOP)  # So that it starts nothing more meanwhile.
    for one in subprocess.run(["pgrep", "-P", str(pid)], capture_output=True, text=True).stdout.split():
        end(int(one))
    for ends in os.killpg, os.kill:
        with contextlib.suppress(ProcessLookupError, PermissionError):
            ends(pid, signal.SIGKILL)


def told(step, command, limit=None):
    """The exit code of `command`, or None when it was ended for its time, and all it said: in a file, as what it leaves behind may hold a pipe for long."""
    with tempfile.NamedTemporaryFile() as out:
        done = subprocess.Popen(command, stdout=out, stderr=None if step.startswith("test-") else subprocess.STDOUT, start_new_session=True)
        try:
            code = done.wait(limit)
        except subprocess.TimeoutExpired:
            end(done.pid)
            done.wait()
            code = None
        return code, pathlib.Path(out.name).read_text(errors="replace")


def run(step, *command):
    """The exit code of `command`. At its end comes what it said, but for that of a run which doesn't count."""
    to, has = ROOT / "build/db" / step, False
    if not allowed():
        try:
            kept = home(os.environ["KEPT"])
            gone(to)
            has = take(kept, to, fits())
        except ODD as odd:
            say(f"{step}: from nothing: {odd}")
            gone(to)
    (code, said), why = told(step, command, LONGEST[step] if has else None), ""
    if has and code is None:
        why = f"it wasn't done after {LONGEST[step]} s, in which it computed for {sum(os.times()[2:4]):.0f} s, and was ended"
    elif has and code and not re.search(r'"failed":[1-9]|\bfailed=[1-9]', said):
        why = f"it ended with {code}"
    if why:
        say(f"{step}: {why}, so once more from nothing")
        gone(to)
        code, said = told(step, command)
        # Else it is the code that is wrong, and what was kept is as good as before.
        if not code:
            with contextlib.suppress(OSError):
                gone(kept / step)
    print(said, end="", flush=True)
    return code


def swap(new, old):
    """`new` takes the place of `old` in one step, and `old` that of `new`."""
    libc = ctypes.CDLL(None, use_errno=True)
    # RENAME_SWAP, from sys/stdio.h.
    if libc.renamex_np(os.fsencode(new), os.fsencode(old), 2):
        raise OSError(ctypes.get_errno(), os.strerror(ctypes.get_errno()), str(old))


def keep(kept, build, now, most=None):
    most = MOST if most is None else most
    # Left behind by one that was killed.
    for one in kept.iterdir():
        if one.name not in STEPS:
            gone(one)
    for step in (step for step in STEPS if (build / step).is_dir()):
        new = kept / f"{step}.new"
        new.mkdir()
        copy(build / step, new / "db")
        # Of what was built, as another run may clear away the copy meanwhile: then it isn't good, and says so when it is taken.
        found = files(build / step)
        (new / "made.json").write_text(json.dumps({"fits": now, "size": sum(size for size, _ in found.values()), "files": found}))
        if (kept / step).exists():
            swap(new, kept / step)
            gone(new)
        else:
            new.rename(kept / step)
    sizes = {}
    for one in kept.iterdir():
        try:
            sizes[one] = json.loads((one / "made.json").read_text())["size"]
        except ODD:
            gone(one)
    for one in sorted(sizes, key=lambda one: (one / "made.json").stat().st_mtime):
        if sum(sizes.values()) > most:
            say(f"{one.name}: removed, for all of it was {sum(sizes.values()) / 1e9:.1f} GB and may be {most / 1e9:.1f}")
            gone(one)
            del sizes[one]
    say(f"{', '.join(sorted(one.name for one in sizes)) or 'nothing'}: {sum(sizes.values()) / 1e9:.1f} GB, and may be {most / 1e9:.1f}")


def room(kept, needs):
    free = shutil.disk_usage(kept).free
    if free < needs * 1024 ** 3 and any([gone(one) for one in kept.iterdir()]):
        say(f"all of it is removed, as less than {needs} GB were free")


def main(what, *more):
    if what == "run" and len(more) > 1 and more[0] in STEPS:
        return run(*more)
    if (what, len(more)) not in (("keep", 0), ("room", 1)):
        raise SystemExit("usage: kept.py run STEP COMMAND.. | keep | room GB")
    # Neither turns a check red.
    try:
        if what == "room":
            room(home(os.environ["KEPT"]), int(more[0]))
        elif why := allowed():
            say(f"nothing, as {why}")
        else:
            keep(home(os.environ["KEPT"]), ROOT / "build/db", fits())
    except ODD as why:
        say(f"{what}: {why}")
    return 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
