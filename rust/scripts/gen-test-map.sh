#!/bin/bash
# Tracks which Swift tests the Rune port has ported. rust/docs/test-map/README.md explains the format.
#   gen-test-map.sh           every file in Tests/ClawbanTests/, its test count, and how many are mapped
#   gen-test-map.sh --check   the Swift test files no stage has claimed, then the ones only partly mapped
# Either way it fails when a stage's file has a malformed row or names a Swift test that doesn't exist.
set -euo pipefail
cd "$(dirname "$0")/../.."

case "${1:-}" in
    "" | --check) ;;
    *) echo "usage: gen-test-map.sh [--check]" >&2; exit 2 ;;
esac

python3 - "${1:-}" <<'PY'
import pathlib, re, sys

swift = {}
for path in sorted(pathlib.Path("Tests/ClawbanTests").rglob("*.swift")):
    swift[path.name] = set(re.findall(r"^\s*(?:@\w+\s+)*func (test\w*)", path.read_text(), re.M))

mapped, problems = {}, []
for path in sorted(pathlib.Path("rust/docs/test-map").glob("S*.md")):
    for number, line in enumerate(path.read_text().splitlines(), 1):
        if not line.startswith("|") or re.fullmatch(r"[|\s:-]+", line) or line.startswith("| Swift file"):
            continue
        cells = [cell.strip().strip("`") for cell in line.strip().strip("|").split("|")]
        where = f"{path}:{number}"
        if len(cells) != 3 or not all(cells):
            problems.append(f"{where}: want three filled cells: Swift file, Swift test, Rust test path or `deferred: reason`")
            continue
        file, test, rust = cells
        if file not in swift:
            problems.append(f"{where}: no {file} in Tests/ClawbanTests")
        elif test not in swift[file]:
            problems.append(f"{where}: no {test} in {file}")
        elif rust == "deferred:":
            problems.append(f"{where}: say why {test} is deferred")
        elif test in mapped.setdefault(file, {}):
            problems.append(f"{where}: {test} is already mapped in {mapped[file][test]}")
        else:
            mapped[file][test] = where

tested = {file: tests for file, tests in swift.items() if tests}
if sys.argv[1] == "--check":
    unclaimed = [file for file in tested if file not in mapped]
    partial = [file for file in mapped if len(mapped[file]) < len(swift[file])]
    for file in unclaimed:
        print(file)
    for file in partial:
        print(f"{file} (partly mapped: {len(mapped[file])} of {len(swift[file])})")
    print(f"{len(unclaimed)} of {len(tested)} Swift test files unclaimed, {len(partial)} partly mapped", file=sys.stderr)
else:
    print("| Swift file | Tests | Mapped |\n| --- | ---: | ---: |")
    for file, tests in swift.items():
        print(f"| {file} | {len(tests)} | {len(mapped.get(file, {}))} |")
    total, done = sum(map(len, swift.values())), sum(map(len, mapped.values()))
    print(f"\n{len(swift)} files ({len(tested)} with tests), {total} tests, {done} mapped")

for problem in problems:
    print(problem, file=sys.stderr)
sys.exit(bool(problems))
PY
