#!/usr/bin/env python3
"""Runs the tests of these packages, or all, in GROUPS groups side by side. Blood runs the tests of one test program after those of another, so a
whole run in one process leaves most of the Mac idle. Each group has a database of its own, as two commands at once in one cancel each other.

It fails unless each test that the source has was in exactly one group, whatever Blood says of the groups themselves. The last line says how many ran and
how many Blood took over from an earlier run, as nothing that they reach has changed: together they are all.
It ends with 75 when nothing was wrong but that at most MOST_LATE tests came too late, and names them: `grouped.py --again LOG` runs those once more.
With CLAWBAN_AGAIN_FAILED set, as in a PR's check, the same for up to MOST_LATE that failed in any way, also with an assert: a busy Mac can make a
test that waits on real programs fail without its time running out. Each that is right alone is named, "failed once, right alone"; a real fault fails twice.
With asan or ubsan it is the log of that step, whose failed tests run once more with that sanitizer.
By cone: with CLAWBAN_TESTS_BY=cone (a PR's check that began from main's kept database) it lists each group's tests first and runs only those whose
cone isn't the one that main's green run of its head had, or that it hadn't: the others reach the same code as there. Each left out is counted, and
facts.whole_why may say why all run instead. With CLAWBAN_TESTS_BY=keep (main's fill) it lists them after all passed, and leaves the cones in
build/db for facts.py to keep, or says why it has none. A PR's check by cone that passed leaves main's cones with those it listed over them, which
facts.py offers main with its database; one by cone of which all that is reached runs lists cones too, each group's after its run: of what ran,
over main's cones, or of all tests when main's database has none. CLAWBAN_TESTS_BASE is what the PR is compared with. --cones only lists, all tests, and leaves their cones.
Usage: grouped.py [PACKAGE.. | --cones | --again LOG [test | asan | ubsan]]"""
import collections
import json
import os
import pathlib
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

import facts

# CLAWBAN_TEST_GROUPS=N for another number, to measure: each has its database, build/db/test-1 to -N.
GROUPS = int(os.environ.get("CLAWBAN_TEST_GROUPS") or 3)
# Seconds that the slowest packages took by themselves, and what any other takes. It only decides who goes with whom: when it is off, a run takes longer.
TAKES = {"mac": 41, "work": 32, "engine": 21, "t3": 11, "store": 12, "shell": 11, "board": 11, "webtest": 10, "ios": 9, "update": 8, "engine.main": 7, "rex": 7}
ANY = 5
# Blood makes one program of at most COHORT tests and makes one after the other, each for all that its tests reach: making one of mac's takes
# about as long as running all of its tests. A package with more tests is in PARTS parts, by its test files, each in a group of its own, so that its
# programs are made side by side. grouped_tests.py fails when a package has more than COHORT tests in one part.
COHORT = 1024
PARTS = {}
# More than these aren't late because the Mac is busy: something hangs.
MOST_LATE = 10
# --slowest of main's fill: more than there are tests, so that Blood names how long each took.
SLOWEST = 100000
# The limit of a late test's second run, in seconds, in place of the usual 30. On a full Mac a test that starts real programs (git, clove) can
# take longer than that and be right; one that hangs still ends red, at this limit.
AGAIN_SECONDS = 120


# Beside the databases in build/db, as main's fill leaves them and what is kept carries them (facts.BESIDE_DBS): which group each package or part
# was in when they were made, and how long each took, in seconds, as that fill measured with Blood's --slowest.
PLAN, TIMES = facts.BESIDE_DBS


def plan():
    """What build/db has of PLAN and TIMES: {} each that isn't there or can't be read."""
    def read(name):
        try:
            said = json.loads((facts.ROOT / "build/db" / name).read_text())
            return said if isinstance(said, dict) else {}
        except (OSError, ValueError):
            return {}
    return read(PLAN), read(TIMES)


