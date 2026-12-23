#!/usr/bin/env python3
"""What check.sh can tell without Blood: who depends on whom, and how many lines each step has. facts.py deps | lines | lint"""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CODE = {".blood", ".c", ".h", ".m", ".metal", ".py", ".sh", ".swift"}


def files():
    """Our own files as git sees them, also new ones; the trials are not part of the app."""
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], cwd=ROOT, check=True, capture_output=True, text=True)
    return sorted(f for f in set(listed.stdout.splitlines()) if not f.startswith("spikes/") and (ROOT / f).is_file())


def allowed():
    """The table under "Packages" in AGENTS.md: package -> (packages it may use, whether it may have native code)."""
    rows = re.findall(r"^\| `([\w.]+)` \| ([^|]*) \| (yes|no) \|", (ROOT / "AGENTS.md").read_text(), re.M)
    return {name: (set(re.findall(r"`([\w.]+)`", deps)), native == "yes") for name, deps, native in rows}


def deps():
    table, bad = allowed(), []
    if not table:
        bad.append("AGENTS.md has no table of packages")
    for manifest in (f for f in files() if pathlib.PurePath(f).name == "package.blood"):
        text = re.sub(r"//.*", "", (ROOT / manifest).read_text())
        name = re.search(r'Package\s*\{\s*name:\s*"([^"]+)"', text)
        used = re.findall(r'\bDep\s*\{\s*name:\s*"([^"]+)"', text)
        if not name or len(used) != len(re.findall(r"\bDep\s*\{", text)):
            bad.append(f"{manifest}: name must come first in Package and in every Dep")
        elif name[1] not in table:
            bad.append(f"{manifest}: {name[1]} is not in the table of packages in AGENTS.md")
        else:
            may, native = table[name[1]]
            bad += [f"{manifest}: {name[1]} may not depend on {d}" for d in used if d not in may]
            if not native and "c_sources" in text:
                bad.append(f"{manifest}: {name[1]} may not have native code")
    return bad


def lines():
    steps, paths, count, generated, bad = [], {}, {}, 0, []
    for row in (ROOT / "scripts/budget.txt").read_text().splitlines():
        if row and not row.startswith("#"):
            step, product, tests, *own = row.split()
            steps.append((step, int(product), int(tests)))
            count[step] = [0, 0]
            paths |= {p: step for p in own}
    for f in files():
        path = pathlib.PurePath(f)
        n = len((ROOT / f).read_text().splitlines()) if path.suffix in CODE or path.suffix == ".lock" else 0
        if path.suffix == ".lock" or "generated" in path.parts:
            generated += n
        elif path.suffix in CODE:
            fits = [p for p in paths if f == p or f.startswith(p + "/")]
            if fits:
                count[paths[max(fits, key=len)]][f.endswith("_tests.blood") or f.startswith("scripts/")] += n
            else:
                bad.append(f"{f} belongs to no step in scripts/budget.txt")
    for step, *most in steps:
        for have, limit, kind in zip(count[step], most, ("product", "tests")):
            if have > limit:
                bad.append(f"step {step} has {have} lines of {kind}, {have - limit} over its budget")
        if any(count[step]):
            print("step {}: product {:,} of {:,}, tests {:,} of {:,}".format(step, count[step][0], most[0], count[step][1], most[1]))
    print(f"generated: {generated:,}")
    return bad


def lint():
    """Reads `blood --json lint` from standard input. It also reports on Blood's own packages, which aren't ours to mend."""
    found = json.load(sys.stdin).get("findings")
    if found is None:
        return ["blood lint gave no findings; see check"]
    own = {name for name in allowed() if (ROOT / name / "package.blood").is_file()}
    return [f"{f['def_name']}: {f['rule']}: {f['message']}" for f in found if f["def_name"].split(".")[0] in own]


if __name__ == "__main__":
    problems = {"deps": deps, "lines": lines, "lint": lint}[sys.argv[1]]()
    for problem in problems:
        print(problem)
    sys.exit(bool(problems))
