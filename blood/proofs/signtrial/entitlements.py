"""entitlements.py <app>: every program and library in it, for each processor, has the hardened runtime where it is a program, one team,
and no entitlement but those named here. What can't be read counts as wrong. The build script would run this after signing."""
import pathlib, plistlib, re, subprocess, sys

# By a program's name. Sparkle 2.10.1 needs none.
ALLOWED = {}
NEVER = ("get-task-allow", "disable-library-validation", "allow-dyld-environment-variables")
MAGIC = {bytes.fromhex(x) for x in ("cffaedfe", "cafebabe", "cafebabf", "cefaedfe")}
bad, teams, seen = [], set(), 0

def run(*args):
    done = subprocess.run(args, capture_output=True, check=False)
    if done.returncode: bad.append(f"{' '.join(args[:2])} failed: {done.stderr.decode().strip()}")
    return done
for path in sorted(pathlib.Path(sys.argv[1]).rglob("*")):
    if path.is_symlink() or not path.is_file(): continue
    with path.open("rb") as f:
        if f.read(4) not in MAGIC: continue
    for arch in run("lipo", "-archs", str(path)).stdout.decode().split():
        seen += 1
        about = run("codesign", "--display", "--verbose=4", "--arch", arch, str(path)).stderr.decode()
        team = re.search(r"^TeamIdentifier=(.*)$", about, re.M)
        teams.add(team[1] if team else "none")
        is_program = b"executable" in run("file", "-b", str(path)).stdout
        if is_program and not re.search(r"flags=\S*\([^)]*\bruntime\b", about): bad.append(f"{path.name} {arch}: no hardened runtime")
        raw = run("codesign", "--display", "--entitlements", "-", "--xml", "--arch", arch, str(path)).stdout
        try: has = set(plistlib.loads(raw)) if raw.strip() else set()
        except Exception as e: bad.append(f"{path.name} {arch}: unreadable entitlements: {e}"); continue
        print(f"{path.name} {arch}: {sorted(has) or 'none'}")
        for key in has:
            if key not in ALLOWED.get(path.name, set()): bad.append(f"{path.name} {arch}: {key}{' (NEVER)' if key.endswith(NEVER) else ''}")
if seen == 0: bad.append("no program found")
if len(teams) != 1 or teams & {"none", "not set"}: bad.append(f"{len(teams)} teams, or none")
print("\n".join(f"WRONG {b}" for b in bad) or f"ok: {seen} checked, one team")
sys.exit(bool(bad))
