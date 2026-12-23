#!/bin/bash
# Tracks which Swift tests the Rune port has ported. rust/docs/test-map/README.md explains the format.
#   gen-test-map.sh           every Swift test file there was, its test count, and how many are mapped
#   gen-test-map.sh --check   fails when a Swift test has no row, and lists the files with one
# The Swift tests are gone; their names are in rust/docs/test-map/swift-tests.txt.
# Either way it fails when a stage's file has a malformed row, names a Swift test or a Rust test that doesn't exist, or
# defers a test without saying which Rust test covers it, that it isn't needed, or that it is an open gap.
set -euo pipefail
cd "$(dirname "$0")/../.."

case "${1:-}" in
    "" | --check) ;;
    *) echo "usage: gen-test-map.sh [--check]" >&2; exit 2 ;;
esac

python3 - "${1:-}" <<'PY'
import pathlib, re, sys

# A line per file, and under it an indented one per test.
SWIFT_TESTS = pathlib.Path("rust/docs/test-map/swift-tests.txt")
swift = {}
for line in SWIFT_TESTS.read_text().splitlines():
    if line.startswith("  "):
        swift[file].add(line.strip())
    elif not line.startswith("#"):
        file = line
        swift[file] = set()
if (len(swift), sum(map(len, swift.values()))) != (179, 1789):
    sys.exit(f"{SWIFT_TESTS} is frozen at 179 files and 1789 tests, and isn't that any more")

# The names of the Rust side's tests, those a macro makes among them. A function that isn't a test proves nothing.
rust_names = set()
for folder in ("apps", "bins", "crates", "scripts"):
    for path in pathlib.Path("rust", folder).rglob("*.*"):
        if path.suffix in (".rs", ".py") and "target" not in path.parts:
            text = path.read_text()
            rust_names.update(re.findall(r"#\[test\]\s*(?:#\[[^\n]*\]\s*|//[^\n]*\n\s*)*fn (\w+)", text))
            rust_names.update(re.findall(r"\bdef (test_\w+)", text))
            for macro in text.split("\nwebkit_tests! {")[1:]:
                rust_names.update(re.findall(r"^    fn (\w+)\(\)", macro, re.M))
            if path.name == "goldens.rs":
                rust_names.update(re.findall(r"^\s+(\w+)(?: =>|:) ", text, re.M))


def names_a_test(text):
    # A name of one word counts only at the end of a path, since it could be any word.
    named = re.findall(r"\b\w+_\w+\b", text) + re.findall(r"::(\w+)\b(?!::)", text)
    return any(name in rust_names for name in named)


# What the stages say, outside their tables, of tests that another stage deferred: (file, paragraph) by Swift test.
prose = {}
for path in sorted(pathlib.Path("rust/docs/test-map").glob("S*.md")):
    for part in re.split(r"\n(?= *- |\n|\|)", path.read_text()):
        if not part.lstrip().startswith("|"):
            for test in set(re.findall(r"\btest[A-Z]\w+", part)):
                prose.setdefault(test, []).append((path.name, part))


def is_covered(test, deferred_in):
    for file, part in prose.get(test, []):
        # A list under the test's line says it part by part.
        if file != deferred_in and (names_a_test(part) or part.rstrip().endswith("part by part:")):
            return True
    return False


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
            problems.append(f"{where}: no {file} in {SWIFT_TESTS}")
        elif test not in swift[file]:
            problems.append(f"{where}: no {test} in {file}")
        elif rust.startswith("deferred:"):
            why = rust.removeprefix("deferred:").strip()
            if why.startswith(("not needed,", "open gap,")) or is_covered(test, path.name):
                mapped.setdefault(file, {})[test] = where
            else:
                problems.append(f"{where}: name the Rust test that covers {test}, or say `not needed, why` or `open gap, why`")
        elif not names_a_test(rust):
            problems.append(f"{where}: no Rust test is called what {test} is mapped to")
        elif test in mapped.setdefault(file, {}):
            problems.append(f"{where}: {test} is already mapped in {mapped[file][test]}")
        else:
            mapped[file][test] = where

if sys.argv[1] == "--check":
    unclaimed = [file for file in swift if file not in mapped]
    partial = [file for file in mapped if len(mapped[file]) < len(swift[file])]
    for file in unclaimed:
        print(file)
    for file in partial:
        print(f"{file} (partly mapped: {len(mapped[file])} of {len(swift[file])})")
    print(f"{len(unclaimed)} of {len(swift)} Swift test files unclaimed, {len(partial)} partly mapped", file=sys.stderr)
    if unclaimed or partial:
        problems.append("every Swift test needs a row: see rust/docs/test-map/README.md")
else:
    print("| Swift file | Tests | Mapped |\n| --- | ---: | ---: |")
    for file, tests in swift.items():
        print(f"| {file} | {len(tests)} | {len(mapped.get(file, {}))} |")
    total, done = sum(map(len, swift.values())), sum(map(len, mapped.values()))
    print(f"\n{len(swift)} files, {total} tests, {done} mapped")

for problem in problems:
    print(problem, file=sys.stderr)
sys.exit(bool(problems))
PY
