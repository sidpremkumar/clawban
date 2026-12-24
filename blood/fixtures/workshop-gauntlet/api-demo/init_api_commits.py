#!/usr/bin/env python3
"""Initializes a synthetic 2-commit git repo from api-demo/server.py for HTTP duplicate-webhook Capsules (0 WebViews)."""
import pathlib, subprocess, sys


def git(cwd, *args):
    subprocess.run(["git", "-C", str(cwd), *args], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def init_api_fixture(dest_dir: str):
    dest = pathlib.Path(dest_dir); dest.mkdir(parents=True, exist_ok=True)
    here = pathlib.Path(__file__).resolve().parent
    src = (here / "server.py").read_text(encoding="utf-8")
    srv = dest / "server.py"
    git(dest, "init", "-b", "base")
    git(dest, "config", "user.name", "Workshop Gauntlet")
    git(dest, "config", "user.email", "gauntlet@workshop.example")
    for extra in ("clawban-workshop.json", "go.mod"):
        if (here / extra).is_file():
            (dest / extra).write_text((here / extra).read_text(encoding="utf-8"), encoding="utf-8")
    srv.write_text(src, encoding="utf-8")
    git(dest, "add", ".")
    git(dest, "commit", "-m", "base: duplicate webhook double-inserts invoice")
    git(dest, "checkout", "-b", "fix")
    srv.write_text(src.replace("\nIDEMPOTENCY_GUARD = False\n", "\nIDEMPOTENCY_GUARD = True\n", 1), encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "fix: enforce webhook event_id idempotency guard")
    git(dest, "checkout", "-b", "crash", "base")
    srv.write_text(src.replace('\nBOOT_CRASH_MESSAGE = ""\n', '\nBOOT_CRASH_MESSAGE = "synthetic api boot crash"\n', 1), encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "crash: synthetic api boot crash")
    git(dest, "checkout", "-b", "flaky", "base")
    srv.write_text(src.replace("\nFLAKY_PASS_LIMIT = 0\n", "\nFLAKY_PASS_LIMIT = 2\n", 1), encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "flaky: synthetic 2/3 flaky webhook idempotency")
    git(dest, "checkout", "fix")


if __name__ == "__main__":
    if len(sys.argv) != 2: sys.exit(2)
    init_api_fixture(sys.argv[1])
