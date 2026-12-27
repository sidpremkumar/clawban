#!/usr/bin/env python3
"""What a check on the build Mac leaves behind for the release check, so that this one doesn't run again what was just green: a file for each step, beside
the locks of facts.py. Its name has the step and its key, a hash of all that the step reads and of the Blood and macOS it ran with. Only a check that was
green as a whole leaves any, and only `check.sh --release` goes by them, both with CLAWBAN_PROOFS=1 (ci.yml and release.yml). What isn't exactly so, also
anything this script stumbles over, runs as if there were no proofs.
proofs.py keys: the steps' keys for what is checked out, as JSON, or why there are none. proofs.py left KEYS: `facts.py chosen` from standard input, with
"left STEP: WHY" for what is proven. proofs.py light [--release ..]: whether a release's check has so little left that it needs no place of its own.
proofs.py keep KEYS STEP..: leaves the proofs. proofs.py drop KEYS STEP..: takes them away, for steps that failed."""
import contextlib
import hashlib
import io
import json
import os
import re
import stat
import subprocess
import sys
import time

sys.dont_write_bytecode = True
import facts  # noqa: E402

AT = facts.LOCKS / "proofs"
# These count for exactly this tree of the whole repo: guard and map read all kinds of files, and Blood's check, lint and build all of the code.
WHOLE = ("deps", "map", "guard", "check", "lint", "build")
# What the other three read, so that they are proven as long as that stays as it is. HOW is how check.sh starts them, for all three. A path stands for all
# in it. Each was tried in a repo that has nothing else, also not in its commits.
HOW = ("blood/scripts/check.sh", "blood/scripts/facts.py", "blood/scripts/proofs.py")
READS = {
    # Its workflow tests look through every script. Its plan tests ask which files there are in blood/, and what each package uses (NAMES).
    "publishing": (".github", "scripts", "blood/scripts", "blood/pack", "blood/workspace.blood", ".gitignore", "blood/.gitignore"),
    # pack.sh packs the last commit, and writes the build into that one file of it.
    "pack": ("blood/pack", "blood/scripts/pack", "blood/data/engine.blood"),
    # Blood reads the whole workspace, whatever it builds.
    "recover": ("blood",),
}
# These hang on the names of all files in blood/ as well, and on every package.blood.
NAMES = ("publishing",)
# Older ones don't count: what else is on the Mac changes too.
DAYS = 7
# A release's check that has only these left builds just two small programs with Blood, so it runs beside a PR's check, as these steps do within one check.
LIGHT = tuple(READS)


def git(*args):
    return subprocess.run(["git", *args], cwd=facts.ROOT.parent, check=True, capture_output=True, text=True).stdout


def sdk():
    """The version of the SDK that clang takes by itself, as it says it. Where it says none, macOS's from xcrun. (Without --sdk, xcrun fails on the build Mac.)"""
    told = subprocess.run(["clang", "-###", "-x", "c", "-c", "/dev/null"], check=True, capture_output=True, text=True).stderr
    if found := re.search(r'"-target-sdk-version=([0-9.]+)"', told):
        return found[1]
    return subprocess.run(["xcrun", "--sdk", "macosx", "--show-sdk-version"], check=True, capture_output=True, text=True).stdout.strip()


def world():
    """What a step's result hangs on beside the files: which Blood, macOS, clang and SDK. toolchain.sh, which is in the tree, takes only the Blood with its
    checksum. The error names each that can't be told, and no path, as it stands in a public log."""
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


def key(step, tree, listed, about):
    """The key of a step for a tree, by `listed`, its files as (path, mode and hash)."""
    code = hashlib.sha256(json.dumps([1, step, about]).encode())
    if step in WHOLE:
        code.update(tree.encode())
        return code.hexdigest()
    places = [*HOW, *READS[step]]
    read = [f"{path}\t{what}" for path, what in listed if step in NAMES and path.endswith("/package.blood") or any(facts.lies_in(path, one) for one in places)]
    gone = [one for one in places if not any(facts.lies_in(path, one) for path, _ in listed)]
    if gone:
        raise ValueError(f"{step} reads {', '.join(gone)}, which isn't there")
    names = [path for path, _ in listed if path.startswith("blood/")] if step in NAMES else []
    code.update("\0".join(["", *read, "", *names]).encode())
    return code.hexdigest()


