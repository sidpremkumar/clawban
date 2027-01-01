#!/usr/bin/env python3
"""What check.sh can tell without Blood: whether the Mac is needed for something else, who depends on whom, and
whether the tests that the map names are there. facts.py busy [check | timed | play | measurement] | deps | map [STEP] | lint
facts.py placed COMMAND.. runs COMMAND, a whole check, once one of this Mac's places for them is free. In a check, facts.py beside COMMAND.. runs a step
that keeps the Mac busy, and facts.py quiet SECONDS COMMAND.. one while no check has such a step. facts.py chosen [--all | --release | --slow | --sanitizers | --base REF] is what check.sh runs,
and facts.py concerns --base REF says whether any of it is needed. facts.py tests test | asan | ubsan [PACKAGE..] runs the tests of those
packages, or all. facts.py left_out STEP: what of a step this macOS doesn't run.
facts.py build [--built] PACKAGE:PROGRAM.. builds programs into build/, or with --built says which of those there are of other code."""
import contextlib
import fcntl
import hashlib
import json
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Outside the worktrees, so that all of them share it. The first place has the name that the one lock had: a branch from then takes that one.
LOCKS = pathlib.Path.home() / "Library/Caches/clawban-blood-trials"
# Main's database, that a check begins from a copy of. Only main's own green run of check.sh --keep (slow.yml) fills it, and nothing writes into it:
# a PR's results reach no other PR. Of the steps that fill a database and read it again: lint begins from a copy of check's, the sanitizers from nothing.
KEPT = pathlib.Path.home() / "Library/Caches/clawban-blood-kept"
KEPT_DBS = ("check", "build", "test-1", "test-2", "test-3")
# Beside them: which group of tests each package was in when they were made, and how long each took (grouped.py PLAN and TIMES).
BESIDE_DBS = ("groups.json", "test-times.json")
# Beside the kept databases, of a green fill that ran all tests: each test's cone, as `blood test --list --json` names it (grouped.py). A PR's check
# that begins from the copy runs only the tests whose cone isn't the same, unless `whole_why` says why all that it reaches run.
CONES = "cones.json"
# What it may come to, and what has to be free beside it then, in GB.
KEPT_GB, KEPT_FREE_GB = 40, 12
# What green PR checks offer main beside what is kept (offer, adopt): the newest this many, and none older than a day.
OFFERS = 2
# How far back on main an offer may be taken from (adopt --behind): so many commits, first parents only.
BEHIND = 100
# The steps of --keep, that fill it.
KEEPS = ("check", "lint", "build", "test")
# Once in so many hours --keep begins from nothing, also where something is kept. Red then, what is kept is thrown away.
FRESH_HOURS = 20
# What one whole check takes, by the runs that places() goes by, and what is left for everything else on the Mac, in GB.
CORES_EACH, MEMORY_EACH, MEMORY_FOR_OTHERS = 10, 18, 12
# What each kind of work can't have beside it. "window" is also for release builds and simulators.
KEEPS_OUT = {
    "window": ("a measurement",),
    # A window that has to answer in time. Next to a sanitizer run it doesn't.
    "play": ("a measurement", "a sanitizer run"),
    "check": ("a measurement",),
    "timed": ("a measurement",),
    "measurement": ("a measurement", "a Blood check", "a sanitizer run"),
}
# The steps of check.sh that only some changes need: the folders and files each one is about. Bar, drain, frame, drop and box build
# parts of `shell`.
ABOUT = {
    "hands": ("scripts/measure", "scripts/drive", "scripts/update", "scripts/facts.py"),
    "bar": ("scripts/bar_test.sh", "shell"),
    "drain": ("scripts/drain_test.sh", "shell"),
    "frame": ("scripts/frame_test.sh", "shell"),
    "drop": ("scripts/drop_test.sh", "shell"),
    "box": ("scripts/drive", "shell", "scripts/not-on-27.txt"),
    "link": ("link",),
    "phone": ("ios/app", "scripts/ios", "../scripts/app-store.sh", "../scripts/testflight.sh"),
    "pack": ("pack", "scripts/pack", "data/engine.blood"),
    "publishing": ("pack", "scripts/pack", "../.github/workflows", "../scripts", "scripts/facts.py", "scripts/check.sh"),
}
# What a change can be about beside blood/: what the tests of `publishing` read.
BESIDE = (".github/workflows", "scripts")
# What tests read outside their own package: a change in there runs those packages' tests.
READS = {"scripts/drive": {"mac"}, "pack/info.sh": {"store"}, "scripts/workshop/fixtures": {"capsules", "learn", "workshop.main", "worlds"}, "../.clawban/workshop.json": {"worlds"}}
# No test reads any of these, but for what READS has. A file that belongs to no package and isn't in here runs all tests.
# Of them, what is text: no test reads it, and no code is built from it, so that a change there leaves the tests to their cones (whole_why).
TEXT = ("docs", "AGENTS.md", "PLAN.md")
UNREAD = ("scripts", "pack", "link", "..", "blood-lint.json", *TEXT)
# What isn't run on macOS 27 and later: STEP NAME, a line each.
NOT_ON_27 = "scripts/not-on-27.txt"
# What `check.sh --release` leaves out: the tests of the app, which a PR's check runs, the sanitizers, which main runs once a day, the iPhone's scripts and the link to it.
NOT_FOR_A_RELEASE = ("test", "asan", "ubsan", "phone", "link")
# What only `check.sh --all` and `--sanitizers` run: next to the other steps these took half an hour more. For a pull request they are named, with the packages
# they would have had.
SANITIZERS = ("asan", "ubsan")
# What a pull request's check leaves to main, unless the pull request changes the step's own scripts (OWN). Three of them the release check runs, as
# they guard updating and coming back after a crash (FOR_A_RELEASE). The others, SLOW, have a run of their own on main after the release (slow.yml,
# check.sh --slow), two at a time, which gives way to any other check, so that neither a PR's tests nor a beta waits for them. A red one names the
# merges since the last green one.
MOVED = ("hands", "bar", "drain", "frame", "drop", "box", "publishing", "pack", "recover", "engine", "mcp", "workshop")
FOR_A_RELEASE = ("publishing", "pack", "recover")
SLOW = tuple(step for step in MOVED if step not in FOR_A_RELEASE)
NOT_FOR_A_PULL = (*SANITIZERS, *MOVED)
# Files of shell/native, with the header that all of them include.
def native(*names):
    return tuple(f"shell/native/{one}" for one in (*names, "shell.h"))


# The programs of box_tests.sh, as its `all` has them.
BOX = ("avatar", "crew", "forge", "medallion", "picture", "place", "slot", "lift", "playhead", "recess", "seam", "opening", "secret", "box", "wave", "ahead", "copy")
OWN = {
    "hands": ("scripts/measure", "scripts/update", "scripts/drive/play.sh", "scripts/drive/play_tests.sh"),
    # Of the four that build parts of shell by themselves and box, also those parts: what each one compiles, with what that includes.
    "bar": ("scripts/bar_test.sh", *native("menu.m", "links.m")),
    "drain": ("scripts/drain_test.sh", *native("app.m", "avatar.m", "composer.m", "crew.m", "flair.m", "forge.m", "medallion.m", "menu.m", "moving.m", "slots.m", "tray.m", "voice.m", "voice_wave.m")),
    "frame": ("scripts/frame_test.sh", *native("frame.m")),
    "drop": ("scripts/drop_test.sh", *native("composer.m")),
    # And what box_tests.sh builds its programs from, and what it leaves out on macOS 27.
    "box": ("scripts/drive/box_tests.sh", "scripts/drive/still.h", *(f"scripts/drive/{one}_tests.m" for one in BOX), "scripts/not-on-27.txt",
            *native("ahead.h", "app.m", "avatar.m", "composer.m", "crew.m", "flair.m", "forge.m", "medallion.m", "menu.m", "moving.m", "opening.m", "page.m", "pick.m", "picture.m",
                    "playhead.m", "recess.m", "slots.m", "tray.m", "voice.m", "voice_wave.m", "web.m")),
    "publishing": ("scripts/pack", "../.github/workflows", "../scripts"),
    "pack": ("scripts/pack/check.sh",),
    "recover": ("scripts/recover",),
    "engine": ("scripts/engine",),
    # And the list of the tools that it gives agents.
    "mcp": ("scripts/mcp", "mcp/tools"),
    "workshop": ("scripts/workshop",),
}
# Of guard, the classes of facts_tests.py that make up repos of their own and read only these (each was tried in a repo that has nothing else of
# blood/). A PR's check that changes none of them runs the others, as `tree`: those read the tree, the packages and this Mac, and take seconds.
# The release check and main's runs have all of guard. REAL are the tests of these classes that read the real tree or Mac all the same.
# Not ../.github: of guard only Phone reads a workflow, and it is in tree; publishing has the tests of the workflows.
GUARD_READS = ("scripts", "pack/toolchain.sh", "../scripts", "workspace.blood")
APART = ("Again", "Placed", "Quiet", "Proofs", "BoxKept", "Kept", "Toolchain", "Cones")
REAL = ("Proofs.test_the_real_steps_that_a_release_runs_are_all_known_and_what_they_read_is_there", "Proofs.test_on_this_mac_all_four_can_be_told")
# The steps that run scripts/STEP/check.sh as `pack` does, and the programs that each of them starts, as PACKAGE:FILE.
# The last one reads what is saved, for the scripts: scripts/store/state.py.
ENGINE = ("engine.rounds:engine-rounds", "engine.trial:engine-trial", "store.rounds:rounds")
PROGRAMS = {"build": ("mac:mac",), "engine": ENGINE, "mcp": (*ENGINE, "mcp.server:clawban-mcp-server", "mcp.bridge:clawban-mcp"), "recover": ("recover.trial:recover-trial", "recover.beside:clawban-guard"),
            "workshop": (*ENGINE, "workshop.main:clawban-workshop")}
