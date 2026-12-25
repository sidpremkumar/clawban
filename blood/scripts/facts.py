#!/usr/bin/env python3
"""What check.sh can tell without Blood: whether the Mac is needed for something else, who depends on whom, how many lines
each step has, and which Rust tests are covered. facts.py busy [check | timed | play | measurement] | deps | lines | map [STEP] | lint
facts.py alone COMMAND.. runs COMMAND when no other Blood check runs. facts.py chosen [--all | --release | --base REF] is what check.sh runs,
and facts.py concerns --base REF says whether any of it is needed. facts.py tests test | asan | ubsan [PACKAGE..] runs the tests of those
packages, or all. facts.py left_out STEP: what of a step this macOS doesn't run.
facts.py build [--built] PACKAGE:PROGRAM.. builds programs into build/, or with --built says which of those there are of other code."""
import fcntl
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
# Outside the worktrees, so that all of them share it.
LOCK = pathlib.Path.home() / "Library/Caches/clawban-blood-trials/check.lock"
# What each kind of work can't have beside it. "window" is also for release builds and simulators.
KEEPS_OUT = {
    "window": ("a measurement",),
    # A window that has to answer in time. Next to a sanitizer run it doesn't.
    "play": ("a measurement", "a sanitizer run"),
    "check": ("a measurement",),
    "timed": ("a measurement", "the Rust check"),
    "measurement": ("a measurement", "the Rust check", "a Blood check", "a sanitizer run"),
}
# The steps of check.sh that only some changes need: the folders and files each one is about. Bar, drain, frame, drop and box build
# parts of `shell`.
ABOUT = {
    "hands": ("scripts/measure", "scripts/drive", "scripts/takeover", "scripts/update", "scripts/facts.py"),
    "bar": ("scripts/bar_test.sh", "shell"),
    "drain": ("scripts/drain_test.sh", "shell"),
    "frame": ("scripts/frame_test.sh", "shell"),
    "drop": ("scripts/drop_test.sh", "shell"),
    "box": ("scripts/drive", "shell", "scripts/not-on-27.txt"),
    "pack": ("pack", "scripts/pack"),
    "publishing": ("pack", "scripts/pack", "../.github/workflows", "../scripts", "../rust/scripts", "../rust/xtask/src"),
    "takeover": ("pack", "scripts/takeover", "takeover"),
}
# What a change can be about beside blood/: what the tests of `publishing` and of t3 read.
BESIDE = (".github/workflows", "scripts", "rust/scripts/ed25519.sh", "rust/scripts/ed25519.swift", "rust/scripts/xtask.sh", "rust/xtask/src", "fixtures/t3")
# What tests read outside their own package: a change in there runs that package's tests.
READS = {"../fixtures/t3": "t3", "scripts/drive": "mac", "pack/info.sh": "store"}
# No test reads any of these, but for what READS has. A file that belongs to no package and isn't in here runs all tests.
UNREAD = ("scripts", "spikes", "proofs", "pack", "docs", "..", "AGENTS.md", "PLAN.md")
# What isn't run on macOS 27 and later: STEP NAME, a line each.
NOT_ON_27 = "scripts/not-on-27.txt"
# What `check.sh --release` leaves out: whoever merges a release runs these by hand, on exactly its head (docs/releasing.md).
NOT_FOR_A_RELEASE = ("test", "asan", "ubsan", "hands", "bar", "drain", "frame", "drop", "box", "engine", "mcp")
# The steps that run scripts/STEP/check.sh as `pack` does, and the programs that each of them starts.
PROGRAMS = {"build": ("mac",), "engine": ("engine.rounds", "engine.trial"), "mcp": ("engine.rounds", "engine.trial", "mcp.server", "mcp.bridge"), "takeover": ("takeover.trial",)}
# The most lines of product in all, without the proofs, whatever the steps may take (PLAN.md).
MOST = 102_500
CODE = {".blood", ".c", ".h", ".m", ".metal", ".py", ".rs", ".sh", ".swift"}


def files():
    """Our own files as git sees them, also new ones; the trials are not part of the app."""
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], cwd=ROOT, check=True, capture_output=True, text=True)
    return sorted(f for f in set(listed.stdout.splitlines()) if not f.startswith("spikes/") and (ROOT / f).is_file())