def grouped(names, placed=None, times=None):
    """The packages in GROUPS lists, and the parts of one in PARTS ("mac#1"), no two of one package in the same list. It is given all there are
    each time, so that a package or a part is always in the same one, where its database is. Each that PLACED has (PLAN) stays where the databases
    have it; the others go, the slowest first, to the group that takes least, by TIMES where it was measured and by TAKES where not. Without
    PLACED, as main's fill from nothing begins, all are so split anew by TIMES: their databases are made then anyway."""
    if placed is None and times is None:
        placed, times = plan()
    placed, times = placed or {}, times or {}
    groups = [[] for _ in range(GROUPS)]
    package = lambda unit: unit.split("#")[0]
    takes = lambda unit: times[unit] if isinstance(times.get(unit), (int, float)) and times[unit] >= 0 else TAKES.get(package(unit), ANY) / PARTS.get(package(unit), 1)
    units = [f"{name}#{part}" if name in PARTS else name for name in names for part in range(1, PARTS.get(name, 1) + 1)]
    fixed = bool(placed) and all(type(n) is int and 1 <= n <= GROUPS for n in placed.values())
    rest = []
    for unit in units:
        if fixed and unit in placed:
            groups[placed[unit] - 1].append(unit)
        else:
            rest.append(unit)
    for unit in sorted(rest, key=lambda unit: (-takes(unit), unit)):
        free = [group for group in groups if package(unit) not in map(package, group)] or groups
        min(free, key=lambda group: sum(map(takes, group))).append(unit)
    if fixed:
        return groups
    # By the package that each began with: mac's first part, work, engine, where they were before mac had parts, and most others with them.
    return sorted(groups, key=lambda group: -TAKES.get(package(group[0]), ANY) if group else 0)


def measured(groups, results, took, place, there):
    """Each unit's seconds in a run of all tests: its group's, shared out by what Blood's --slowest says its tests took. A unit without
    tests that ran isn't there."""
    unit_of = {name: place[f] for f in there for name in there[f]}
    times = {}
    for (step, _), (_, said), seconds in zip(groups, results, took):
        spent = collections.Counter()
        for one in said.get("slowest") or []:
            if one.get("name") in unit_of and isinstance(one.get("elapsed_ms"), (int, float)):
                spent[unit_of[one["name"]]] += one["elapsed_ms"]
        for unit, ms in spent.items():
            times[unit] = round(seconds * ms / sum(spent.values()), 1)
    return times


def units(have):
    """Each .blood file's place in grouped(): its package, or in one of PARTS the part that it is in, by where its file stands among the
    package's test files. Others of that package are in the first part."""
    tests = collections.defaultdict(list)
    for f in sorted(facts.files()):
        if f.endswith("_tests.blood") and facts.owner(f, have) in PARTS:
            tests[facts.owner(f, have)].append(f)
    placed = {f: f"{name}#{1 + at * PARTS[name] // len(files)}" for name, files in tests.items() for at, f in enumerate(files)}
    return {f: placed.get(f) or (f"{name}#1" if name in PARTS else name) for f in facts.files() if f.endswith(".blood") and (name := facts.owner(f, have))}


def only(names):
    """Blood's words for these tests alone, behind a group's files: Blood refuses over 500 named tests, and with the files it asks for, its check
    goes on from that of main's run of them, which named tests would begin anew."""
    return [*(word for name in names for word in ("-k", name)), "--exact"]


def named(text):
    """The tests of a source file, as Blood names them."""
    space = re.search(r"^namespace ([\w.#]+)", text, re.M)
    return [f"{space[1] if space else ''}.{re.sub(r'\\([\"\\])', r'\1', title)}" for title in re.findall(r'^\s*test "((?:[^"\\]|\\.)*)"', text, re.M)]


def compared(there, ran):
    """What is wrong when these tests are there and those were run: two lists of names."""
    there, ran = collections.Counter(there), collections.Counter(ran)
    return [f"FAIL  in no group: {name}" for name in sorted(there - ran)] + [f"FAIL  {'in more than one group' if name in there else 'nobody knows of it'}: {name}" for name in sorted(ran - there)]