# What `blood lint` finds in ours and stays as it is: the full name and the rule, and why. An entry that fits no finding is an error.
ACCEPTED = {
    ("kit.Theme.of", "bool_param_flag"): "the app has one call, with named values, and both bools may be left out",
    ("screens.sent.Sent.fails", "swappable_str_params"): "a key, a reason and two more that most calls leave out: a struct for them would only add lines",
    ("screens.theme.chosen", "bool_param_flag"): "the app has one call, with named values, and the second bool may be left out",
    ("screens.tour.facts", "bool_param_flag"): "the app has one call, with named values",
    ("screens.tour.Glide.turn", "bool_param_flag"): "only the tour calls it, and the second bool is its `still` each time",
    ("screens.command.draw_line", "swappable_str_params"): "the two calls are beside it, and a struct for five words would only add lines",
    ("screens.work.entry", "swappable_str_params"): "a key and the three words of a line, and all its calls are in its own file",
    ("screens.workshop.Screen.focus_proof", "swappable_str_params"): "the app has one call, with each value under the name it has here",
    ("screens.workshop.Screen.take_over", "swappable_str_params"): "the app has two calls, both with the fields of the same name",
    ("screens.workshop.proof_state", "swappable_str_params"): "both calls are in its own file, and it puts each value in the field of its name",
    ("engine.caller.c caches verified CDHash per live (pid, start_time, audit_token) and socket_timeout unblocks stalled recv", "sleep_in_test"): "it looks every 20 ms for the file that a real program leaves",
    ("engine.main.after a start on an older Clawban's folder its tokens and what was said in Rex stay for good, and what came later goes", "sleep_in_test"): "two files need times 20 ms apart, as the disk's own clock gives them",
    ("engine.main.whoever lets go of Rex's events ends the program that tells of them, though somebody waits for its next word", "sleep_in_test"): "it looks every 10 ms whether a real program is up or gone, and gives a waiter 50 ms to begin waiting",
    ("learn.end-to-end live probe on workshop-demo rejects /api/does-not-exist, guarded merge promotes only Proven + snapshot time-travel + file-drift Stale + Clean export", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is",
    ("shell.the watch sees how long the thread is busy and where, and that waiting for something is no silence", "sleep_in_test"): "how long the thread is busy is what it measures, 380 ms in all",
    ("work.LiveChannels F1 regressions: coalesced multi-line reads, >4 KiB dynamic buffer without 1 MiB alloc, and immediate cancel of blocked recv", "sleep_in_test"): "the reader needs 60 ms to begin waiting, and nothing tells that it does",
    ("work.a child that is made just when its program is ended goes too", "sleep_in_test"): "it ends a real program 10 ms into making children, which is what it tests, 12 times",
    ("work.the last words of a program that was ended are read from both streams, however busy the Mac is, and a talking child holds up nobody", "sleep_in_test"): "it looks every 5 ms for the file that a real program leaves, as reading its output would spoil the test",
    ("work.the two streams are read in turn, an exit is told of at once, and the one still open gets every look", "sleep_in_test"): "it looks every 5 ms for the file that a real program leaves, as reading its output would spoil the test",
    ("work.waiting for a line ends in time, and at once when the program is stopped or nobody waits any more", "sleep_in_test"): "the reader needs 50 ms to begin waiting, and nothing tells that it does",
    ("workshop.main.Capsules run beside the loop: orders come back at once, an operation runs once, a frozen id keeps its check, and the end waits for no run", "sleep_in_test"): "it takes the loop's turns 20 ms apart while real runs go on, and counts them",
    ("workshop.main.Learn proposes steps only without a recipe, Probe asks only the routes of the app that booted, and Export keeps the steps that did", "sleep_in_test"): "it looks every 20 ms whether a real server is up, and nothing tells when one is",
    ("workshop.main.ProbeLearn sends nothing to another repo's World, only GET to its own, and a write only to the one route that was picked", "sleep_in_test"): "it looks every 20 ms whether a real server is up, and nothing tells when one is",
    ("workshop.main.an answer that trickles ends at its timeout, and one split inside a letter comes whole", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is",
    ("worlds.both names of the front door open it with the same token and Origin rules, over IPv4 and IPv6, and any other name is refused", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is",
    ("worlds.front door hands the app its own Authorization whole, and never the World's secret", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is",
    ("worlds.front-door reverse proxy rejects unauthenticated/CSRF/DNS-rebinding with 403, captures 5/5 fixture requests via HttpOnly cookie, enforces 20/20 HTTP+SSE+WS races, and leaves 0 leaked sockets", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is",
    ("worlds.live local OTLP receiver refuses unauth with 401 and bad Host with 403, joins exact traceparent from front door, scrubs SQL literals, and leaves 0 leaked sockets", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is; its spans come late too",
    ("worlds.proxy F1 regressions: 70+ SSE client disconnects never hit 503, unconditional auth/cookie stripping, smuggling 400, chunked body, large-header 431, and UTF-8 auth safety", "sleep_in_test"): "it looks every 50 ms whether a real server is up, and nothing tells when one is",
}
# The steps of the plan that a row of the test map may wait for.
STEPS = {"1", "2", "3", "5", "6", "7", "8", "9", "10", "11", "12"}
CODE = {".blood", ".c", ".h", ".m", ".metal", ".py", ".rs", ".sh", ".swift"}


def files():
    """Our own files as git sees them, also new ones."""
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], cwd=ROOT, check=True, capture_output=True, text=True)
    return sorted(f for f in set(listed.stdout.splitlines()) if (ROOT / f).is_file())


def folder_of(pid):
    """The whole path of the folder it works in, or "" when that can't be told."""
    cwd = subprocess.run(["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"], capture_output=True, text=True).stdout
    return cwd.strip().splitlines()[-1].removeprefix("n") if cwd.strip() else ""


def is_ours(path, folder):
    """Whether a measure.sh is the one of this repo, whatever checkout it is in: other projects on this Mac have scripts of that name, and nothing here
    waits for those. FOLDER gives the folder it works in, for a path that doesn't tell. When that can't be told either, it counts as ours."""
    ours = ("blood", "scripts", "measure", "measure.sh")
    if not path.is_absolute():
        at = folder()
        if not at:
            return path.parts == ours[-len(path.parts):]
        path = pathlib.PurePath(os.path.normpath(pathlib.PurePath(at) / path))
    return path.parts[-4:] == ours


def running(listed, me, folder_of):
    """The measurements and checks in a list of "pid parent command" lines.

    Only the script a shell runs counts, not one that is mentioned further on, and never `me` or its parents."""
    processes = {int(pid): (int(parent), command) for pid, parent, command in re.findall(r"^ *(\d+) +(\d+) (.*)$", listed, re.M)}
    ours = set()
    while me in processes and me not in ours:
        ours.add(me)
        me = processes[me][0]
    found = set()
    for pid, (_, command) in processes.items():
        if pid not in ours and re.match(r"(?:\S*/)?blood (?:\S+ )*?test (?:\S+ )*?--(?:asan|ubsan)(?: |$)", command):
            found.add("a sanitizer run")
        script = re.match(r"(?:\S*/)?(?:ba|z)?sh (?:-(?!\S*c)\S+ )*(\S+\.sh)(?: |$)", command)
        if pid in ours or not script and not re.match(r"\S*/usage run ", command):
            continue
        path = pathlib.PurePath(script[1]) if script else None
        if path and path.name == "measure.sh" and not is_ours(path, lambda: folder_of(pid)):
            continue
        if not path or path.name == "measure.sh":
            # A try measures nothing that counts, so nothing has to wait for it.
            found |= set() if " --try" in command else {"a measurement"}
        elif path.name == "check.sh":
            # Others have that name too, so a path that doesn't tell needs the folder the script works in.
            folder = path.parts[-3] if len(path.parts) > 2 else pathlib.PurePath(folder_of(pid)).name
            found |= {"a Blood check"} if folder == "blood" else set()
    return found


def busy(work="window"):
    listed = subprocess.run(["ps", "-axo", "pid=,ppid=,command="], check=True, capture_output=True, text=True).stdout
    found = running(listed, os.getpid(), folder_of)
    return [f"{job} is running on this Mac; try again when it is done" for job in KEEPS_OUT[work] if job in found]


def places(cores=None, memory=None):
    """How many whole checks this Mac has room for at once: see "What may run beside what" in AGENTS.md for where the numbers come from."""
    cores = cores or os.cpu_count()
    memory = memory or os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / 2**30
    return max(2, int(min(cores / CORES_EACH, (memory - MEMORY_FOR_OTHERS) / MEMORY_EACH)))


def places_for(locks=LOCKS, env=None):
    """How many places this Mac's checks go by: CLAWBAN_CHECK_PLACES, or else what the file `places` beside the locks says, or else places().

    What isn't a whole number from 1 to 9999 is passed over."""
    def said():
        yield (os.environ if env is None else env).get("CLAWBAN_CHECK_PLACES", "")
        yield (locks / "places").read_text().strip().partition("\n")[0]
    try:
        for text in said():
            if re.fullmatch(r"0*[1-9][0-9]{0,3}", text.strip()):
                return int(text)
    except (OSError, UnicodeDecodeError):
        pass
    return places()


def lock(at, how, file=None):
    """Opens the file `at`, as number `file` if that is given, and gives the number once it has its lock, or None when that is taken and `how` has LOCK_NB.

    It is a lock of `lockf`'s kind because that stays with this one process: children it leaves behind don't keep it, and the system frees it when
    the process ends in any way."""
    at.parent.mkdir(parents=True, exist_ok=True)
    opened = os.open(at, os.O_RDWR | os.O_CREAT, 0o600)
    if file is not None and file != opened:
        os.dup2(opened, file)
        # Now, as closing it later would give the lock away.
        os.close(opened)
        opened = file
    try:
        fcntl.lockf(opened, how)
        return opened
    except (BlockingIOError, PermissionError):
        os.close(opened)
        return None


def placed(*command, locks=LOCKS, many=None, minutes=50, env=None):
    """Becomes COMMAND, under `nice`, once this process has one of the places.

    The wait is long enough for a whole check on the build Mac, which took 42 minutes. release.yml's limit counts on it.
    COMMAND has the lock open as file 9, whatever else was open, and can close that for what it starts.
    With CLAWBAN_CHECK_FIRST=1 (a release) it goes before the checks that wait with it: they wait while it does. With CLAWBAN_CHECK_GIVES_WAY=FILE (the
    daily sanitizers) its place is anybody's who waits: they write FILE and end its check with TERM, and the place is free once its steps are gone."""
    env = os.environ if env is None else env
    files = [locks / ("check.lock" if n == 1 else f"check-{n}.lock") for n in range(1, (many or places_for(locks, env)) + 1)]
    end, said, ended = time.monotonic() + minutes * 60, None, set()
    first = lock(locks / "first.lock", fcntl.LOCK_EX) if env.get("CLAWBAN_CHECK_FIRST") == "1" else None
    gives_way = env.get("CLAWBAN_CHECK_GIVES_WAY", "")

    ahead = False

    def free():
        nonlocal ahead
        if first is None:
            # A release that waits is first: a place that comes free is its own.
            if ahead := (release := lock(locks / "first.lock", fcntl.LOCK_EX | fcntl.LOCK_NB)) is None:
                return False
            os.close(release)
        return any(lock(at, fcntl.LOCK_EX | fcntl.LOCK_NB, 9) is not None for at in files)
    while not free():
        # A place that is taken this moment may not say yet by whom.
        owners = [at.read_text() or "one that just began" for at in files]
        for owner in owners if not gives_way else ():
            if (way := re.fullmatch(r"process (\d+) in .*, giving way: (/.+)", owner)) and way[1] not in ended:
                ended.add(way[1])
                with contextlib.suppress(OSError):
                    pathlib.Path(way[2]).write_text(f"gave way to process {os.getpid()} in {ROOT}\n".replace(str(pathlib.Path.home()), "~"))
                    os.kill(int(way[1]), signal.SIGTERM)
        owners = "; ".join(owners) + ("; and a release waits, which goes first" if ahead else "")
        if time.monotonic() > end:
            return [f"FAIL  busy: waited {minutes} minutes for one of the {len(files)} places for a Blood check, taken by {owners}"]
        if owners != said:
            print(f"wait  up to {minutes} minutes for one of the {len(files)} places for a Blood check, taken by {owners}", flush=True)
            said = owners
        time.sleep(0.5)
    os.set_inheritable(9, True)
    os.ftruncate(9, 0)
    os.pwrite(9, (f"process {os.getpid()} in {ROOT}".replace(str(pathlib.Path.home()), "~") + (f", giving way: {gives_way}" if gives_way else "")).encode(), 0)
    if first is not None:
        os.close(first)
    # Apply one gentle nice (target 5) without stacking toward 19/20 when already niced.
    cur_nice = os.getpriority(os.PRIO_PROCESS, 0)
    if cur_nice < 5:
        os.nice(5 - cur_nice)
    os.execv(command[0], command)


# How the steps of several checks go beside each other. Those that keep the Mac busy share the lock "busy", and a second run of what was only late has it for
# itself. Whoever wants it takes "turn" first, so a second run waits only for the steps that are already going, and later ones wait for it.
def ran(command):
    """Runs COMMAND, which gets none of the locks, and gives how it ended as a shell does."""
    code = subprocess.run(command).returncode
    return code if code >= 0 else 128 - code


def beside(*command, locks=LOCKS):
    turn = lock(locks / "turn.lock", fcntl.LOCK_SH)
    lock(locks / "busy.lock", fcntl.LOCK_SH)
    os.close(turn)
    sys.exit(ran(command))


def quiet(seconds, *command, locks=LOCKS):
    """Runs COMMAND once no other check builds or tests, for SECONDS at most. Then it fails, or with --anyway before COMMAND it runs all the same."""
    end, anyway = time.monotonic() + float(seconds), command[:1] == ("--anyway",)
    command = command[1:] if anyway else command
    for name in "turn.lock", "busy.lock":
        while lock(locks / name, fcntl.LOCK_EX | fcntl.LOCK_NB) is None:
            if time.monotonic() > end:
                if anyway:
                    print(f"the Mac wasn't free within {float(seconds):.0f} s: it runs all the same", flush=True)
                    sys.exit(ran(command))
                return ["FAIL  not repeated in time: another Blood check still builds or tests"]
            time.sleep(0.5)
    sys.exit(ran(command))


def allowed():
    """The table under "Packages" in AGENTS.md: package -> (packages it may use, whether it may have native code, and those of
    them that are "only for its tests")."""
    rows = re.findall(r"^\| `([\w.]+)` \| ([^|]*) \| (yes|no) \|(.*)", (ROOT / "AGENTS.md").read_text(), re.M)
    names = lambda text: set(re.findall(r"`([\w.]+)`", text))
    only = r"((?:`[\w.]+`(?:, | and )?)+) only for its tests"
    return {name: (names(deps), native == "yes", names(" ".join(re.findall(only, what)))) for name, deps, native, what in rows}


def split_deps(text):
    """The names a manifest has in `test_deps`, and those it has elsewhere."""
    start = re.search(r"\btest_deps:\s*\[", text)
    end, depth = (start.end(), 1) if start else (0, 0)
    while depth and end < len(text):
        depth += {"[": 1, "]": -1}.get(text[end], 0)
        end += 1
    names = lambda part: re.findall(r'\bDep\s*\{\s*name:\s*"([^"]+)"', part)
    return (names(text[start.end():end]), names(text[:start.start()] + text[end:])) if start else ([], names(text))


def unseen_sheet(text):
    """Whether a file covers what is under it without one of kit's sheets."""
    return bool(re.search(r"\bdescribe_dialog\(|\bui\.kit\.(dialog|drawer)\(", text)
                or re.search(r"\bblocks_input: (?!false)", text) and not re.search(r"\bkit\.((plain_)?sheet|question)\(", text))


# What writes a log, a notification or a debug text, or opens the folder of the logs. Who adds a place puts it in one of the two lists.
WRITES = re.compile(r"\.append\([^()]*,|\.Logs\b|\bStdio\.(?:eprint|write_err)|\b(?:NSLog|os_log|syslog)\(|\bfprintf\(stderr|\.Notify \{\s*id:|\bfn Owner\.debug\(|\blast_said\(")
# These may have words that somebody else wrote, and have them from `keys.Redactor`: the whole text first, cut after it.
CLEANED = {"engine/debug.blood", "engine/notices.blood", "engine/traces.blood", "mac/chats.blood", "mac/logs.blood", "rex/audit.blood"}
# These only hand on what was cleaned, open the folder, or have nothing but Clawban's own words.
OWN_WORDS = {"engine/keep.blood", "engine/main/main.blood", "engine/server.blood", "engine/workshop.blood", "files/folder.blood", "graph/originals.blood", "ios/app/PhoneView.m", "mac/demo.blood", "mac/main.blood",
             "mac/window.blood", "mcp/bridge/main.blood", "mcp/serve.blood", "mcp/server/main.blood", "shell/native/app.m", "shell/native/avatar.m", "shell/native/composer.m", "shell/native/voice_wave.m", "store/held.blood", "workshop/main/main.blood"}


def unlisted_writers(texts):
    """What is wrong with the two lists above, by the text of each file of the app."""
    bad = []
    for f, text in texts.items():
        text = re.sub(r"(?<!:)//.*", "", text)
        writes, listed = bool(WRITES.search(text)), f in CLEANED or f in OWN_WORDS
        if writes and not listed:
            bad.append(f"{f}: writes a log, a notification or a debug text. Put what others wrote through keys.Redactor, and the file into CLEANED or OWN_WORDS in scripts/facts.py")
        elif f in CLEANED and not re.search(r"\bredactor\.(?:clean|line)\(|\bsecrets\.(?:clean|line)\(|\bRedactor\.new\(\)\.line\(", text):
            bad.append(f"{f}: is in CLEANED in scripts/facts.py and puts nothing through keys.Redactor")
        elif listed and not writes:
            bad.append(f"{f}: writes no log, notification or debug text any more, so take it out of scripts/facts.py")
    return bad


# What cleans a text, and what shortens one.
CLEANS = r"\b(?:redactor|secrets|Redactor\.new\(\))\.(?:clean|line)\(|\b(?:cleaned|masked|mask|shown)\("
CUTS = re.compile(r"\bfirst_chars\(|\bbase\.cut\(|\bfirst_line\(|\bfloor_char_boundary\(|\bone_line\(.*, *\d+\)|\[\.\.")


def cuts_first(text):
    """Whether something is shortened before the secrets are taken out of it: a cut inside what is cleaned, or one of a service's words."""
    for line in re.sub(r"(?<!:)//.*", "", text).split("\n"):
        for start in re.finditer(rf"{CLEANS}|\bquoted: ", line):
            end, depth = start.end(), 1
            while end < len(line) and depth:
                depth += {"(": 1, ")": -1}.get(line[end], 0)
                end += 1
            if CUTS.search(line, start.end(), end):
                return True
    return False


def runs_as_press(text):
    """Whether native code runs a script in a page by itself. To WebKit that is a press of the user's, after which a page may copy."""
    rest = re.sub(r"^void shell_page_run\([^;{]*\{.*?^\}|^- \(void\)_evaluateJavaScript:[^;{]*;", "", text, flags=re.M | re.S)
    return bool(re.search(r"(evaluate|callAsync)JavaScript", rest))


def unsafe_fs_rep(text):
    """Whether Objective-C code calls NSString/NSURL.fileSystemRepresentation, which throws on long or NUL paths."""
    cleaned = re.sub(r"/\*.*?\*/|//.*", "", text, flags=re.S)
    return bool(re.search(r"\.fileSystemRepresentation\b|\bfileSystemRepresentation\s*\]", cleaned))


def blood_enum_variants(text, name):
    """Ordered variant names of `pub enum NAME { ... }` in a Blood file, or None when absent."""
    cleaned = re.sub(r"//.*", "", text)
    match = re.search(rf"\bpub\s+enum\s+{re.escape(name)}\s*\{{([^}}]*)\}}", cleaned, re.S)
    if not match:
        return None
    return [tok for tok in re.split(r"[\s,]+", match[1].strip()) if tok]


def motion_abi(texts):
    """kit.Motion ordinals match shell.h C enum constants (WAVE_LISTENS..FORGE_LIVE) and Tone count fits in MOVING_TONES (<= 256)."""
    if not texts:
        return []
    moving = texts.get("kit/moving.blood", "")
    tones_text = texts.get("kit/theme/tones.blood", "")
    header = texts.get("shell/native/shell.h", "")
    motions = blood_enum_variants(moving, "Motion")
    tones = blood_enum_variants(tones_text, "Tone")
    if motions is None:
        return ["kit/moving.blood: missing pub enum Motion"]
    if tones is None:
        return ["kit/theme/tones.blood: missing pub enum Tone"]
    match = re.search(r"\benum\s*\{([^}]*\bWAVE_LISTENS\b[^}]*)\}", re.sub(r"//.*", "", header), re.S)
    if not match:
        return ["shell/native/shell.h: missing Motion enum starting at WAVE_LISTENS"]
    consts, value = {}, -1
    for item in match[1].split(","):
        item = item.strip()
        if not item:
            continue
        if "=" in item:
            key, raw = (part.strip() for part in item.split("=", 1))
            value = int(raw, 0)
        else:
            key = item
            value += 1
        consts[key] = value
    expected = (
        ("WAVE_LISTENS", "Listens"),
        ("WAVE_THINKS", "Thinks"),
        ("WAVE_SPEAKS", "Speaks"),
        ("WAVE_SETTLES", "Settles"),
        ("WAVE_LANDS", "Lands"),
        ("FLAIR_MOTIONS", "Drop"),
        ("AVATAR", "Avatar"),
        ("CREW", "Crew"),
        ("MEDALLION", "Medallion"),
        ("MEDALLION_WORKS", "MedallionWorks"),
        ("FORGE", "Forge"),
        ("FORGE_LIVE", "ForgeLive"),
    )
    bad = []
    index_of = {name: i for i, name in enumerate(motions)}
    for c_name, variant in expected:
        if c_name not in consts:
            bad.append(f"shell/native/shell.h: missing {c_name} in Motion enum")
        elif variant not in index_of:
            bad.append(f"kit/moving.blood: missing Motion.{variant} (expected for {c_name})")
        elif consts[c_name] != index_of[variant]:
            bad.append(f"shell/native/shell.h {c_name} ({consts[c_name]}) != kit/moving.blood Motion.{variant} ({index_of[variant]})")
    if "FORGE_LIVE" in consts and consts["FORGE_LIVE"] != len(motions) - 1:
        bad.append(f"kit/moving.blood has {len(motions)} Motion variants, but shell/native/shell.h FORGE_LIVE ends at {consts['FORGE_LIVE']}")
    moving_tones = consts.get("MOVING_TONES")
    if moving_tones is None or moving_tones > 256:
        bad.append(f"shell/native/shell.h: MOVING_TONES must be <= 256 (got {moving_tones})")
    elif len(tones) > moving_tones or len(tones) > 256:
        bad.append(f"kit/theme/tones.blood has {len(tones)} Tone variants, exceeding {min(moving_tones, 256)}")
    return bad


def slot_ranges(texts):
    """Blood's and C's reserved slot starts agree and don't overlap (DROP_SLOTS < MOVING_SLOTS)."""
    if not texts:
        return []
    found = {}
    for file, name, pattern in (
        ("kit/composer/view.blood", "DROPS", r"\bpub const DROPS:\s*u32\s*=\s*(0x[0-9a-fA-F_]+|\d[\d_]*)"),
        ("kit/moving.blood", "MOVING_SLOTS", r"\bpub const MOVING_SLOTS:\s*u32\s*=\s*(0x[0-9a-fA-F_]+|\d[\d_]*)"),
        ("shell/native/shell.h", "C DROP_SLOTS", r"\bDROP_SLOTS\s*=\s*(0x[0-9a-fA-F]+|\d+)"),
        ("shell/native/shell.h", "C MOVING_SLOTS", r"\bMOVING_SLOTS\s*=\s*(0x[0-9a-fA-F]+|\d+)"),
    ):
        match = re.search(pattern, texts.get(file, ""))
        if not match:
            return [f"{file}: missing slot constant {name}"]
        found[name] = int(match[1].replace("_", ""), 0)
    bad = []
    if found["DROPS"] != found["C DROP_SLOTS"]:
        bad.append(f"kit/composer/view.blood DROPS ({found['DROPS']:#x}) != shell/native/shell.h DROP_SLOTS ({found['C DROP_SLOTS']:#x})")
    if found["MOVING_SLOTS"] != found["C MOVING_SLOTS"]:
        bad.append(f"kit/moving.blood MOVING_SLOTS ({found['MOVING_SLOTS']:#x}) != shell/native/shell.h MOVING_SLOTS ({found['C MOVING_SLOTS']:#x})")
    if not (0 < found["DROPS"] < found["MOVING_SLOTS"]) or (found["DROPS"] & found["MOVING_SLOTS"]):
        bad.append(f"DROPS ({found['DROPS']:#x}) overlaps or is not below MOVING_SLOTS ({found['MOVING_SLOTS']:#x})")
    return bad


def deps():
    table, bad = allowed(), []
    if not table:
        bad.append("AGENTS.md has no table of packages")
    for manifest in (f for f in files() if pathlib.PurePath(f).name == "package.blood"):
        text = re.sub(r"//.*", "", (ROOT / manifest).read_text())
        name = re.search(r'Package\s*\{\s*name:\s*"([^"]+)"', text)
        tests, product = split_deps(text)
        used = product + tests
        if not name or len(used) != len(re.findall(r"\bDep\s*\{", text)):
            bad.append(f"{manifest}: name must come first in Package and in every Dep")
        elif name[1] not in table:
            bad.append(f"{manifest}: {name[1]} is not in the table of packages in AGENTS.md")
        else:
            may, native, only = table[name[1]]
            bad += [f"{manifest}: {name[1]} may not depend on {d}" for d in used if d not in may]
            bad += [f"{manifest}: {d} is only for the tests of {name[1]}, so it belongs in test_deps" for d in product if d in only]
            if not native and "c_sources" in text:
                bad.append(f"{manifest}: {name[1]} may not have native code")
    # Blood mixes in linear light, where a thinned colour comes out far too strong: see `kit.Srgb` in AGENTS.md.
    own = tuple(f"{name.replace('.', '/')}/" for name in table)
    bad += [f"{f}: draw see-through colours with Theme.laid, not scale_alpha" for f in files()
            if f.startswith(own) and f.endswith(".blood") and "scale_alpha(" in (ROOT / f).read_text()]
    # The window asks `kit.sheets` whether a sheet is open, before an agent or a key takes the user elsewhere.
    bad += [f"{f}: draw what covers the window with kit.sheet or kit.plain_sheet, or kit.sheets misses it" for f in files()
            if f.startswith(own) and f.endswith(".blood") and not f.startswith(("kit/", "scripts/")) and not is_test(f) and unseen_sheet((ROOT / f).read_text())]
    bad += unlisted_writers({f: (ROOT / f).read_text() for f in files() if f.startswith(own) and f.endswith((".blood", ".c", ".m")) and not f.startswith("scripts/") and not is_test(f)})
    bad += [f"{f}: take the secrets out before a text is shortened, with base.start_of or base.end_of" for f in files()
            if f.startswith(own) and f.endswith(".blood") and not is_test(f) and cuts_first((ROOT / f).read_text())]
    bad += [f"{f}: run a script in a page with shell_page_run, or the page may copy without a press" for f in files()
            if f.startswith("shell/") and runs_as_press((ROOT / f).read_text(errors="replace"))]
    slot_files = ("kit/composer/view.blood", "kit/moving.blood", "shell/native/shell.h")
    bad += slot_ranges({f: (ROOT / f).read_text() for f in slot_files if f in set(files())})
    motion_files = ("kit/moving.blood", "kit/theme/tones.blood", "shell/native/shell.h")
    all_files = set(files())
    bad += motion_abi({f: (ROOT / f).read_text() for f in motion_files if f in all_files})
    bad += [f"{f}: use getFileSystemRepresentation:maxLength:, not fileSystemRepresentation (which throws on long or NUL paths)" for f in files()
            if f.endswith((".m", ".h")) and not f.startswith("scripts/") and not is_test(f) and unsafe_fs_rep((ROOT / f).read_text(errors="replace"))]
    bad += [f"{f}: only ios/host.blood and tests may name the made-up engine" for f in files()
            if re.fullmatch(r"ios/(?!host|made_up).*(?<!_tests)\.blood", f) and "made_up." in (ROOT / f).read_text()]
    bad += [f"{f}: std.crypto is forbidden in the workspace" for f in files()
            if f.endswith(".blood") and "std.crypto" in (ROOT / f).read_text()]
    # Stripped blood_cluster_core must stay pure: no pg/http/otel/tls/PubSubHub or implicit clocks.
    for f in files():
        if f.startswith("third_party/blood_cluster_core/") and f.endswith(".blood"):
            text = re.sub(r"//.*", "", (ROOT / f).read_text())
            for banned in (r"\bpg\.", r"\bhttp\.", r"\botel\b", r"\btls\b", r"\bPubSubHub\b", r"\bstd\.sys\.Clock\b", r"\bstd\.sys\.Net\b"):
                if re.search(banned, text):
                    bad.append(f"{f}: stripped blood_cluster_core forbids {banned}")
    # Raw wf: writes are forbidden outside the opaque redact/store workflow boundary (and tests).
    wf_writers = {"redact/workflow.blood", "store/workflow_db.blood", "store/app_db.blood", "store/import.blood"}
    raw_wf_write = re.compile(r'\b(?:put_text|PutJson|put_json)\s*\(\s*"wf:|\bChange\s*\{[^}]*key\s*:\s*"wf:')
    for f in files():
        if f.endswith(".blood") and not is_test(f) and f not in wf_writers:
            text = re.sub(r"//.*", "", (ROOT / f).read_text())
            if raw_wf_write.search(text):
                bad.append(f"{f}: raw wf: writes are forbidden; construct redact.CleanWorkflowRecord instead")
    return bad + vendored()


def vendored():
    """What is wrong with the code of others under third_party/: each has its license, and the commit it was taken from."""
    bad = []
    for name in sorted({pathlib.PurePath(f).parts[1] for f in files() if f.startswith("third_party/") and len(pathlib.PurePath(f).parts) > 2}):
        at = ROOT / "third_party" / name
        if not (at / "LICENSE").is_file():
            bad.append(f"third_party/{name}: missing LICENSE")
        if not (at / "UPSTREAM.md").is_file() or not re.search(r"\b[0-9a-f]{40}\b", (at / "UPSTREAM.md").read_text()):
            bad.append(f"third_party/{name}: UPSTREAM.md must exist and name a pinned 40-hex commit SHA")
    return bad


def lies_in(file, place):
    return file == place or file.startswith(place + "/")


def packages():
    """The workspace's: name -> (folder, whether it has native code, what it is built from, what only its tests need)."""
    members = re.search(r"members:\s*\[(.*?)\]", (ROOT / "workspace.blood").read_text(), re.S)
    found = {}
    for folder in re.findall(r'"([^"]+)"', members[1]):
        text = re.sub(r"//.*", "", (ROOT / folder / "package.blood").read_text())
        tests, product = split_deps(text)
        found[re.search(r'\bname:\s*"([^"]+)"', text)[1]] = (folder, bool(re.search(r"\bffi:", text)), product, tests)
    return found


def used_by(*names, have):
    """These packages and each that they use, but for what only tests need."""
    built, more = set(), list(names)
    while more:
        one = more.pop()
        if one in have and one not in built:
            built.add(one)
            more += have[one][2]
    return built


def used_by_tests(*names, have):
    """These packages and every package their product code or tests depend on transitively."""
    if not names:
        return set(have)
    roots = set(names)
    for name in names:
        if name in have:
            roots |= set(have[name][3])
    return used_by(*roots, have=have)


def made_of(name, have):
    """The code that a program is built from: its package's, and that of each it uses. Tests aren't in it. What Blood itself has is named with its version."""
    built = used_by(name, have=have)
    code = hashlib.sha256()
    for f in ["workspace.blood", "package.lock", *files()]:
        if (ROOT / f).is_file() and (owner(f, have) in built or f in ("workspace.blood", "package.lock")) and not f.endswith("_tests.blood"):
            code.update(f"{f} {hashlib.sha256((ROOT / f).read_bytes()).hexdigest()}\n".encode())
    return code.hexdigest()


def build(*args):
    """Each is PACKAGE:FILE, or a step of PROGRAMS for all of its. Beside each program lies what it was built from. The file's time says nothing: Blood leaves a program alone that would come out the same."""
    have, bad = packages(), []
    for name, to in dict.fromkeys(tuple(one.split(":")) for arg in args if arg != "--built" for one in PROGRAMS.get(arg, (arg,))):
        program, note = ROOT / "build" / to, ROOT / "build" / f"{to}.made-of"
        if name not in have:
            return [f"FAIL  {name} is no package of the workspace"]
        # Before it is built: what is changed meanwhile may not be in it.
        code = made_of(name, have)
        if "--built" in args:
            if not program.is_file() or not note.is_file() or note.read_text() != code:
                bad.append(f"FAIL  build/{to} isn't built from the code that is here now, so it would show nothing: run this without --built")
            continue
        (ROOT / "build/db").mkdir(parents=True, exist_ok=True)
        note.unlink(missing_ok=True)
        if subprocess.run(["blood", "--db", "build/db/build", "build", f"{name}.main", "-o", f"build/{to}"], cwd=ROOT, stdin=subprocess.DEVNULL).returncode:
            return [f"FAIL  {name} doesn't build"]
        note.write_text(code)
    return bad


def changed(base, head=None):
    """What differs from where this branch left `base`, also what isn't committed. None when that can't be told, or when it is
    another Blood, which can change everything. With HEAD, a commit: what it changed since it left `base`, and nothing else."""
    git = lambda *args: subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    toolchain = lambda text: re.search(r'toolchain:\s*"[^"]*"', text)[0]
    try:
        start = git("merge-base", head or "HEAD", base).strip()
        now = git("show", f"{head}:./workspace.blood") if head else (ROOT / "workspace.blood").read_text()
        if toolchain(git("show", f"{start}:./workspace.blood")) != toolchain(now):
            return None
        upto = [start, head] if head else [start]
        beside = [f"../{f}" for f in git("diff", "--name-only", "--no-renames", *upto, "--", *(f":/{one}" for one in BESIDE)).splitlines()]
        return sorted({*beside, *git("diff", "--name-only", "--no-renames", "--relative", *upto).splitlines(), *([] if head else git("ls-files", "-o", "--exclude-standard").splitlines())})
    except (subprocess.CalledProcessError, OSError, TypeError):
        return None


def reached(base, heads):
    """What the PRs at HEADS changed since they left `base`, all together, for a check that runs only what they reach. None when that can't be told."""
    files = set()
    for head in heads:
        if (mine := changed(base, head)) is None:
            return None
        files |= set(mine)
    return sorted(files)


def owner(file, have):
    """The package that a file belongs to."""
    return max((name for name in have if lies_in(file, have[name][0])), key=lambda name: len(have[name][0]), default=None)


def strangers(files, have):
    """Code that no package and no script has, so nobody knows what it changes. `vendored` looks at the code of others."""
    return [f for f in files if pathlib.PurePath(f).suffix in CODE and not owner(f, have) and not any(lies_in(f, k) for k in (*UNREAD, "third_party", "workspace.blood"))]


def tested(files, have):
    """The packages whose tests a change of `files` can break: product deps propagate transitively, while test_deps trigger only 1 hop. [] is all of them, None is none."""
    if NOT_ON_27 in files or any(not owner(f, have) and not any(lies_in(f, k) for k in UNREAD) for f in files):
        return []
    prod = {owner(f, have) for f in files} - {None}
    while more := {name for name in have if name not in prod and prod & set(have[name][2])}:
        prod |= more
    reach = set(prod) | {name for name in have if prod & set(have[name][3])}
    for place, names in READS.items():
        if any(lies_in(f, place) and not owner(f, have) for f in files):
            reach |= names
    return sorted(reach) or None


def choose(files, have):
    """The steps that a change of `files` needs, or all for None: name -> its packages, or none for all of them. And the others,
    with why not."""
    every = {name: [] for name in ("check", "lint", "test", "asan", "ubsan", *ABOUT, *PROGRAMS)}
    if files is None:
        return every, {}
    touched = {owner(f, have) for f in files} - {None}
    native = sorted(name for name in touched if have[name][1])
    left = {} if native else dict.fromkeys(("asan", "ubsan"), "no package with native code changed")
    left |= {step: f"nothing changed in {' or '.join(about)}" for step, about in ABOUT.items() if not any(lies_in(f, a) for f in files for a in about)}
    names = {"asan": native, "ubsan": native, "test": tested(files, have)}
    if names["test"] is None:
        left["test"] = "nothing changed that a test is about"
    if all(f.startswith("../") for f in files):
        left |= dict.fromkeys(("check", "lint"), "nothing changed in blood/")
    for step, more in PROGRAMS.items():
        if not touched & used_by(*(one.split(":")[0] for one in more), have=have) and not any(lies_in(f, f"scripts/{step}") for f in files):
            left[step] = "nothing changed that it builds"
    return {step: names.get(step, []) for step in every if step not in left}, left


def base_of(args):
    return args[args.index("--base") + 1] if "--base" in args else "origin/main"


def concerns(*args):
    """Whether anything changed that Blood's check is about. When that can't be told, yes."""
    print("no" if changed(base_of(args)) == [] else "yes")
    return []


def not_on_27():
    """What the list has: (step, name) each."""
    return [tuple(line.split(" ", 1)) for line in (ROOT / NOT_ON_27).read_text().splitlines() if line and not line.startswith("#")]


def is_27():
    return int(subprocess.run(["sw_vers", "-productVersion"], check=True, capture_output=True, text=True).stdout.split(".")[0]) >= 27


def left_out(step):
    print("\n".join(name for of, name in not_on_27() if of == step and is_27()))
    return []


def without(command, wanted, out):
    """These test files, but in place of one that has a test of `out` its others by name, for `command` with more of them behind. It names what it leaves out. When it can't tell, that as a text."""
    asks = []
    for f in wanted:
        if not any(f'test "{name.split(".", 1)[1]}"' in (ROOT / f).read_text() for name in out):
            asks.append(f)
            continue
        listed = subprocess.run([*command, "--list", f], cwd=ROOT, capture_output=True, text=True).stdout
        there = re.findall(r"^(\S.*) \(depth \d+, \w+\) \w+$", listed, re.M)
        if not out & set(there):
            return f"FAIL  {f}: which tests it has can't be told"
        for name in sorted(out & set(there)):
            print(f"left  {name}: not run on macOS 27", flush=True)
        asks += [name for name in there if name not in out]
    return asks


def tests(kind, *names):
    """Becomes `blood test` for the tests of these packages, or all. What this macOS doesn't run isn't asked for, and is named."""
    have, out = packages(), {name for step, name in not_on_27() if step == "test" and is_27()}
    command = ["blood", "--db", f"build/db/{kind}", "test", *([] if kind == "test" else [f"--{kind}"])]
    if names or out:
        # By file: some packages have the name of something else, too.
        wanted = without(command, [f for f in files() if f.endswith("_tests.blood") and (owner(f, have) in names if names else owner(f, have))], out)
        if isinstance(wanted, str):
            return [wanted]
        if not wanted:
            print("these packages have no tests of their own")
            return []
        command += ["--all-reaching", *wanted]
    os.chdir(ROOT)
    os.execvp(command[0], command)


def chosen(*args):
    """For check.sh: "run STEP PACKAGES.." and "left STEP: WHY", a line each."""
    base = base_of(args)
    have, files = packages(), None
    if not {"--all", "--release", "--sanitizers", "--slow", "--keep"} & set(args):
        # --of SHA: what a PR's own files choose, for ci-bundle.sh. CLAWBAN_CHECK_REACH: only what those PRs reach, when they were taken out of a
        # bundle in which all else passed (ci-bundle.sh): what they don't reach is what it was there.
        reach = os.environ.get("CLAWBAN_CHECK_REACH", "").split() if "--base" in args else []
        if "--of" in args:
            files = changed(base, args[args.index("--of") + 1])
        elif reach:
            files = reached(base, reach)
            if files is not None:
                print(f"note only what {', '.join(one[:7] for one in reach)} reach runs: they were taken out of a bundle in which all else passed")
        else:
            files = changed(base)
        if files is None:
            print(f"note everything runs: what changed against {base} can't be told")
        elif new := strangers(files, have):
            print(f"note everything runs: no package has {', '.join(new)}")
            files = None
    run, left = choose(files, have)
    if "--sanitizers" in args:
        run = {step: run[step] for step in SANITIZERS if step in run}
        left["all but the sanitizers"] = "the daily run on main runs only them, of all packages"
    elif "--slow" in args:
        # Of the programs, only those that these steps start: the app is the release check's.
        left |= {step: "the release check runs it" if step in ("check", "lint", "build") else "a PR's check or the daily run has it" for step in run if step not in MOVED}
        left |= {step: "the release check runs it" for step in FOR_A_RELEASE if step in run}
        run = {step: names for step, names in run.items() if step in SLOW}
        print("after", *(step for step in SLOW if step in run))
    elif "--keep" in args:
        left |= {step: "--keep fills main's database: check, lint, the build and the tests" for step in run if step not in KEEPS}
        run = {step: names for step, names in run.items() if step in KEEPS}
    elif "--release" in args:
        left |= {step: "the release job doesn't run it: a PR's check has the tests, the daily run the sanitizers" if step not in ("phone", "link") else "a PR that changes what it is about checks it" for step in NOT_FOR_A_RELEASE if run.pop(step, None) is not None}
        left |= {step: "main's run of the slow steps has it, after the release" for step in SLOW if run.pop(step, None) is not None}
    elif "--all" not in args:
        left |= {step: f"a pull request's check doesn't run the sanitizers, only --all does; for {' '.join(names) or 'all packages'}" for step in SANITIZERS if (names := run.pop(step, None)) is not None}
        # What can't be told runs: then all of them.
        mine = lambda step: files is None or any(lies_in(f, about) for f in files for about in OWN[step])
        where = lambda step: "main's release check runs it" if step in FOR_A_RELEASE else "main's run of the slow steps has it"
        said = lambda step: " or ".join(OWN[step] if len(OWN[step]) < 5 else (OWN[step][0], f"the {len(OWN[step]) - 1} other files it is built from (OWN)"))
        left |= {step: f"{where(step)}, and nothing changed in {said(step)}" for step in MOVED if step in run and not mine(step)}
        run = {step: names for step, names in run.items() if step not in left}
        if files is not None and not any(lies_in(f, one) for f in files for one in GUARD_READS):
            left["guard"] = f"a PR's check runs those of its tests that read the tree (tree), and nothing changed in {' or '.join(GUARD_READS)}, which the others read"
            run["tree"] = []
    for step, names in run.items():
        print("run", step, *names)
    for step, why in left.items():
        print(f"left {step}: {why}")
    here = is_27()
    for step, name in not_on_27():
        print(f"{'left' if here else 'note'} {step}: not run on macOS 27{'' if here else ', but here'}: {name}")
    return []


def is_test(f):
    return bool(re.fullmatch(r"scripts/.*|.*_tests\.blood|.*Tests\.swift", f))


def test_map(closing=None):
    """Reads the tables of docs/test-map/*.md, whose README has their form. With a step, also lists what still waits for it.

    The left side is a record of what the older app checked. Ours, on the right, have to be there."""
    bad, rows, waived, later = [], 0, 0, 0
    if closing and closing not in STEPS:
        bad.append(f"the plan has no step {closing} to wait for")
    for page in sorted((ROOT / "docs/test-map").glob("*.md")):
        if page.name == "README.md":
            continue
        for left, right in re.findall(r"^\| (`.*?) \| (.*) \|$", page.read_text(), re.M):
            rows += 1
            names = re.findall(r"`([^`]+)`", left)
            if len(names) != 2:
                bad.append(f"{page.name}: {left}: wanted `file` `test`")
                continue
            if re.match(r"not covered: \S", right):
                waived += 1
                continue
            if waits := re.match(r"later: step (\d+): \S", right):
                later += 1
                if waits[1] not in STEPS:
                    bad.append(f"{page.name}: {names[1]}: the plan has no step {waits[1]} to wait for")
                elif waits[1] == closing:
                    bad.append(f"{page.name}: {names[1]} still waits for step {closing}")
                continue
            covers = re.findall(r'`([^`]+_tests\.blood)`((?:,? "[^"]+")+)', right)
            cases = re.findall(r"`(scripts/drive/cases/[^`]+)`", right)
            if not covers and not cases:
                bad.append(f"{page.name}: {names[1]}: names no Blood test, no reason and no later step")
            for file, tests in covers:
                there = (ROOT / file).read_text() if (ROOT / file).is_file() else ""
                bad += [f"{page.name}: no test {t} in {file}" for t in re.findall('"[^"]+"', tests) if f"test {t}" not in there]
            bad += [f"{page.name}: no case {c}" for c in cases if not (ROOT / c).is_file()]
    print(f"{rows} tests of the older app mapped, {later} of them for a later step, {waived} never covered")
    return bad


def lint():
    """Reads `blood --json lint` from standard input. It also reports on Blood's own packages, which aren't ours to mend: ours
    are all in the table, wherever they lie. A warning ends `blood lint` with an error, so without one of ours it is named too."""
    said = json.load(sys.stdin)
    found = said.get("findings")
    if found is None or said.get("errors"):
        return ["blood lint gave no findings; see check"]
    table, gone = allowed(), set(ACCEPTED) - {(f["def_name"], f["rule"]) for f in found}
    found = [f for f in found if (f["def_name"], f["rule"]) not in ACCEPTED]
    # A package's own name can have dots in it, and so can a test's.
    ours = [f for f in found if any(f["def_name"].startswith(f"{name}.") for name in table)]
    return [f"{f['def_name']}: {f['rule']}: {f['message']}" for f in ours or found if f in ours or f["severity"] == "warning"] + [
        f"{name}: {rule}: lint doesn't find that any more, so take it out of ACCEPTED in facts.py" for name, rule in sorted(gone)]



def ticks():
    """All cores' time since the Mac started, in ticks: user, system, idle and niced, as macOS counts it (HOST_CPU_LOAD_INFO). check.sh reads them
    as each step begins and ends: what the Mac did meanwhile, and how much of it was niced, as our checks are."""
    import ctypes
    system = ctypes.CDLL("/usr/lib/libSystem.dylib")
    info, count = (ctypes.c_uint * 4)(), ctypes.c_uint(4)
    if system.host_statistics(system.mach_host_self(), 3, info, ctypes.byref(count)) != 0:
        info = [0, 0, 0, 0]
    print(" ".join(str(one) for one in info))
    return []


# A fixed small piece of work for one core: the same each time, so that what it takes says how fast this check's programs get on now.
WORK = "import time; a, b = time.perf_counter(), time.process_time(); sum(i * i for i in range(1_500_000)); print(time.perf_counter() - a, time.process_time() - b)"


def sdk():
    """The version of the SDK that clang takes by itself, as it says it. Where it says none, macOS's from xcrun. (Without --sdk, xcrun fails on the build Mac.)"""
    told = subprocess.run(["clang", "-###", "-x", "c", "-c", "/dev/null"], check=True, capture_output=True, text=True).stderr
    if found := re.search(r'"-target-sdk-version=([0-9.]+)"', told):
        return found[1]
    return subprocess.run(["xcrun", "--sdk", "macosx", "--show-sdk-version"], check=True, capture_output=True, text=True).stdout.strip()


def world():
    """What a step's result hangs on beside the files: which Blood, macOS, clang and SDK. toolchain.sh, which is in the tree, takes only the Blood with its
    checksum. Proofs (proofs.py) and what is kept hang on it. The error names each that can't be told, and no path, as it stands in a public log."""
    says = lambda *command: subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip().partition("\n")[0]
    asks = {"Blood": lambda: says("blood", "--version"), "macOS": lambda: says("sw_vers", "-buildVersion"), "clang": lambda: says("clang", "--version"), "SDK": sdk}
    parts, unknown = [], []
    for what, ask in asks.items():
        try:
            parts.append(ask())
            why = "" if parts[-1] else "it says nothing"
        except subprocess.CalledProcessError as error:
            why = f"{error.cmd[0]} ended with {error.returncode}"
        except OSError as error:
            why = type(error).__name__
        if why:
            unknown.append(f"{what} ({why})")
    if unknown:
        raise ValueError(f"can't be told: {', '.join(unknown)}")
    return parts


def kept_key():
    """What a kept database is of: world(), and the processor. Of another, a check begins from nothing. ValueError when any of it can't be told."""
    return "kept 2\n" + "\n".join([*world(), os.uname().machine]) + "\n"


def began(whose, name="fresh"):
    """When the line of kept databases that WHOSE (what is kept, or build/db with "began") is of last began from nothing, in seconds since 1970;
    0 when that can't be told."""
    try:
        return int((whose / name).read_text())
    except (OSError, ValueError):
        return 0


def whole_why(base, have=None, outside=None, scope=None):
    """Why a PR's check runs every test that it reaches, and not only those whose cone isn't main's: "" when none. A cone is the code that a test
    reaches, not what it reads, links or is built with, so workspace build files or manifest/native/read files in `scope`'s closure run them all.
    Unrelated non-.blood changes (e.g. ios/app/*, scripts/docs outside READS, or native/manifest files of packages outside `scope`) do not."""
    have = have or packages()
    files = changed(base)
    if files is None:
        return "what changed can't be told"
    if outside is None:
        try:
            start = subprocess.run(["git", "merge-base", "HEAD", base], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()
            outside = subprocess.run(["git", "diff", "--name-only", "--no-renames", start, "--", ":/", ":!/blood"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.splitlines()
            # Of what is untracked, only scripts/ and .github count, as for the proofs: the build Mac's checkouts keep what older apps left elsewhere.
            outside += subprocess.run(["git", "ls-files", "-o", "--exclude-standard", "--full-name", "--", ":/scripts", ":/.github"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.splitlines()
        except (subprocess.CalledProcessError, OSError):
            return "what changed outside blood/ can't be told"
    closure = used_by_tests(*scope, have=have) if scope else set(have)
    scope_set = set(scope) if scope else set(have)
    for f in files:
        name = pathlib.PurePath(f).name
        if f in ("workspace.blood", "package.lock", "pack/toolchain.sh", NOT_ON_27):
            return f"{f} changed"
        # TEXT is text, and ios/app is Xcode-only (not built or read by Blood tests).
        if f.startswith("../") or any(lies_in(f, one) for one in TEXT) or lies_in(f, "ios/app"):
            continue
        pkg = owner(f, have)
        if pkg is not None:
            if name == "package.blood":
                if pkg in closure:
                    return f"{f} changed"
                continue
            if f.endswith(".blood"):
                continue
            if pkg in closure:
                return f"{f} changed, which isn't Blood code: a test may build it, link it or read it"
            continue
        if f.endswith(".blood"):
            continue
        read_by = set().union(*(readers for place, readers in READS.items() if not place.startswith("../") and lies_in(f, place)))
        if read_by:
            if scope_set & read_by:
                return f"{f} changed, which isn't Blood code: a test may build it, link it or read it"
            continue
        if any(lies_in(f, one) for one in UNREAD):
            continue
        return f"{f} changed, which isn't Blood code: a test may build it, link it or read it"
    for f in outside:
        read_by = set().union(*(readers for place, readers in READS.items() if place.startswith("../") and lies_in(f, place.removeprefix("../"))))
        if read_by and (scope_set & read_by):
            return f"{f} changed, outside blood/: a test may read it"
    return ""


def coned(cones):
    """What take, keep, offer and adopt say of the cones that came with a database."""
    return f"the cones of {len(cones)} tests" if isinstance(cones, dict) and cones else "no cones"


def take(at=KEPT, into=None, key=None, fresh_hours=None):
    """Copies main's kept database into build/db, each part that isn't there yet, by `cp -c`. With nothing kept, one of another Blood or macOS, or one
    that isn't whole, the check begins from nothing, as before; with FRESH_HOURS (--keep) also when the line of what is kept began from nothing longer
    ago than that. It never fails a check, and it writes nothing where it is kept. build/db/began says, for keep(), when its line began from nothing."""
    at, into, key = pathlib.Path(at), pathlib.Path(into or ROOT / "build/db"), key or kept_key()
    into.mkdir(parents=True, exist_ok=True)
    (into / "began").write_text(f"{int(time.time())}\n")
    if not (at / "now").is_symlink():
        print("from nothing: nothing is kept")
        return []
    held = lock(at / "lock", fcntl.LOCK_SH)
    try:
        whose = at / os.readlink(at / "now")
        hours = (time.time() - began(whose)) / 3600
        # How long each package took, also for a check that begins from nothing: main's fill then splits its groups by it. The groups themselves
        # come only with the databases that were made with them.
        for name in BESIDE_DBS:
            (into / name).unlink(missing_ok=True)
        if (whose / BESIDE_DBS[1]).is_file():
            shutil.copyfile(whose / BESIDE_DBS[1], into / BESIDE_DBS[1])
        why = ("what is kept isn't whole" if not (whose / "whole").is_file() else
               "what is kept is of another Blood or macOS" if not (whose / "key").is_file() or (whose / "key").read_text() != key else
               f"once in {fresh_hours} hours main's check begins from nothing, and what is kept began so {span(hours * 3600)} ago" if fresh_hours and hours > fresh_hours else "")
        if why:
            print(f"from nothing: {why}")
            return []
        (into / "began").write_text(f"{began(whose)}\n")
        into.mkdir(parents=True, exist_ok=True)
        taken = [name for name in KEPT_DBS if (whose / "db" / name).is_dir() and not (into / name).exists()]
        for name in taken:
            if subprocess.run(["cp", "-cRp", whose / "db" / name, into / name]).returncode:
                for one in taken:
                    shutil.rmtree(into / one, ignore_errors=True)
                print("from nothing: what is kept couldn't be copied")
                return []
        if (whose / BESIDE_DBS[0]).is_file():
            shutil.copyfile(whose / BESIDE_DBS[0], into / BESIDE_DBS[0])
        head, hours = (whose / "whole").read_text().strip(), (time.time() - (whose / "whole").stat().st_mtime) / 3600
        # Its cones, for grouped.py, with the head they are of.
        (into / CONES).unlink(missing_ok=True)
        cones = {}
        try:
            cones = json.loads((whose / CONES).read_text())["cones"]
            (into / CONES).write_text(json.dumps({"head": head, "cones": cones}))
        except (OSError, ValueError, KeyError, TypeError):
            pass
        print(f"from main's database of {head[:9]}, kept {hours:.0f} h ago: {' '.join(taken) or 'nothing that is not here'}; {coned(cones)}")
    finally:
        os.close(held)
    return []


def room(of, have, at, most_gb, free_gb):
    """How big HAVE of OF are, in GB, and why they may not be put beside what is kept at AT, or "": over MOST_GB, or less than FREE_GB free beside."""
    gb = sum(int(subprocess.run(["du", "-sk", of / name], stdout=subprocess.PIPE, text=True).stdout.split()[0]) for name in have) / 1048576
    free = shutil.disk_usage(at).free / 2**30
    if gb > most_gb or free < gb + free_gb:
        return gb, f"it is {gb:.1f} GB, and {most_gb} GB at most may be kept, with {free_gb} GB free beside it; {free:.0f} GB are free"
    return gb, ""


def staged(of, have, into, key):
    """A copy of HAVE of OF, by `cp -c`, in a new folder new.* in INTO, with the key it is of and when its line began from nothing. Whoever made
    it renames it when it is whole; a run that was killed leaves it, and made_now takes it away a day later."""
    new = pathlib.Path(tempfile.mkdtemp(prefix="new.", dir=into))
    try:
        (new / "db").mkdir()
        for name in have:
            subprocess.run(["cp", "-cRp", of / name, new / "db" / name], check=True)
        for name in BESIDE_DBS:
            if (of / name).is_file():
                shutil.copyfile(of / name, new / name)
        (new / "key").write_text(key)
        (new / "fresh").write_text(f"{began(of, 'began') or int(time.time())}\n")
    except BaseException:
        shutil.rmtree(new, ignore_errors=True)
        raise
    return new


def made_now(at, one, name):
    """ONE becomes what is kept at AT, as NAME, in one step under the lock that a check's copy holds; the one before goes, and what a run that was
    killed left over a day ago. It returns where it now is."""
    held = lock(at / "lock", fcntl.LOCK_EX)
    try:
        done = at / name
        one.rename(done)
        (at / "now.new").unlink(missing_ok=True)
        os.symlink(done.name, at / "now.new")
        os.replace(at / "now.new", at / "now")
        for other in at.iterdir():
            if other.name.startswith("kept.") and other != done or other.name.startswith("new.") and time.time() - other.stat().st_mtime > 86400:
                shutil.rmtree(other, ignore_errors=True)
    finally:
        os.close(held)
    return done


def keep(head, at=KEPT, of=None, key=None, most_gb=KEPT_GB, free_gb=KEPT_FREE_GB):
    """For check.sh --keep, when all of it passed on main at HEAD: build/db's parts of KEPT_DBS, by `cp -c`, in the place of what was kept. That is
    replaced at once, under the lock that a check's copy holds while it copies; a run that was killed meanwhile leaves no half of it there. Bigger
    than MOST_GB, or with less than FREE_GB free beside it, nothing is kept, and the one before stays."""
    at, of, key = pathlib.Path(at), pathlib.Path(of or ROOT / "build/db"), key or kept_key()
    have = [name for name in KEPT_DBS if (of / name).is_dir()]
    if not re.fullmatch(r"[0-9a-f]{40}", head) or not have:
        return [f"nothing to keep of {head!r}: build/db has none of {', '.join(KEPT_DBS)}"]
    at.mkdir(parents=True, exist_ok=True)
    gb, short = room(of, have, at, most_gb, free_gb)
    if short:
        print(f"not kept: {short}")
        return []
    new = staged(of, have, at, key)
    try:
        (new / "whole").write_text(head + "\n")
        # The cones of all tests, which grouped.py wrote when all passed.
        if cones := ran_cones(of, head=head):
            (new / CONES).write_text(json.dumps({"cones": cones}))
        made_now(at, new, f"kept.{head[:12]}.{os.getpid()}")
    except BaseException:
        shutil.rmtree(new, ignore_errors=True)
        raise
    print(f"kept: {' '.join(have)} of {head[:9]}, {gb:.1f} GB; {coned(cones)}")
    return []


def drop(at=KEPT):
    """What is kept goes, under the lock that a check's copy holds: for a run from nothing that was red. The lock stays."""
    at = pathlib.Path(at)
    if not at.is_dir():
        print("nothing was kept")
        return []
    held = lock(at / "lock", fcntl.LOCK_EX)
    try:
        (at / "now").unlink(missing_ok=True)
        gone = [one.name for one in at.iterdir() if one.name.startswith(("kept.", "new."))]
        for name in gone:
            shutil.rmtree(at / name, ignore_errors=True)
        # What PRs' checks offered began from it too.
        shutil.rmtree(at / "offered", ignore_errors=True)
    finally:
        os.close(held)
    print(f"thrown away: what was kept{'' if gone else ', which was nothing'}")
    return []


def ran_cones(of, **match):
    """The cones that grouped.py left in OF (build/db) of all tests, when they are of what MATCH says (head=, tree=); {} otherwise."""
    try:
        ran = json.loads((of / "cones.ran.json").read_text())
        if ran.get("all") is True and all(ran.get(name) == value for name, value in match.items()) and isinstance(ran.get("cones"), dict):
            return ran["cones"]
    except (OSError, ValueError, AttributeError):
        pass
    return {}


def taken_cones(of):
    """main's cones, which `take` left in OF (build/db) beside the copy of its database; {} when there are none."""
    try:
        cones = json.loads((pathlib.Path(of) / CONES).read_text())["cones"]
        return cones if isinstance(cones, dict) else {}
    except (OSError, ValueError, KeyError, TypeError):
        return {}


def offer(tree, at=KEPT, of=None, key=None, most_gb=KEPT_GB, free_gb=KEPT_FREE_GB, now=None, untested=False):
    """For a PR's check that passed as a whole on TREE, the tree of all of the repo: build/db's parts of KEPT_DBS, by `cp -c`, beside what is kept, for
    main to take in place of a fill of its own when it comes to have exactly that tree (adopt). With them the cones of all tests that grouped.py left,
    when it listed them. It writes nothing of what is kept itself: a PR's check that isn't merged as it was checked reaches no other check.
    The newest OFFERS stay, none older than a day. Too big, or too little room, nothing is offered. It never fails a check."""
    at, of, key, now = pathlib.Path(at), pathlib.Path(of or ROOT / "build/db"), key or kept_key(), now or time.time()
    have = [name for name in KEPT_DBS if (of / name).is_dir()]
    if not re.fullmatch(r"[0-9a-f]{40}", tree) or not have:
        return [f"nothing offered of {tree!r}: build/db has none of {', '.join(KEPT_DBS)}"]
    (at / "offered").mkdir(parents=True, exist_ok=True)
    gb, short = room(of, have, at, most_gb, free_gb)
    if short:
        print(f"not offered: {short}")
        return []
    held = lock(at / "offered.lock", fcntl.LOCK_EX)
    try:
        new = staged(of, have, at / "offered", key)
        try:
            (new / "tree").write_text(tree + "\n")
            # One that ran no test (UNTESTED: nothing changed that a test is about) offers main's cones, which hold.
            if cones := ran_cones(of, tree=tree) or (taken_cones(of) if untested else {}):
                (new / CONES).write_text(json.dumps({"cones": cones}))
            new.rename(at / "offered" / f"{tree[:12]}.{os.getpid()}.{int(now)}")
        except BaseException:
            shutil.rmtree(new, ignore_errors=True)
            raise
        # The newest stay; what is older than a day, or was left half (new.*, which counts as offered at 0), goes.
        ones = sorted((one for one in (at / "offered").iterdir() if one.is_dir()), key=offered_at, reverse=True)
        for n, one in enumerate(ones):
            if n >= OFFERS or now - offered_at(one) > 86400:
                shutil.rmtree(one, ignore_errors=True)
    finally:
        os.close(held)
    print(f"offered: {' '.join(have)} for main of tree {tree[:9]}, {gb:.1f} GB; {coned(cones)}")
    return []


def offered_at(one):
    """When an offer was made, from its name, TREE12.PID.SECONDS; 0 for one that was left half."""
    try:
        return int(one.name.rsplit(".", 1)[1]) if not one.name.startswith("new.") else 0
    except (IndexError, ValueError):
        return 0


def main_line(head, most=None):
    """main's own commits from HEAD back, first parents only and at most MOST (BEHIND), newest first, each with its tree."""
    said = subprocess.run(["git", "log", "--first-parent", f"-n{most or BEHIND}", "--format=%H %T", head], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split()
    return list(zip(said[::2], said[1::2]))


def adopt(head, tree, at=KEPT, key=None, now=None, fresh_hours=FRESH_HOURS, line=None):
    """For main at HEAD, whose tree is TREE: the newest green PR check of exactly that tree, of this Blood and macOS, becomes what is kept, in one
    step and under the lock that a check's copy holds, as if main's fill had kept it, unless its line began from nothing more than FRESH_HOURS ago:
    then the fill from nothing runs. With LINE, main's commits from HEAD back (main_line), it may also be of the tree of a commit behind HEAD, the
    nearest one: then it is kept as of that commit, as main's fill there would have kept it, so that slow.yml and the checks still see what
    changed since. Never of one behind what is kept. It says what it took, beginning with "kept:", or why nothing."""
    at, key, now, line = pathlib.Path(at), key or kept_key(), now or time.time(), line or [(head, tree)]
    if not re.fullmatch(r"[0-9a-f]{40}", head) or not re.fullmatch(r"[0-9a-f]{40}", tree) or line[0] != (head, tree):
        return [f"nothing to take for {head!r}, {tree!r}"]
    try:
        kept_head = (at / "now" / "whole").read_text().strip()
    except OSError:
        kept_head = ""
    # Newer than what is kept; of HEAD itself, as before, also when that is kept.
    at_kept = next((n for n, (commit, _) in enumerate(line) if commit == kept_head), None)
    asked, line = len(line) > 1, line[:max(len(line) if at_kept is None else at_kept, 1)]
    behind = {}
    for n, (_, one) in enumerate(line):
        behind.setdefault(one, n)
    held = lock(at / "offered.lock", fcntl.LOCK_EX)
    try:
        def of(one):
            try:
                if (one / "key").read_text() == key and now - offered_at(one) <= 86400:
                    return (one / "tree").read_text().strip()
            except OSError:
                pass
            return None
        ones = sorted(((behind[t], -offered_at(one), one) for one in (at / "offered").glob("*") if one.is_dir() and (t := of(one)) in behind), key=lambda x: x[:2])
        if not ones:
            more = f", nor that of a commit behind it on main{' newer than what is kept' if at_kept else ''}" if asked else ""
            print(f"nothing taken: no green check of a PR offered tree {tree[:9]}{more}")
            return []
        n, _, one = ones[0]
        commit = line[n][0]
        # Its line began from nothing as long ago as the copy it began from: when main's fill from nothing is due, that runs instead.
        if now - began(one) > fresh_hours * 3600:
            print(f"nothing taken: its line began from nothing {span(now - began(one))} ago, and a fill from nothing is due (once in {fresh_hours} hours)")
            return []
        ago = now - offered_at(one)
        (one / "whole").write_text(commit + "\n")
        done = made_now(at, one, f"kept.{commit[:12]}.{one.name}")
    finally:
        os.close(held)
    try:
        cones = json.loads((done / CONES).read_text())["cones"]
    except (OSError, ValueError, KeyError, TypeError):
        cones = {}
    where = f", {n} commit{'s' if n > 1 else ''} behind {head[:9]} on main" if n else ""
    print(f"kept: the green check of a PR of tree {line[n][1][:9]}, offered {span(ago)} ago, for {commit[:9]}{where}; {coned(cones)}")
    return []


def store_cones(head, at=KEPT, of=None):
    """The cones of all tests that grouped.py --cones listed in OF (build/db), beside what is kept, when that is of HEAD and has none yet: in one step,
    under the lock that a check's copy holds."""
    at, of = pathlib.Path(at), pathlib.Path(of or ROOT / "build/db")
    cones = ran_cones(of, head=head)
    if not cones:
        return [f"no cones of {head[:9]} to keep: grouped.py --cones left none"]
    held = lock(at / "lock", fcntl.LOCK_EX)
    try:
        whose = at / os.readlink(at / "now")
        if (whose / "whole").read_text().strip() != head:
            print(f"cones not kept: what is kept is no longer of {head[:9]}")
            return []
        (whose / "cones.new").write_text(json.dumps({"cones": cones}))
        os.replace(whose / "cones.new", whose / CONES)
    finally:
        os.close(held)
    print(f"kept: {coned(cones)} of {head[:9]}, beside its database")
    return []


def kept(how, *args):
    """facts.py kept take [--keep] | kept keep HEAD | kept drop | kept offer TREE [--untested] | kept adopt HEAD TREE [--behind] | kept cones HEAD. What goes wrong on the way
    to what is kept has a check begin from nothing; what goes wrong offering or taking an offer, or keeping cones, says so and does nothing."""
    if how == "drop":
        return drop()
    if how in ("offer", "adopt", "cones"):
        try:
            if how == "offer":
                return offer(*(one for one in args if one != "--untested"), untested="--untested" in args)
            if how == "adopt" and args[2:] == ("--behind",):
                return adopt(*args[:2], line=main_line(args[0]))
            return {"adopt": adopt, "cones": store_cones}[how](*args)
        except (OSError, ValueError, subprocess.CalledProcessError) as e:
            print(f"nothing done: {e}")
            return []
    if how == "take":
        try:
            return take(fresh_hours=FRESH_HOURS if args == ("--keep",) else None)
        except OSError as e:
            print(f"from nothing: what is kept can't be read: {e.strerror}")
            return []
        except ValueError as e:
            print(f"from nothing: {e}")
            return []
    return keep(*args) if how == "keep" else [f"facts.py kept: no {how}"]


def pace(folder, cores=None):
    """One line on how fast this check gets on, in numbers only: WORK on one core and on all at once (wall time, and the processor time of one), one
    small write with fsync in FOLDER, this process's nice value and whether it is in the background (getpriority with PRIO_DARWIN_PROCESS: there
    macOS gives it only the slow cores and throttles its disk), and the memory pressure and swap. What the Mac runs besides is in `others`."""
    cores = int(cores or os.cpu_count())
    def run(n):
        started = [subprocess.Popen([sys.executable, "-c", WORK], stdout=subprocess.PIPE, text=True) for _ in range(n)]
        return sorted(tuple(map(float, one.communicate()[0].split())) for one in started)
    (alone, cpu), = run(1)
    walls = [wall for wall, _ in run(cores)]
    writes, file = [], pathlib.Path(folder) / "pace.write"
    for _ in range(5):
        a = time.perf_counter()
        with open(file, "wb") as out:
            out.write(b"\0" * 4096), out.flush(), os.fsync(out.fileno())
        writes.append((time.perf_counter() - a) * 1000)
    file.unlink()
    sysctl = lambda name: subprocess.run(["sysctl", "-n", name], capture_output=True, text=True).stdout.strip()
    swap = re.search(r"used = ([\d.]+)M", sysctl("vm.swapusage"))
    background = os.getpriority(4, 0)  # PRIO_DARWIN_PROCESS: 1 in the background
    print(f"      pace: one core {alone:.2f} s ({cpu:.2f} s of processor), all {cores} at once {sorted(walls)[len(walls) // 2]:.2f} s at the median and "
          f"{max(walls):.2f} s the slowest; a write with fsync {sorted(writes)[2]:.1f} ms ({max(writes):.1f} at most); nice {os.getpriority(os.PRIO_PROCESS, 0)}, "
          f"{'in the background' if background else 'not in the background'}; memory pressure {sysctl('kern.memorystatus_vm_pressure_level') or '?'}, "
          f"swap {float(swap[1]) / 1024 if swap else 0:.1f} GB")
    return []


def seconds_of(text):
    """Seconds of a time as ps gives it: [[DAYS-]HOURS:]MINUTES:SECONDS[.HUNDREDTHS]."""
    days, _, rest = text.strip().rpartition("-")
    total = 0.0
    for part in rest.split(":"):
        total = total * 60 + float(part)
    return total + int(days or 0) * 86400


def span(seconds):
    """A length of time in its two largest units."""
    seconds = int(seconds)
    for size, unit, smaller, small in (86400, "d", 3600, "h"), (3600, "h", 60, "min"), (60, "min", 1, "s"):
        if seconds >= size:
            return f"{seconds // size} {unit} {seconds % size // smaller} {small}"
    return f"{seconds} s"


def others(me, listed=None, cores=None):
    """One line on the programs named Clawban (or clawban-...) that this check didn't start: how many, how old the oldest is, the processor time
    they have used in all, and how many cores they keep busy now. Then how many cores all that this check didn't start keeps busy, as one number.
    Nothing else of them: no names or paths, as the line stands in a public log. "Now" is what ps says: about the last minute."""
    cores = int(cores or os.cpu_count())
    listed = listed if listed is not None else subprocess.run(["ps", "-axo", "pid=,ppid=,etime=,time=,pcpu=,comm="], check=True, capture_output=True, text=True).stdout
    rows = [line.split(None, 5) for line in listed.splitlines() if len(line.split(None, 5)) == 6]
    ours, children = {int(me)}, {}
    for pid, ppid, *_ in rows:
        children.setdefault(int(ppid), []).append(int(pid))
    ahead = [int(me)]
    while ahead:
        for child in children.get(ahead.pop(), []):
            if child not in ours:
                ours.add(child), ahead.append(child)
    found = [row for row in rows if int(row[0]) not in ours and re.match(r"[Cc]lawban", os.path.basename(row[5]))]
    elsewhere = sum(float(row[4]) for row in rows if int(row[0]) not in ours) / 100
    all_else = f"; all that this check didn't start: {elsewhere:.1f} of {cores} cores ({elsewhere / cores:.0%})"
    if not found:
        print(f"      no clawban that this check didn't start{all_else}")
        return []
    oldest, used, now = max(seconds_of(row[2]) for row in found), sum(seconds_of(row[3]) for row in found), sum(float(row[4]) for row in found)
    print(f"      {len(found)} clawban that this check didn't start: the oldest for {span(oldest)}, {used:.0f} s of processor time in all, {now / 100:.1f} cores now{all_else}")
    return []


def times(logs, cores=None):
    """Where the check's time went: for each step (NAME.time, by `timed` in check.sh) when it began and ended, its processor time, and how busy all
    cores of the Mac were meanwhile, and how much of that was niced, as our checks are. Then the same for the whole check, from check.ticks. A part of
    a step, STEP.PART, as publishing's scripts, is listed too, but its processor time is its step's already."""
    cores = int(cores or os.cpu_count())
    def used(before, after):
        # The counters are 32 bits, summed over all cores.
        user, system, idle, nice = ((b - a) % 2**32 for a, b in zip(before, after))
        all_of_it = user + system + idle + nice
        return (user + system + nice) / all_of_it * cores if all_of_it else 0.0, nice / all_of_it * cores if all_of_it else 0.0
    steps, ours = [], 0.0
    for at in sorted(pathlib.Path(logs).glob("*.time")):
        parts = at.read_text().split()
        if len(parts) != 12:
            continue
        began, ended, user, system = int(parts[0]), int(parts[1]), float(parts[2]), float(parts[3])
        busy, niced = used([int(n) for n in parts[4:8]], [int(n) for n in parts[8:12]])
        steps.append((began, ended, at.stem, user + system, busy, niced))
        ours += 0 if "." in at.stem else user + system
    print(f"times, in minutes since the check began; the Mac has {cores} cores")
    for began, ended, name, processor, busy, niced in sorted(steps):
        wall = max(ended - began, 1)
        print(f"time  {name:<14} {began // 60:3d}:{began % 60:02d} to {ended // 60:3d}:{ended % 60:02d}, {wall:5d} s, processor {processor:7.0f} s = {processor / wall:4.1f} cores; "
              f"meanwhile the Mac {busy:4.1f} cores busy, {niced:4.1f} of them niced")
    whole = pathlib.Path(logs, "check.ticks").read_text().split() if pathlib.Path(logs, "check.ticks").exists() else []
    if len(whole) == 9:
        wall = max(int(whole[8]), 1)
        busy, niced = used([int(n) for n in whole[:4]], [int(n) for n in whole[4:8]])
        print(f"time  {'all':<14} {wall:5d} s: the Mac {busy:.1f} cores busy on average, {niced:.1f} of them niced; our steps {ours / wall:.1f} cores ({ours:.0f} s), "
              f"so {max(busy - ours / wall, 0):.1f} cores from elsewhere")
    return []


if __name__ == "__main__":
    facts = {"busy": busy, "placed": placed, "beside": beside, "quiet": quiet, "deps": deps, "map": test_map, "lint": lint, "chosen": chosen, "concerns": concerns, "left_out": left_out, "tests": tests, "build": build, "ticks": ticks, "others": others, "times": times, "pace": pace, "kept": kept}
    problems = facts[sys.argv[1]](*sys.argv[2:])
    for problem in problems:
        print(problem)
    sys.exit(bool(problems))
