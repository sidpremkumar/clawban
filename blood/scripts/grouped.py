#!/usr/bin/env python3
"""Runs the tests of these packages, or all, in GROUPS groups side by side. Blood runs the tests of one test program after those of another, so a
whole run in one process leaves most of the Mac idle. Each group has a database of its own, as two commands at once in one cancel each other.

It fails unless each test that the source has was in exactly one group, whatever Blood says of the groups themselves. The last line says how many ran and
how many Blood took over from an earlier run, as nothing that they reach has changed: together they are all.
Usage: grouped.py [PACKAGE..]"""
import collections
import json
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import facts

GROUPS = 3
# Seconds that the slowest packages took by themselves, and what any other takes. It only decides who goes with whom: when it is off, a run takes longer.
TAKES = {"mac": 41, "work": 32, "engine": 21, "t3": 11, "store": 12, "shell": 11, "board": 11, "webtest": 10, "ios": 9, "update": 8, "engine.main": 7, "rex": 7}
ANY = 5


def grouped(names):
    """The packages in GROUPS lists. It is given all there are each time, so that a package is always in the same one, where its database is."""
    groups = [[] for _ in range(GROUPS)]
    takes = lambda name: TAKES.get(name, ANY)
    for name in sorted(names, key=lambda name: (-takes(name), name)):
        min(groups, key=lambda group: sum(map(takes, group))).append(name)
    return groups


def named(text):
    """The tests of a source file, as Blood names them."""
    space = re.search(r"^namespace ([\w.#]+)", text, re.M)
    return [f"{space[1] if space else ''}.{title}" for title in re.findall(r'^\s*test "((?:[^"\\]|\\.)*)"', text, re.M)]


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


def run(number, asks):
    """The result of a group, or what came in place of one."""
    step = f"test-{number}"
    done = subprocess.run([facts.ROOT / "scripts/kept.py", "run", step, "blood", "--db", f"build/db/{step}", "--json", "test", *asks], cwd=facts.ROOT, stdout=subprocess.PIPE, text=True)
    try:
        said = json.loads(done.stdout.strip().splitlines()[-1])
        return done.returncode, {key: said[key] for key in ("refusals", "choices", "ok")}
    except (IndexError, ValueError, KeyError, TypeError):
        return done.returncode or 1, {"refusals": [{"name": f"group {number}", "why": f"exit {done.returncode}, and no result: {done.stdout[-2000:]}"}], "choices": [], "ok": False}


def main(*names):
    have, out = facts.packages(), {name for step, name in facts.not_on_27() if step == "test" and facts.is_27()}
    # Every file, for a test may be in one that no group is given.
    there = {f: named((facts.ROOT / f).read_text()) for f in facts.files() if f.endswith(".blood") and facts.owner(f, have) and (not names or facts.owner(f, have) in names)}
    files = [f for f in there if f.endswith("_tests.blood")]
    groups = []
    for number, group in enumerate(grouped(have), 1):
        asks = facts.without(["blood", "--db", f"build/db/test-{number}", "test"], [f for f in files if facts.owner(f, have) in group], out)
        if isinstance(asks, str):
            return [asks]
        if asks:
            groups.append((number, asks))
    if not groups:
        print("these packages have no tests of their own")
        return []
    with ThreadPoolExecutor(GROUPS) as pool:
        results = list(pool.map(lambda one: run(*one), groups))
    bad = [f"FAIL  group {number} ended with {code}" for (number, _), (code, said) in zip(groups, results) if code or not said["ok"]]
    for _, said in results:
        for line in told(said):
            print(line)
    choices = [one for _, said in results for one in said["choices"]]
    refused = sum(len(said["refusals"]) for _, said in results) + sum(bool(one["refusal"]) for one in choices)
    # A group that didn't come to its tests has said why.
    if not refused:
        bad += compared([name for f in there for name in there[f] if name not in out], [one["name"] for one in choices])
    reused = sum(one["cached"] for one in choices)
    failed = sum((one["observation"] or {}).get("stop") != "Complete" for one in choices if not one["refusal"])
    if not bad and (failed or refused):
        bad = ["FAIL  Blood calls it good, and not all passed"]
    for line in bad:
        print(line)
    print(f"{len(choices)} tests in {len(groups)} groups{'' if bad else ', each in exactly one'}: {len(choices) - reused} ran and {reused} were reused, failed={failed} refused={refused}")
    return bad


if __name__ == "__main__":
    sys.exit(bool(main(*sys.argv[1:])))