def told(said):
    """What Blood said of a group, as it says it without --json, for whatever didn't pass."""
    for one in said["refusals"]:
        yield f"FAIL  refused {one['name']}: {one['why']}"
    for one in said["choices"]:
        seen = one["observation"] or {}
        if one["refusal"] or seen.get("stop") != "Complete":
            yield f"FAIL  {one['name']}: {one['refusal'] or seen.get('stop', 'it has no result')}"
            yield from (f"  {line}" for part in ("detail", "stdout", "stderr") for line in seen.get(part, "").splitlines())
            if seen.get("rerun"):
                yield f"  rerun: {seen['rerun']}"


def run(step, asks):
    """The result of a group, or what came in place of one."""
    done = subprocess.run(["blood", "--db", f"build/db/{step}", "--json", "test", *asks], cwd=facts.ROOT, stdout=subprocess.PIPE, text=True)
    try:
        said = json.loads(done.stdout.strip().splitlines()[-1])
        return done.returncode, {**{key: said[key] for key in ("refusals", "choices", "ok")}, "slowest": said.get("slowest") or []}
    except (IndexError, ValueError, KeyError, TypeError):
        return done.returncode or 1, {"refusals": [{"name": step, "why": f"exit {done.returncode}, and no result: {done.stdout[-2000:]}"}], "choices": [], "ok": False}


