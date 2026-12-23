#!/bin/bash
# Fails when the workspace breaks the layout rules in AGENTS.md: file and folder sizes, dependency edges, and where
# `unsafe` and the banned calls may appear.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo metadata --no-deps --format-version 1 | python3 -c '
import json, os, re, sys

MAX_LINES, MAX_TEST_LINES, MAX_FILES = 800, 1000, 40
ANY = None

# Allowed edges between workspace crates; dev and build dependencies count too.
EDGES = {
    "clawban-domain": set(),
    "clawban-rex-protocol": set(),
    "clawban-store": {"clawban-domain"},
    "clawban-integrations": {"clawban-domain", "clawban-rex-protocol"},
    "clawban-engine": {"clawban-domain", "clawban-store", "clawban-integrations"},
    "clawban-mcp": {"clawban-domain", "clawban-engine"},
    "clawban-kit": set(),
    "clawban-mac": ANY,
    "clawban-ios": ANY,
    "clawban-workbench": ANY,
    "clawban-mcp-bridge": set(),
    "clawban-rex-hook": {"clawban-rex-protocol"},
}
MAY_USE_RUNE = {"clawban-kit", "clawban-mac", "clawban-ios", "clawban-workbench"}
# Crates whose third-party dependencies are a closed list as well.
ONLY = {"clawban-rex-protocol": {"serde", "serde_json"}}

# A name ending in "/" is a folder; anything else is one file.
UNSAFE_MODULES = [
    "crates/clawban-kit/src/webview.rs", "crates/clawban-kit/src/webview/",
    "crates/clawban-kit/src/effects/native/layers.rs",
    "apps/ios/src/ffi.rs", "apps/ios/src/ffi/",
    "apps/mac/src/platform.rs", "apps/mac/src/platform/",
]
BANNED_CALL_SITES = [
    "crates/clawban-domain/src/time.rs",
    "crates/clawban-store/src/paths.rs",
    "crates/clawban-integrations/src/process.rs", "crates/clawban-integrations/src/process/",
    "crates/clawban-kit/src/webview/tests.rs",
    "bins/clawban-rex-hook/src/main.rs",
    "bins/clawban-mcp-bridge/src/main.rs", "bins/clawban-mcp-bridge/src/launch.rs",
    "apps/mac/src/main.rs", "apps/ios/src/lib.rs", "apps/workbench/src/main.rs",
]
# Lint groups that would switch the bans off along with everything else.
GROUPS = {"warnings", "clippy::all", "clippy::style"}

problems = []

def within(path, sites):
    return any(path.startswith(site) if site.endswith("/") else path == site for site in sites)

def strip(source):
    """The source without comments and string contents, so only code is searched."""
    token = re.compile(
        r"//[^\n]*|/\*.*?\*/|b?r(#*)\".*?\"\1|\"(?:\\.|[^\"\\])*\"|\x27(?:\\.|[^\x27\\])\x27", re.S)
    return token.sub(lambda m: "\"\"" if "\"" in m.group()[:3 + len(m.group(1) or "")] else " ", source)

metadata = json.load(sys.stdin)
crates = {package["name"]: package for package in metadata["packages"]}
rune_sources = set()

for name, package in sorted(crates.items()):
    if name not in EDGES:
        problems.append(f"{name}: not in the layer list; add it to AGENTS.md and check-layout.sh")
        continue
    for dep in package["dependencies"]:
        target = dep["name"]
        if dep.get("path") or target in EDGES:
            if EDGES[name] is not ANY and target not in EDGES[name]:
                problems.append(f"{name} -> {target}: this dependency edge is not allowed")
        elif target == "rune" or target.startswith("rune-"):
            rune_sources.add(dep["source"])
            if name not in MAY_USE_RUNE:
                problems.append(f"{name} -> {target}: only the kit and the apps may use Rune")
        elif name in ONLY and target not in ONLY[name]:
            problems.append(f"{name} -> {target}: this crate depends on {sorted(ONLY[name])} only")
    manifest = open(package["manifest_path"]).read()
    if not re.search(r"^\[lints\]\s*\nworkspace\s*=\s*true", manifest, re.M):
        problems.append(f"{name}: Cargo.toml must have `[lints] workspace = true`")
if len(rune_sources) > 1:
    problems.append(f"Rune is pinned more than once: {sorted(rune_sources)}")

for folder, folders, files in os.walk("."):
    folders[:] = sorted(f for f in folders if f != "target" and not f.startswith("."))
    sources = sorted(f for f in files if f.endswith(".rs"))
    if len(sources) > MAX_FILES:
        problems.append(f"{folder[2:]}: {len(sources)} source files, over the limit of {MAX_FILES}")
    for file in sources:
        path = os.path.join(folder, file)[2:]
        source = open(path).read()
        is_test = "/tests/" in path or file == "tests.rs" or file.endswith("_tests.rs")
        lines, limit = source.count("\n"), MAX_TEST_LINES if is_test else MAX_LINES
        if lines > limit:
            problems.append(f"{path}: {lines} lines, over the limit of {limit}")
        for m in re.finditer(r"(#!?)\[[^\[\]]*?\b(allow|expect|warn)\s*\(([^()]*)\)", strip(source)):
            inner, level, lints = m.group(1) == "#!", m.group(2), {l.strip() for l in m.group(3).split(",")}
            if level == "warn":
                lints -= GROUPS
            if lints & GROUPS:
                problems.append(f"{path}: {level}({sorted(lints & GROUPS)[0]}) hides the banned-call and unsafe rules")
            if "unsafe_code" in lints and not within(path, UNSAFE_MODULES):
                problems.append(f"{path}: {level}(unsafe_code) outside the four modules AGENTS.md lists")
            if "clippy::disallowed_methods" in lints:
                if not within(path, BANNED_CALL_SITES):
                    problems.append(f"{path}: {level}(clippy::disallowed_methods) outside the sites AGENTS.md lists")
                elif level != "expect" or inner:
                    problems.append(f"{path}: use #[expect(clippy::disallowed_methods, reason = ...)] on the smallest item")

for problem in problems:
    print(f"check-layout: {problem}", file=sys.stderr)
if problems:
    sys.exit(1)
print(f"check-layout: {len(crates)} crates follow the layout rules")
'