def keys():
    """The tree and each step's key. An error says why there are none."""
    # Nothing reads what is untracked elsewhere, as what older apps left on the build Mac.
    if git("status", "--porcelain", "--untracked-files=no") or git("ls-files", "-o", "--exclude-standard", "--", "blood", "scripts", ".github"):
        raise ValueError("not all that is here is committed")
    tree = git("rev-parse", "HEAD^{tree}").strip()
    if not re.fullmatch(r"[0-9a-f]{40}", tree):
        raise ValueError("the tree can't be told")
    listed = [(path, what) for what, path in (one.split("\t", 1) for one in git("ls-tree", "-r", "-z", "HEAD").split("\0") if one)]
    about = world()
    return {"tree": tree, "keys": {step: key(step, tree, listed, about) for step in (*WHOLE, *READS)}}


def ours(at, kind):
    """Whether only this user can have written it, and it is no link."""
    seen = os.lstat(at)
    return kind(seen.st_mode) and seen.st_uid == os.getuid() and not seen.st_mode & 0o022


def proof(step, code, now=None):
    """What a step's proof says, or None when there is none that counts."""
    now, at = now or time.time(), AT / f"{step}-{code}"
    try:
        if not ours(AT, stat.S_ISDIR) or not ours(at, stat.S_ISREG):
            return None
        said = json.loads(at.read_text())
        good = (set(said) == {"step", "key", "tree", "run", "at"} and said["step"] == step and said["key"] == code and re.fullmatch(r"[0-9a-f]{40}", said["tree"])
                and re.fullmatch(r"[0-9]*", said["run"]) and type(said["at"]) is int and now - DAYS * 86400 < said["at"] <= now + 1)
    except (OSError, ValueError, TypeError, AttributeError):
        return None
    return said if good else None


def less(chosen, mine):
    """`facts.py chosen` with "left" in place of "run" for what is proven. deps, map and guard always run, so they have no line until they are left."""
    lines, left = chosen.splitlines(), []
    for step, code in mine["keys"].items():
        if step not in ("deps", "map", "guard") and not any(re.fullmatch(rf"run {step}", line) for line in lines):
            continue
        if (said := proof(step, code)) is None:
            continue
        lines = [line for line in lines if line != f"run {step}"]
        why = f"it was green on this very tree {mine['tree'][:10]}" if said["tree"] == mine["tree"] else f"nothing that it reads changed since it was green on tree {said['tree'][:10]}"
        left.append(f"left {step}: {why}, {facts.span(max(0, time.time() - said['at']))} ago{', in run ' + said['run'] if said['run'] else ''}")
    return "\n".join([*lines, *left])


def light(*args):
    """Whether what a release's check has left is LIGHT."""
    if args != ("--release",):
        return False
    with contextlib.redirect_stdout(io.StringIO()) as out:
        if facts.chosen(*args):
            return False
    lines = less(out.getvalue(), keys()).splitlines()
    left = {line[5:].partition(":")[0] for line in lines if line.startswith("left ")}
    return {"deps", "map", "guard"} <= left and {line.split()[1] for line in lines if line.startswith("run ")} <= set(LIGHT)


def keep(mine, *steps):
    if keys() != mine:
        raise ValueError("what is checked out changed during the check")
    AT.mkdir(mode=0o700, parents=True, exist_ok=True)
    if not ours(AT, stat.S_ISDIR):
        raise ValueError("their folder isn't this user's alone")
    for old in AT.iterdir():
        if re.fullmatch(r"[a-z]+-[0-9a-f]{64}(\.\d+)?", old.name) and time.time() - old.lstat().st_mtime > DAYS * 86400:
            old.unlink(missing_ok=True)
    kept = [step for step in steps if step in mine["keys"]]
    run = os.environ.get("GITHUB_RUN_ID", "")
    for step in kept:
        at = AT / f"{step}-{mine['keys'][step]}"
        new = at.with_name(f"{at.name}.{os.getpid()}")
        new.unlink(missing_ok=True)
        with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as out:
            json.dump({"step": step, "key": mine["keys"][step], "tree": mine["tree"], "run": run, "at": int(time.time())}, out)
        new.replace(at)
    print(f"      proven for tree {mine['tree'][:10]}: {' '.join(kept) or 'nothing'}")


def drop(mine, *steps):
    for step in steps:
        if step in mine["keys"]:
            (AT / f"{step}-{mine['keys'][step]}").unlink(missing_ok=True)


def main(what, *args):
    if os.environ.get("CLAWBAN_PROOFS") != "1":
        return 1
    try:
        if what == "keys":
            print(json.dumps(keys()))
        elif what == "left":
            print(less(sys.stdin.read(), json.loads(args[0])))
        elif what == "light":
            return 0 if light(*args) else 1
        else:
            {"keep": keep, "drop": drop}[what](json.loads(args[0]), *args[1:])
    except Exception as why:  # Whatever it is, the check goes on without proofs.
        print(f"note  no proofs: {type(why).__name__}: {str(why).splitlines()[0] if str(why) else ''}".replace(str(facts.LOCKS.home()), "~"), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