def list_group(step, asks):
    """Runs `blood test --list --json` once for a group. Returns `(cones, names)`:
    - `(cones_dict, names_list)` when Blood reports non-empty cone hashes;
    - `(None, names_list)` on Blood 0.0.26+'s plan-only `--list` (`listing: true`, empty cones);
    - `(None, None)` on error, refusal, or unreadable output."""
    done = subprocess.run(["blood", "--db", f"build/db/{step}", "--json", "test", "--list", *asks], cwd=facts.ROOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        said = json.loads(done.stdout.strip().splitlines()[-1])
        choices = said["choices"]
        names = [one["name"] for one in choices]
        cones = {one["name"]: one["cone"] for one in choices}
    except (IndexError, ValueError, KeyError, TypeError):
        return None, None
    if done.returncode or said["refusals"]:
        return None, None
    if all(isinstance(cone, str) and cone for cone in cones.values()):
        return cones, names
    if said.get("listing") is True:
        return None, names
    return None, None


def cones_of(step, asks):
    """Each test's cone, as `blood test --list --json` names it, or None when they can't be told."""
    return list_group(step, asks)[0]


def cones_or_listed(step, asks):
    """Cones for a group from one `--list` call: real cone hashes when present, or plan-only `"listed"` markers on Blood 0.0.26+."""
    cones, names = list_group(step, asks)
    if cones is not None:
        return cones
    if names is not None:
        return {name: "listed" for name in names}
    return None


def is_ancestor(commit):
    """Whether COMMIT is an ancestor of HEAD in git."""
    return bool(commit) and subprocess.run(["git", "merge-base", "--is-ancestor", commit, "HEAD"], cwd=facts.ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0


def merge_base(ref):
    """`git merge-base HEAD REF`, or "" when git can't tell."""
    done = subprocess.run(["git", "merge-base", "HEAD", ref], cwd=facts.ROOT, capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 else ""


def reaching_of(ref, step):
    """Tests reaching the .blood files changed against REF via Blood 0.0.26+'s plan-only `--list --all-reaching`,
    or None when that can't be told (so all reached tests run)."""
    changed = facts.changed(ref)
    if changed is None:
        return None
    blood_files = [f for f in changed if f.endswith(".blood") and not f.startswith("../")]
    if any(not (facts.ROOT / f).is_file() for f in blood_files):
        return None
    if not blood_files:
        return set()
    done = subprocess.run(["blood", "--db", f"build/db/{step}", "--json", "test", "--list", "--all-reaching", *blood_files], cwd=facts.ROOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        said = json.loads(done.stdout.strip().splitlines()[-1])
        names = {one["name"] for one in said["choices"]}
    except (IndexError, ValueError, KeyError, TypeError):
        return None
    return None if done.returncode or said["refusals"] else names


def cones_from(results):
    """Each test's cone from a completed test run's JSON choices, or None when any choice lacks one."""
    cones = {}
    for _, said in results:
        for one in said.get("choices") or []:
            cone = one.get("cone")
            if not isinstance(cone, str) or not cone:
                return None
            cones[one["name"]] = cone
    return cones


def list_all(groups):
    """Lists every group once in parallel: `(cones_per_group_or_none, names_per_group_or_none)`."""
    with ThreadPoolExecutor(GROUPS) as pool:
        found = list(pool.map(lambda one: list_group(*one), groups))
    cones = [c for c, _ in found]
    names = [n for _, n in found]
    return (None if None in cones else cones), (None if None in names else names)


def listed(groups):
    """The cones of each group's tests, side by side, or None when those of one can't be told."""
    return list_all(groups)[0]


def kept_cones():
    """main's cones and their head, which facts.take left in build/db, or why there are none."""
    try:
        kept = json.loads((facts.ROOT / "build/db" / facts.CONES).read_text())
        if isinstance(kept["cones"], dict) and isinstance(kept["head"], str):
            return kept["cones"], kept["head"], ""
    except OSError:
        return {}, "", "main's database has no cones"
    except (ValueError, KeyError, TypeError):
        pass
    return {}, "", "main's cones can't be read"


def again(log, kind="test"):
    """Each test that LOG names as late (or as failed, "once"), or as failed with a sanitizer, by itself, one after the other: a test with
    AGAIN_SECONDS as its limit, one with a sanitizer with the limit it always has. 0 when all pass now. Of one that had failed and passes now it says
    "failed once, right alone"."""
    have, text = facts.packages(), pathlib.Path(log).read_text()
    # Blood also names one that passed, when it has several cases.
    names = re.findall(r"^(?:late|once)  (.*)$" if kind == "test" else r"^(\S.*) \(depth \d+, \w+\) native$(?!\n  pass )", text, re.M)
    place = units(have)
    group = {name: number for number, group in enumerate(grouped(have), 1) for f in place if place[f] in group for name in named((facts.ROOT / f).read_text())}
    # Each that failed has to be among them.
    bad = not names or kind != "test" and f" failed={len(names)} " not in text
    for name in names:
        code, said = run(f"test-{group[name]}", [f"--timeout={AGAIN_SECONDS}", name]) if kind == "test" else run(kind, [f"--{kind}", name])
        passed = not code and said["ok"] and [(one["name"], (one["observation"] or {}).get("stop")) for one in said["choices"]] == [(name, "Complete")]
        print(*told(said), f"{'ok  ' if passed else 'FAIL'}  {name}", sep="\n")
        if passed and kind == "test" and re.search(rf"^once  {re.escape(name)}$", text, re.M):
            print(f"failed once, right alone: {name}")
        bad |= not passed
    print(f"{len(names)} that {'came too late' if kind == 'test' else 'failed'} {'did so or failed again' if bad else 'passed'}: {'; '.join(names)}")
    return int(bad)


def leave(cones):
    """The cones of all tests, for facts.py: build/db/cones.ran.json, with the head and the tree of the repo that they are of."""
    git = lambda *args: subprocess.run(["git", *args], cwd=facts.ROOT, capture_output=True, text=True).stdout.strip()
    (facts.ROOT / "build/db").mkdir(parents=True, exist_ok=True)
    (facts.ROOT / "build/db/cones.ran.json").write_text(json.dumps({"all": True, "head": git("rev-parse", "HEAD"), "tree": git("rev-parse", "HEAD^{tree}"), "cones": cones}))


def steps(files, have, out):
    """Each group's step and what it asks Blood for, of these test files, or why that can't be told."""
    groups, place = [], units(have)
    for number, group in enumerate(grouped(have), 1):
        asks = facts.without(["blood", "--db", f"build/db/test-{number}", "test"], [f for f in files if place[f] in group], out)
        if isinstance(asks, str):
            return asks
        if asks:
            groups.append((f"test-{number}", asks))
    return groups


def only_cones():
    """grouped.py --cones: the cones of all tests, listed and left for facts.py, and nothing run: for what is kept when it has none."""
    have, out = facts.packages(), {name for step, name in facts.not_on_27() if step == "test" and facts.is_27()}
    groups = steps([f for f in facts.files() if f.endswith("_tests.blood") and facts.owner(f, have)], have, out)
    if isinstance(groups, str):
        print(groups)
        return 1
    cones, group_names = list_all(groups)
    if cones is not None:
        found = {name: cone for one in cones for name, cone in one.items()}
    elif group_names is not None:
        found = {name: "listed" for one in group_names for name in one}
    else:
        print("cones: none, as a cone can't be listed")
        return 1
    leave(found)
    print(f"cones: {len(found)} tests listed")
    return 0


def main(*names):
    have, out = facts.packages(), {name for step, name in facts.not_on_27() if step == "test" and facts.is_27()}
    # Every file, for a test may be in one that no group is given.
    there = {f: named((facts.ROOT / f).read_text()) for f in facts.files() if f.endswith(".blood") and facts.owner(f, have) and (not names or facts.owner(f, have) in names)}
    files = [f for f in there if f.endswith("_tests.blood")]
    groups, picks = steps(files, have, out), {}
    if isinstance(groups, str):
        print(groups)
        return 1
    if not groups:
        print("these packages have no tests of their own")
        # A PR's check by cone offers main its database with cones all the same: main's, which hold, as it reaches no test; without those, all listed.
        if os.environ.get("CLAWBAN_TESTS_BY", "") == "cone":
            kept, said = kept_cones()[0], "main's, of {} tests"
            if not kept:
                everyone = steps([f for f in facts.files() if f.endswith("_tests.blood") and facts.owner(f, have)], have, out)
                cones_all, names_all = (None, None) if isinstance(everyone, str) else list_all(everyone)
                if cones_all is not None:
                    kept, said = {name: cone for one in cones_all for name, cone in one.items()}, "{} tests listed"
                elif names_all is not None:
                    kept, said = {name: "listed" for one in names_all for name in one}, "{} tests listed"
            if kept:
                leave(kept)
            print(f"cones: {said.format(len(kept))}" if kept else "cones: none, as a cone can't be listed")
        return 0
    by, left, head, cones, reached_by_list, reaching_complete = os.environ.get("CLAWBAN_TESTS_BY", ""), [], "", None, False, False
    base_ref = os.environ.get("CLAWBAN_TESTS_BASE") or "origin/main"
    if by == "cone":
        kept, head, why = kept_cones()
        why = why or facts.whole_why(base_ref, have, scope=names or None)
        if not why:
            cones, group_names = list_all(groups)
            if cones is None:
                # Blood 0.0.26+ made `test --list` plan-only (`cone: ""`); diff against `head` (main's kept DB) so commits between `head` and `base_ref` are covered.
                if group_names is None:
                    why = "a cone can't be listed"
                elif not is_ancestor(head):
                    why = f"main's kept head {head[:9]} is not behind HEAD"
                elif head_why := facts.whole_why(head, have, scope=names or None):
                    why = head_why
                elif (reaching := reaching_of(head, groups[0][0])) is None:
                    why = "a cone can't be listed"
                else:
                    reached_by_list = True
                    all_listed = {name for one in group_names for name in one}
                    reaching_complete = reaching <= all_listed
                    left = sorted(name for one in group_names for name in one if name in kept and name not in reaching)
                    picked = [(step, asks, [name for name in one if name not in kept or name in reaching], len(one)) for (step, asks), one in zip(groups, group_names)]
                    groups = [(step, asks) for step, asks, chosen, _ in picked if chosen]
                    picks = {step: chosen for step, _, chosen, of in picked if chosen and len(chosen) < of}
                    print(f"left out: {len(left)} tests, as each reaches the same code as main's green run of {head[:9]} (their cones are the same)")
        if why:
            print(f"all that is reached runs: {why}")
        elif not reached_by_list:
            # Those whose cone is main's reach exactly the code that its green run had, and are left out. When in doubt, it runs.
            left = sorted(name for one in cones for name, cone in one.items() if kept.get(name) == cone)
            picked = [(step, asks, [name for name, cone in one.items() if kept.get(name) != cone], len(one)) for (step, asks), one in zip(groups, cones)]
            groups = [(step, asks) for step, asks, chosen, _ in picked if chosen]
            # Of a group of which all run, nothing more is said: Blood is asked as by main's run.
            picks = {step: chosen for step, _, chosen, of in picked if chosen and len(chosen) < of}
            print(f"left out: {len(left)} tests, as each reaches the same code as main's green run of {head[:9]} (their cones are the same)")
    started = time.monotonic()
    # A PR's check of which all that is reached runs lists cones too, each group's right after its run, while the others still run: green, it offers
    # main its database with them (facts.offer), so that the next PRs run only what they change, without waiting for a --cones. Of what ran, over
    # main's cones, which hold for what the PR doesn't reach; without those, of all tests, and of a group that doesn't run beside the others.
    whole, base, listing_asks = by == "cone" and cones is None and not reached_by_list, {}, {}
    if whole and kept and names:
        base, listing_asks = kept, dict(groups)
    elif whole:
        everyone = steps([f for f in facts.files() if f.endswith("_tests.blood") and facts.owner(f, have)], have, out) if names else groups
        listing_asks = None if isinstance(everyone, str) else dict(everyone)
    def timed(one):
        step, asks = one
        # main's fill asks how long each test took, for TIMES: as many as there are.
        result = run(step, [*asks, *only(picks[step])] if step in picks else [*asks, *(["--slowest", str(SLOWEST)] if by == "keep" else [])])
        ended = time.monotonic() - started
        mine = {}
        if listing_asks and step in listing_asks:
            mine = cones_from([result])
            if mine is None:
                mine = cones_or_listed(step, listing_asks[step])
        return result, ended, mine, time.monotonic() - started - ended
    with ThreadPoolExecutor(GROUPS) as pool:
        runs = [pool.submit(timed, one) for one in groups]
        idle = [pool.submit(cones_or_listed, step, asks) for step, asks in (listing_asks or {}).items() if step not in dict(groups)]
        results, took, coned, listing = zip(*(one.result() for one in runs)) if groups else ((), (), (), ())
        coned = [*coned, *(one.result() for one in idle)]
    # How long each group took, to standard error, which check.sh shows: whether the tests wait for each other in one group while the others are done.
    for (step, asks), seconds in zip(groups, took):
        files = [f for f in asks if f.endswith(".blood")]
        big = sorted({facts.owner(f, have) for f in files} & set(TAKES), key=lambda name: -TAKES[name])
        print(f"group {step}: {len(files)} test files, of the large packages {', '.join(big) or 'none'}; {seconds:.0f} s", file=sys.stderr)
    bad = [f"FAIL  {step} ended with {code}" for (step, _), (code, said) in zip(groups, results) if code or not said["ok"]]
    for _, said in results:
        for line in told(said):
            print(line)
    choices = [one for _, said in results for one in said["choices"]]
    refused = sum(len(said["refusals"]) for _, said in results) + sum(bool(one["refusal"]) for one in choices)
    # A group that didn't come to its tests has said why.
    wrong = [] if refused else compared([name for f in there for name in there[f] if name not in out], [one["name"] for one in choices] + left)
    reused = sum(one["cached"] for one in choices)
    stops = {one["name"]: (one["observation"] or {}).get("stop") for one in choices if not one["refusal"]}
    failed = sum(stop != "Complete" for stop in stops.values())
    # Blood ended these for their time, or their name says that they depend on speed.
    late = [name for name, stop in stops.items() if stop == "Timeout" or stop != "Complete" and "(timed)" in name]
    # In a PR's check, also those that failed otherwise.
    once = [name for name, stop in stops.items() if stop != "Complete" and name not in late] if os.environ.get("CLAWBAN_AGAIN_FAILED") else []
    # And nothing else is wrong, with a group neither.
    is_late = 0 < failed == len(late) + len(once) <= MOST_LATE and not refused and not wrong and all({*late, *once} & {one["name"] for one in said["choices"]} for code, said in results if code or not said["ok"])
    bad += wrong
    if not bad and (failed or refused):
        bad = ["FAIL  Blood calls it good, and not all passed"]
    for line in bad:
        print(line)
    # main's fill: what is kept has the cones of all tests, of this head. It says why when it has none.
    # Of one that is only late, too: check.sh runs those again, and keeps or offers nothing unless they pass then.
    right = is_late or not bad and not failed and not refused
    if by == "keep":
        # Which group each was in, for the checks that begin from this database; and, from a run of all from nothing, how long each took.
        if right and not names:
            here = facts.ROOT / "build/db"
            here.mkdir(parents=True, exist_ok=True)
            (here / PLAN).write_text(json.dumps({unit: n for n, group in enumerate(grouped(have), 1) for unit in group}, sort_keys=True))
            if choices and not reused and (times := measured(groups, results, took, units(have), there)):
                (here / TIMES).write_text(json.dumps(times, sort_keys=True))
                print(f"times: {len(times)} packages and parts measured; the groups took {', '.join(f'{seconds:.0f} s' for seconds in took)}", file=sys.stderr)
        found = None
        if right and not names:
            ran_cones = cones_from(results)
            found = [ran_cones] if ran_cones is not None else listed(groups)
        if found is not None:
            leave({name: cone for one in found for name, cone in one.items()})
        why = "not all passed" if not right else "not all packages ran" if names else "a cone can't be listed" if found is None else ""
        print(f"cones: {'none, as ' + why if why else str(sum(map(len, found))) + ' tests listed'}")
    # A PR's check that passed: main's cones, with those of what it listed over them, for main to take when it is merged as it was checked. What
    # it didn't list reaches nothing that the PR changed, and has main's cone still.
    elif by == "cone" and cones is not None and right:
        leave({**kept, **{name: cone for one in cones for name, cone in one.items()}})
    elif by == "cone" and reached_by_list and right and reaching_complete:
        ran_cones = cones_from(results) if groups else {}
        if ran_cones is not None:
            leave({**kept, **ran_cones})
    elif whole:
        found = None if not right or listing_asks is None or None in coned else coned
        # On Blood 0.0.26+ (cones from run results), a partial run must not merge over `kept` if commits landed between `head` and `base_ref`.
        if found is not None and names and kept and cones_from(results) is not None and head != merge_base(base_ref):
            found = None
        if found is not None:
            leave({**base, **{name: cone for one in found for name, cone in one.items()}})
        why = "not all passed" if not right else "a cone can't be listed" if found is None else ""
        print(f"cones: {'none, as ' + why if why else str(sum(map(len, found))) + ' tests listed, at most ' + format(max(listing), '.0f') + ' s after a group'}")
    gone = f", {len(left)} were left out, as the same code as main's green run of {head[:9]}" if left else ""
    print(f"{len(choices) + len(left)} tests in {len(groups)} groups{'' if bad else ', each in exactly one'}: {len(choices) - reused} ran and {reused} were reused{gone}, failed={failed} refused={refused}")
    if is_late:
        print(*(f"late  {name}" for name in late), *(f"once  {name}" for name in once), sep="\n")
    return 75 if is_late else int(bool(bad))


if __name__ == "__main__":
    sys.exit(again(*sys.argv[2:]) if sys.argv[1:2] == ["--again"] else only_cones() if sys.argv[1:] == ["--cones"] else main(*sys.argv[1:]))
