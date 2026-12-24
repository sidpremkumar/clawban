#!/usr/bin/env python3
"""check.py APP --id ID [--version V] [--build B]: whether a finished Clawban.app is what it has to be. It only reads. What can't be read counts as wrong.
Each program has the hardened runtime, no entitlement that lets somebody else in (but see LOADS_ANY), and a signature like the others'."""
import argparse, os, pathlib, plistlib, re, subprocess, sys

PROGRAMS = {"Clawban", "clawban-engine", "clawban-mcp-server", "clawban-mcp", "clawban-rex-hook"}
SPARKLE = "Contents/Frameworks/Sparkle.framework/Versions/B/"
THEIRS = {"Autoupdate", "Sparkle", "Updater.app/Contents/MacOS/Updater"}
UPDATES = ("SUFeedURL", "ClawbanBetaFeedURL", "SUPublicEDKey", "ClawbanUpdateRequirement")
LOADS_ANY = "com.apple.security.cs.disable-library-validation"
MAGIC = {bytes.fromhex(x) for x in ("cffaedfe", "cafebabe", "cafebabf", "cefaedfe")}
LOWEST = "15.0"
bad = []


def run(*args):
    done = subprocess.run(args, capture_output=True, check=False)
    if done.returncode:
        bad.append(f"{' '.join(args[:2])} failed: {done.stderr.decode(errors='replace').strip()}")
    return done


def same(what, has, wants):
    if has != wants:
        bad.append(f"{what} is {has!r} instead of {wants!r}")


def look_at_info(app, told):
    raw = (app / "Contents/Info.plist").read_bytes()
    if not raw.startswith(b"<?xml"):
        bad.append("Info.plist isn't text, so its own programs can't read it")
    # As `id_in` in store/place.blood reads it: there once, with its text right after it.
    after = raw.decode(errors="replace").split("<key>CFBundleIdentifier</key>")
    if len(after) != 2 or not after[1].lstrip().startswith(f"<string>{told.id}</string>"):
        bad.append(f"Info.plist doesn't say {told.id} once in the way its own programs read it")
    try:
        info = plistlib.loads(raw)
    except Exception as why:
        return bad.append(f"Info.plist can't be read: {why}")
    same("the program that starts", info.get("CFBundleExecutable"), "Clawban")
    same("the lowest macOS", info.get("LSMinimumSystemVersion"), LOWEST)
    for key, wants in (("CFBundleShortVersionString", told.version), ("CFBundleVersion", told.build)):
        if wants:
            same(key, info.get(key), wants)
    for key, wants in (("SUAllowsAutomaticUpdates", False), ("SUEnableAutomaticChecks", False), ("SURequireSignedFeed", True), ("SUVerifyUpdateBeforeExtraction", True), ("SUSignedFeedFailureExpirationInterval", 0)):
        same(key, info.get(key), wants)
    if len({bool(info.get(key)) for key in UPDATES}) != 1:
        bad.append(f"it has only some of {', '.join(UPDATES)}")
    # Without this, a release would turn away every update that is signed as it is.
    if info.get("ClawbanUpdateRequirement"):
        same("whether it meets its own ClawbanUpdateRequirement", subprocess.run(["codesign", "--verify", f"-R={info['ClawbanUpdateRequirement']}", str(app)], capture_output=True, check=False).returncode, 0)
    if not (app / f"Contents/Resources/{info.get('CFBundleIconFile')}.icns").is_file():
        bad.append("the app has no icon")


def look_at_program(path, app, told):
    """Its team, or `none` without a certificate."""
    name = path.name
    about = run("codesign", "--display", "--verbose=4", str(path)).stderr.decode(errors="replace")
    signs = dict(re.findall(r"^(\w+)=(.*)$", about, re.M))
    if path.parent == app / "Contents/MacOS":
        same(f"the id that {name} is signed with", signs.get("Identifier"), told.id if name == "Clawban" else f"{told.id}.{name}")
    if b"executable" in run("file", "-b", str(path)).stdout and not re.search(r"flags=\S*\([^)]*\bruntime\b", about):
        bad.append(f"{name} has no hardened runtime")
    raw = run("codesign", "--display", "--entitlements", "-", "--xml", str(path)).stdout
    try:
        rights = set(plistlib.loads(raw)) if raw.strip() else set()
    except Exception as why:
        bad.append(f"what {name} may do can't be read: {why}")
        rights = set()
    team = "none" if "adhoc" in signs.get("Signature", "") else signs.get("TeamIdentifier", "unknown")
    # The one exception, as in engine/caller.blood: the app, without a certificate and not under the installed app's id, for Sparkle's sake.
    if team == "none" and path == app / "Contents/MacOS/Clawban" and told.id.startswith("dev.clawban.blood."):
        rights.discard(LOADS_ANY)
    bad.extend(f"{name} has the entitlement {right}" for right in sorted(rights))
    same(f"what {name} runs on", run("lipo", "-archs", str(path)).stdout.decode().split(), ["arm64"])
    lowest = re.findall(r"^ +minos (\S+)$", run("otool", "-l", str(path)).stdout.decode(errors="replace"), re.M)
    if len(lowest) != 1 or [int(n) for n in lowest[0].split(".")] > [int(n) for n in LOWEST.split(".")]:
        bad.append(f"{name} doesn't run on macOS {LOWEST}: {lowest}")
    own = run("otool", "-D", str(path)).stdout.decode(errors="replace").splitlines()[1:]
    for line in run("otool", "-L", str(path)).stdout.decode(errors="replace").splitlines()[1:]:
        if line.split()[0] not in own and not line.strip().startswith(("/usr/lib/", "/System/Library/")):
            bad.append(f"{name} needs {line.split()[0]}, which isn't macOS's")
    # Whoever gets the app shouldn't learn who built it, and where.
    if os.path.expanduser("~").encode() + b"/" in path.read_bytes():
        bad.append(f"{name} has the path of a home folder in it")
    return team


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("app", type=pathlib.Path)
    ask.add_argument("--id", required=True)
    ask.add_argument("--version")
    ask.add_argument("--build")
    ask.add_argument("--team", required=True, help="whose certificate it has, or `none`")
    told = ask.parse_args()
    app = told.app.resolve()
    same("what is in Contents/MacOS", sorted(one.name for one in (app / "Contents/MacOS").iterdir()), sorted(PROGRAMS))
    look_at_info(app, told)
    teams, others = set(), set()
    for path in sorted(app.rglob("*")):
        if path.is_symlink() and not path.resolve().is_relative_to(app):
            bad.append(f"{path.name} leads out of the app")
        if path.is_symlink() or not path.is_file():
            continue
        with path.open("rb") as f:
            if f.read(4) in MAGIC:
                teams.add(look_at_program(path, app, told))
                if path.parent != app / "Contents/MacOS":
                    others.add(str(path.relative_to(app)))
    same("the programs outside Contents/MacOS", sorted(others), sorted(SPARKLE + one for one in THEIRS))
    same("who signed its programs", sorted(teams), [told.team])
    run("codesign", "--verify", "--deep", "--strict", str(app))
    print("\n".join(f"WRONG {one}" for one in bad) or "ok: the app is as it has to be")
    return bool(bad)


sys.exit(main())