def folder_of(pid):
    cwd = subprocess.run(["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"], capture_output=True, text=True).stdout
    return pathlib.PurePath(cwd.strip().splitlines()[-1]).name if cwd.strip() else ""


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
        if not path or path.name == "measure.sh":
            # A try measures nothing that counts, so nothing has to wait for it.
            found |= set() if " --try" in command else {"a measurement"}
        elif path.name == "check.sh":
            # Both have the same name, so a path that doesn't tell needs the folder the script works in.
            folder = path.parts[-3] if len(path.parts) > 2 else folder_of(pid)
            found |= {{"rust": "the Rust check", "blood": "a Blood check"}.get(folder)} - {None}
    return found


def busy(work="window"):
    listed = subprocess.run(["ps", "-axo", "pid=,ppid=,command="], check=True, capture_output=True, text=True).stdout
    found = running(listed, os.getpid(), folder_of)
    return [f"{job} is running on this Mac; try again when it is done" for job in KEEPS_OUT[work] if job in found]


def alone(*command, lock=LOCK, minutes=50):
    """Becomes COMMAND, under `nice`, once this process has the lock. The system frees it when the process ends in any way.

    The wait is long enough for a whole check on the build Mac, which took 42 minutes. rune-release.yml's limit counts on it.
    It is a lock of `lockf`'s kind because that stays with this one process: children it leaves behind don't keep it.
    COMMAND has it open as file 9, whatever else was open, and can close that for what it starts."""
    lock.parent.mkdir(parents=True, exist_ok=True)
    opened = os.open(lock, os.O_RDWR | os.O_CREAT, 0o600)
    file = os.dup2(opened, 9)
    # Now, as closing it later would give the lock away.
    if opened != file:
        os.close(opened)
    # When it was opened as 9 already, `dup2` leaves it as it is, and it would be closed for COMMAND.
    os.set_inheritable(file, True)
    end, said = time.monotonic() + minutes * 60, None
    while True:
        try:
            fcntl.lockf(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except (BlockingIOError, PermissionError):
            owner = os.pread(file, 1000, 0).decode()
            if time.monotonic() > end:
                return [f"FAIL  busy: waited {minutes} minutes for the Blood check of {owner}"]
            if owner != said:
                print(f"wait  up to {minutes} minutes for the Blood check of {owner}", flush=True)
                said = owner
            time.sleep(0.5)
    os.ftruncate(file, 0)
    os.pwrite(file, f"process {os.getpid()} in {ROOT}".replace(str(pathlib.Path.home()), "~").encode(), 0)
    os.nice(10)
    os.execv(command[0], command)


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
OWN_WORDS = {"engine/keep.blood", "engine/main/main.blood", "engine/server.blood", "files/folder.blood", "ios/app/PhoneView.m", "mac/demo.blood", "mac/main.blood",
             "mac/window.blood", "mcp/bridge/main.blood", "mcp/serve.blood", "mcp/server/main.blood", "shell/native/app.m", "shell/native/composer.m", "store/held.blood"}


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
    own = tuple(f"{name}/" for name in table)
    bad += [f"{f}: draw see-through colours with Theme.laid, not scale_alpha" for f in files()
            if f.startswith(own) and f.endswith(".blood") and "scale_alpha(" in (ROOT / f).read_text()]
    # The window asks `kit.sheets` whether a sheet is open, before an agent or a key takes the user elsewhere.
    bad += [f"{f}: draw what covers the window with kit.sheet or kit.plain_sheet, or kit.sheets misses it" for f in files()
            if f.startswith(own) and f.endswith(".blood") and not f.startswith("kit/") and not is_test(f) and unseen_sheet((ROOT / f).read_text())]
    bad += unlisted_writers({f: (ROOT / f).read_text() for f in files() if f.startswith(own) and f.endswith((".blood", ".c", ".m")) and not f.startswith("scripts/") and not is_test(f)})
    bad += [f"{f}: take the secrets out before a text is shortened, with base.start_of or base.end_of" for f in files()
            if f.startswith(own) and f.endswith(".blood") and not is_test(f) and cuts_first((ROOT / f).read_text())]
    bad += [f"{f}: run a script in a page with shell_page_run, or the page may copy without a press" for f in files()
            if f.startswith("shell/") and runs_as_press((ROOT / f).read_text(errors="replace"))]
    slot_files = ("kit/composer/view.blood", "kit/moving.blood", "shell/native/shell.h")
    bad += slot_ranges({f: (ROOT / f).read_text() for f in slot_files if f in set(files())})
    bad += [f"{f}: only ios/host.blood and tests may name the made-up engine" for f in files()
            if re.fullmatch(r"ios/(?!host|made_up).*(?<!_tests)\.blood", f) and "made_up." in (ROOT / f).read_text()]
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


def made_of(name, have):
    """The code that a program is built from: its package's, and that of each it uses. Tests aren't in it. What Blood itself has is named with its version."""
    built, more = set(), [name]
    while more:
        one = more.pop()
        if one in have and one not in built:
            built.add(one)
            more += have[one][2]
    code = hashlib.sha256()
    for f in ["workspace.blood", "package.lock", *files()]:
        if (ROOT / f).is_file() and (owner(f, have) in built or f in ("workspace.blood", "package.lock")) and not f.endswith("_tests.blood"):
            code.update(f"{f} {hashlib.sha256((ROOT / f).read_bytes()).hexdigest()}\n".encode())
    return code.hexdigest()


def build(*args):
    """Beside each program lies what it was built from. Its time says nothing: Blood leaves a program alone that would come out the same."""
    have, bad = packages(), []
    for name, to in (one.split(":") for one in args if one != "--built"):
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
        if subprocess.run(["nice", "blood", "--db", "build/db/build", "build", f"{name}.main", "-o", f"build/{to}"], cwd=ROOT, stdin=subprocess.DEVNULL).returncode:
            return [f"FAIL  {name} doesn't build"]
        note.write_text(code)
    return bad


def changed(base):
    """What differs from where this branch left `base`, also what isn't committed. None when that can't be told, or when it is
    another Blood, which can change everything."""
    git = lambda *args: subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    toolchain = lambda text: re.search(r'toolchain:\s*"[^"]*"', text)[0]
    try:
        start = git("merge-base", "HEAD", base).strip()
        if toolchain(git("show", f"{start}:./workspace.blood")) != toolchain((ROOT / "workspace.blood").read_text()):
            return None
        beside = [f"../{f}" for f in git("diff", "--name-only", "--no-renames", start, "--", *(f":/{one}" for one in BESIDE)).splitlines()]
        return sorted({*beside, *git("diff", "--name-only", "--no-renames", "--relative", start).splitlines(), *git("ls-files", "-o", "--exclude-standard").splitlines()})
    except (subprocess.CalledProcessError, OSError, TypeError):
        return None


def owner(file, have):
    """The package that a file belongs to."""
    return max((name for name in have if lies_in(file, have[name][0])), key=lambda name: len(have[name][0]), default=None)


def strangers(files, have):
    """Code that no package and no script has, so nobody knows what it changes. The trials and proofs have checks of their own."""
    return [f for f in files if pathlib.PurePath(f).suffix in CODE and not owner(f, have) and not any(lies_in(f, k) for k in (*UNREAD, "workspace.blood"))]


def tested(files, have):
    """The packages whose tests a change of `files` can break: its own, and all that use them. [] is all of them, None is none."""
    reach = {owner(f, have) or next((name for place, name in READS.items() if lies_in(f, place)), None) for f in files} - {None}
    if NOT_ON_27 in files or any(not owner(f, have) and not any(lies_in(f, k) for k in UNREAD) for f in files):
        return []
    while more := {name for name in have if name not in reach and reach & {*have[name][2], *have[name][3]}}:
        reach |= more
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
        built, more = set(), list(more)
        while more:
            name = more.pop()
            if name in have and name not in built:
                built.add(name)
                more += have[name][2]
        if not touched & built and f"scripts/{step}/check.sh" not in files:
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
    if "--all" not in args and "--release" not in args:
        files = changed(base)
        if files is None:
            print(f"note everything runs: what changed against {base} can't be told")
        elif new := strangers(files, have):
            print(f"note everything runs: no package has {', '.join(new)}")
            files = None
    run, left = choose(files, have)
    if "--release" in args:
        left |= {step: "the release job doesn't run it, so it is run by hand before" for step in NOT_FOR_A_RELEASE if run.pop(step, None) is not None}
    for step, names in run.items():
        print("run", step, *names)
    for step, why in left.items():
        print(f"left {step}: {why}")
    here = is_27()
    for step, name in not_on_27():
        print(f"{'left' if here else 'note'} {step}: not run on macOS 27{'' if here else ', but here'}: {name}")
    return []


def is_test(f):
    """Tests, and scripts that only start, check or picture a proof. What a proof's app is made of, or the real app will take
    over, such as a script that uploads it, is product."""
    proof = r"proofs/[^/]+/(.*/)?((scripts|tests)/.*|(proof|drive)\.\w+|check-[^/]*)"
    return bool(re.fullmatch(rf"scripts/.*|.*_tests\.blood|.*Tests\.swift|{proof}", f))


def lines():
    steps, paths, count, wide, generated, bad, lasting, accepted = [], {}, {}, {}, 0, [], [0, 0, 0], {}
    for row in (ROOT / "scripts/budget.txt").read_text().splitlines():
        if row.startswith("accepted "):
            _, step, product, tests, why = row.split(maxsplit=4)
            accepted[step] = (int(product), int(tests), why)
        elif row.startswith(" "):
            path = row.strip()
            if path in paths:
                bad.append(f"scripts/budget.txt has {path} twice")
            elif path < last:
                bad.append(f"scripts/budget.txt has {path} after {last}: sort the paths of a step")
            paths[path], last = step, path
        elif row and not row.startswith("#"):
            step, product, tests, *own = row.split()
            steps.append((step, int(product), int(tests)))
            count[step], wide[step], last = [0, 0], 0, ""
            if own:
                bad.append(f"scripts/budget.txt has paths in the row of step {step}: each goes on a line of its own below it")
    for f in files():
        path = pathlib.PurePath(f)
        text = (ROOT / f).read_text() if path.suffix in CODE or path.suffix == ".lock" else ""
        n = len(text.splitlines())
        if path.suffix == ".lock" or "generated" in path.parts:
            generated += n
        elif path.suffix in CODE:
            fits = [p for p in paths if f == p or f.startswith(p + "/")]
            if fits:
                step = paths[max(fits, key=len)]
                count[step][is_test(f)] += n
                wide[step] += 0 if is_test(f) else len(text)
                if not f.startswith("proofs/"):
                    lasting[is_test(f)] += n
                    lasting[2] += 0 if is_test(f) else len(text)
            else:
                bad.append(f"{f} belongs to no step in scripts/budget.txt")
    for step, *most in steps:
        *agreed, why = accepted.pop(step, (0, 0, ""))
        if why and all(have <= limit for have, limit in zip(count[step], most)):
            bad.append(f"step {step} is within its budget again: take its accepted line out of scripts/budget.txt")
        for have, limit, also, kind in zip(count[step], most, agreed, ("product", "tests")):
            if have > max(limit, also):
                bad.append(f"step {step} has {have:,} lines of {kind}, {have - limit:,} over its budget" + (f", accepted up to {also:,}" if also > limit else ""))
            elif have > limit:
                print(f"step {step}: OVER BUDGET by {have - limit:,} lines of {kind}, accepted up to {also:,}: {why}")
        if any(count[step]):
            print("step {}: product {:,} of {:,}, {:,} characters, tests {:,} of {:,}".format(step, count[step][0], most[0], wide[step], count[step][1], most[1]))
    also, _, why = accepted.pop("all", (0, 0, ""))
    bad += [f"scripts/budget.txt accepts more for step {step}, which it doesn't have" for step in accepted]
    if why and lasting[0] <= MOST:
        bad.append("all steps are within their limit again: take the accepted line for all out of scripts/budget.txt")
    elif MOST < lasting[0] <= also:
        print(f"all steps: OVER THE LIMIT by {lasting[0] - MOST:,} lines of product, accepted up to {also:,}: {why}")
    elif lasting[0] > MOST:
        bad.append(f"{lasting[0]:,} lines of product without proofs/, {lasting[0] - MOST:,} over the {MOST:,} for all steps")
    print(f"without proofs/, which step 12 removes: product {lasting[0]:,}, {lasting[2]:,} characters, tests {lasting[1]:,}")
    print(f"generated: {generated:,}")
    return bad


def rust_tests(text):
    """The names of the tests in a Rust file, also those a macro of that file makes, such as `goldens!` or `webkit_tests!`."""
    names = re.findall(r"#\[test\]\s*(?:#\[[^\n]*\]\s*|//[^\n]*\n\s*)*fn (\w+)", text)
    for macro, body in re.findall(r"^macro_rules! (\w+) \{\n(.*?)^\}", text, re.M | re.S):
        if "#[test]" in body:
            for made in re.findall(rf"^{macro}! \{{\n(.*?)^\}}", text, re.M | re.S):
                names += re.findall(r"^    (?:fn )?(\w+)(?:\(\)| =>|:) ", made, re.M)
    return set(names)


def test_map(closing=None):
    """Reads the tables of docs/test-map/*.md, whose README has their form. With a step, also lists what still waits for it.
    With --notes, as in CI, a change in rust/ that the tables don't know yet is only named."""
    rust, bad, rows, waived, later = ROOT.parent / "rust", [], 0, 0, 0
    notes = closing == "--notes"
    closing, behind = None if notes else closing, [] if notes else bad
    # A line for two steps has both, as in 11+12.
    steps = set(re.findall(r"\d+", " ".join(re.findall(r"(?m)^[\d+]+", (ROOT / "scripts/budget.txt").read_text()))))
    if closing and closing not in steps:
        bad.append(f"scripts/budget.txt has no step {closing}")
    for page in sorted((ROOT / "docs/test-map").glob("*.md")):
        if page.name == "README.md":
            continue
        listed = {}
        for left, right in re.findall(r"^\| (`.*?) \| (.*) \|$", page.read_text(), re.M):
            rows += 1
            names = re.findall(r"`([^`]+)`", left)
            if len(names) != 2:
                bad.append(f"{page.name}: {left}: wanted `file` `test`")
                continue
            listed.setdefault(names[0], set()).add(names[1])
            if re.match(r"not covered: \S", right):
                waived += 1
                continue
            if waits := re.match(r"later: step (\d+): \S", right):
                later += 1
                if waits[1] not in steps:
                    bad.append(f"{page.name}: {names[1]}: scripts/budget.txt has no step {waits[1]}")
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
        for file, have in listed.items():
            found = [f for f in (rust / part / file for part in ("crates", "apps", "bins")) if f.is_file()]
            tests = rust_tests(found[0].read_text()) if found else set()
            behind += [f"{page.name}: {file} has no test {t}" for t in sorted(have - tests)]
            behind += [f"{page.name}: {file} {t} has no row" for t in sorted(tests - have)]
    for one in behind if notes else []:
        print(f"note {one}")
    print(f"{rows} Rust tests mapped, {later} of them for a later step, {waived} never covered")
    return bad


def lint():
    """Reads `blood --json lint` from standard input. It also reports on Blood's own packages, which aren't ours to mend: ours
    are all in the table, wherever they lie. A warning ends `blood lint` with an error, so without one of ours it is named too."""
    found = json.load(sys.stdin).get("findings")
    if found is None:
        return ["blood lint gave no findings; see check"]
    table = allowed()
    ours = [f for f in found if f["def_name"].split(".")[0] in table]
    return [f"{f['def_name']}: {f['rule']}: {f['message']}" for f in ours or found if f in ours or f["severity"] == "warning"]


if __name__ == "__main__":
    facts = {"busy": busy, "alone": alone, "deps": deps, "lines": lines, "map": test_map, "lint": lint, "chosen": chosen, "concerns": concerns, "left_out": left_out, "tests": tests, "build": build}
    problems = facts[sys.argv[1]](*sys.argv[2:])
    for problem in problems:
        print(problem)
    sys.exit(bool(problems))
