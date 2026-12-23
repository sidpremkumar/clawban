#!/usr/bin/env python3
"""Writes swift_strings.txt and swift_labels.txt: what the Swift app says about missions, for tests/parity.rs.

Run from the root of the repository: python3 rust/crates/clawban-domain/src/mission/fixtures/extract.py [commit]

Each string literal is one line, "file:line<TAB>text". Literals joined with + are one text, an interpolation is {}
(what is quoted inside it is a text of its own), and a line break is \\n.
"""

import pathlib
import re
import subprocess
import sys

COMMIT = sys.argv[1] if len(sys.argv) > 1 else "b0cd3ab"
HERE = pathlib.Path(__file__).parent
# The file, and the first and last line to read: a marker each, or None for all of it.
SOURCES = [
    ("Models/Missions.swift", None, None),
    ("Services/MissionPlanValidator.swift", None, None),
    ("Services/MissionPlanDigest.swift", None, None),
    ("Services/MissionMates.swift", None, None),
    ("Services/MCPTools.swift", "// MARK: Missions", "// MARK: Message board"),
    ("Services/MCPTools.swift", 'static let sections = "Use these', "/// `sections` for a mission stage"),
    ("Services/LinearSync.swift", "m.linearNote = ", "rejections.append"),
    ("Views/MissionViews.swift", "let unsearched = ", "var body: some View"),
]
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", '"': '"', "\\": "\\", "'": "'"}


def literal(src, i, out):
    """Reads the literal that opens at src[i]; returns its text and where it ends."""
    start, text = i, ""
    multi = src.startswith('"""', i)
    close = '"""' if multi else '"'
    i += len(close)
    while not src.startswith(close, i):
        if src[i] != "\\":
            text += src[i]
            i += 1
        elif src[i + 1] == "(":
            i = code(src, i + 2, out, nested=True)
            text += "{}"
        elif src[i + 1] == "\n":
            i += 2
        elif src[i + 1] == "u":
            end = src.index("}", i)
            text += chr(int(src[i + 3 : end], 16))
            i = end + 1
        else:
            text += ESCAPES[src[i + 1]]
            i += 2
    if multi:
        indent = re.search(r"\n([ ]*)$", src[start:i]).group(1)
        text = "\n".join(l.removeprefix(indent) for l in text.split("\n")[1:-1])
    return text, i + len(close)


def code(src, i, out, nested=False):
    """Collects the literals of the code from src[i] to the end; if `nested`, to the ) that closes it."""
    depth = 0
    last = None  # Where the last text ended, and its place in `out`.
    while i < len(src):
        if src.startswith("//", i):
            i = src.index("\n", i)
        elif src[i] == '"':
            line, inner = src.count("\n", 0, i) + 1, []
            text, end = literal(src, i, inner)
            if last and re.fullmatch(r"\s*\+\s*", src[last[0] : i]):
                out[last[1]][1] += text
            else:
                out.append([line, text])
                last = (end, len(out) - 1)
            last = (end, last[1])
            out.extend(inner)
            i = end
        else:
            if src[i] == ")" and depth == 0 and nested:
                return i + 1
            depth += {"(": 1, ")": -1}.get(src[i], 0)
            i += 1
    return i


def labels(src):
    """The cases of each enum, and what each `var` that switches over them returns: (enum, var, case, text)."""
    for enum in re.finditer(r"^( *)enum (\w+): String.*?\n\1\}", src, re.M | re.S):
        body = enum.group(0)
        raw = {}
        for case in re.finditer(r"^ *case ([a-z][^:\n]*)$", body, re.M):
            for one in case.group(1).split("//")[0].split(","):
                name, _, value = one.partition("=")
                raw[name.strip()] = value.strip().strip('"') or name.strip()
        for var in re.finditer(r"var (label|shortLabel): String \{( [^\n]*|\n.*?\n    )\}", body, re.S):
            either = re.search(r'self == \.(\w+) \? "(.*?)" : "(.*?)"', var.group(2))
            if either:
                other = next(name for name in raw if name != either[1])
                yield enum.group(2), var.group(1), raw[either[1]], either[2]
                yield enum.group(2), var.group(1), raw[other], either[3]
            for name, text in re.findall(r'case \.(\w+): (?:return )?"([^"\\]*)"', var.group(2)):
                yield enum.group(2), var.group(1), raw[name], text


def main():
    strings, names = [], []
    for path, first, last in SOURCES:
        show = ["git", "show", f"{COMMIT}:Sources/Clawban/{path}"]
        src = subprocess.run(show, check=True, capture_output=True, text=True).stdout
        names += labels(src)
        if first:
            start = src.index(first)
            end = src.index(last, start)
            src = "\n" * src.count("\n", 0, start) + src[start:end]
        found = []
        code(src, 0, found)
        file = path.split("/")[-1]
        for line, text in found:
            escaped = text.replace("\\", "\\\\").replace("\n", "\\n")
            strings.append(f"{file}:{line}\t{escaped}")
    # Shown by its raw value.
    pulls = "Sources/Clawban/Services/PullRequests.swift"
    show = ["git", "show", f"{COMMIT}:{pulls}"]
    src = subprocess.run(show, check=True, capture_output=True, text=True).stdout
    states = re.search(r"enum PRState: String.*\n    case (.*)", src)[1]
    strings += [f"PullRequests.swift:0\t{state}" for state in states.split(", ")]
    head = f"# From the Swift sources at {COMMIT} by extract.py. Don't edit.\n"
    (HERE / "swift_strings.txt").write_text(head + "\n".join(strings) + "\n")
    (HERE / "swift_labels.txt").write_text(head + "\n".join("\t".join(n) for n in names) + "\n")


main()
