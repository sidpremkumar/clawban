#!/usr/bin/env python3
"""Initializes a synthetic two-commit git fixture repo for Workshop S7 Capsule verification.

Creates git refs inside the target directory:
  - `base`: stale-refetch race (`SEQUENCE_TOKEN_GUARD = False`) + missing order idempotency guard -> fails `stale_refetch_synced` 3/3 and submits 2 orders under hold
  - `fix`:  sequence-token guard (`SEQUENCE_TOKEN_GUARD = True`) + idempotency guard + shifted Place Order layout -> passes 3/3 and submits 1 order
  - `missing-btn`: removes `Place Order` button (`HIDE_ORDER_BUTTON = True`) -> triggers Multiverse missing-target pause
  - `crash`: server crashes on boot (`BOOT_CRASH_MESSAGE` set) -> Blocked (crash is not red)
  - `flaky`: passes 2/3 runs (`FLAKY_PASS_LIMIT = 2`) -> Inconclusive (Flaky)
"""
import pathlib
import subprocess
import sys


def git(cwd, *args):
    subprocess.run(["git", "-C", str(cwd), *args], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def init_fixture(dest_dir: str):
    dest = pathlib.Path(dest_dir)
    dest.mkdir(parents=True, exist_ok=True)
    src = (pathlib.Path(__file__).resolve().parent / "server.py").read_text(encoding="utf-8")
    srv = dest / "server.py"

    git(dest, "init", "-b", "base")
    git(dest, "config", "user.name", "Workshop Fixture")
    git(dest, "config", "user.email", "fixture@workshop.example")

    # Commit 1 (`base`): stale-refetch race present (SEQUENCE_TOKEN_GUARD = False)
    srv.write_text(src, encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "base: stale-refetch race without sequence-token guard")

    # Commit 2 (`fix`): sequence-token guard + order idempotency guard + shifted layout
    git(dest, "checkout", "-b", "fix")
    fix_src = (
        src.replace("SEQUENCE_TOKEN_GUARD = False", "SEQUENCE_TOKEN_GUARD = True", 1)
        .replace("ORDER_IDEMPOTENCY_GUARD = False", "ORDER_IDEMPOTENCY_GUARD = True", 1)
        .replace("SHIFTED_LAYOUT = False", "SHIFTED_LAYOUT = True", 1)
        .replace('VARIANT_LABEL = "base"', 'VARIANT_LABEL = "fix"', 1)
    )
    srv.write_text(fix_src, encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "fix: add sequence-token + idempotency guard and shifted checkout bar")

    # Branch `missing-btn`: removes Place Order button for Multiverse missing-target pause proof
    git(dest, "checkout", "-b", "missing-btn", "base")
    miss_src = src.replace("HIDE_ORDER_BUTTON = False", "HIDE_ORDER_BUTTON = True", 1).replace('VARIANT_LABEL = "base"', 'VARIANT_LABEL = "missing-btn"', 1)
    srv.write_text(miss_src, encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "missing-btn: remove Place Order button for semantic pause test")

    # Branch `crash`: crashes on boot so runner proves crash does NOT count as valid red
    git(dest, "checkout", "-b", "crash", "base")
    srv.write_text(src.replace('BOOT_CRASH_MESSAGE = ""', 'BOOT_CRASH_MESSAGE = "synthetic boot crash"', 1), encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "crash: synthetic boot crash")

    # Branch `flaky`: passes 2/3 runs so runner marks Inconclusive (Flaky)
    git(dest, "checkout", "-b", "flaky", "base")
    srv.write_text(src.replace("FLAKY_PASS_LIMIT = 0", "FLAKY_PASS_LIMIT = 2", 1), encoding="utf-8")
    git(dest, "add", "server.py")
    git(dest, "commit", "-m", "flaky: synthetic 2/3 flaky run")

    git(dest, "checkout", "fix")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print("usage: init_two_commits.py <target-dir>", file=sys.stderr)
        sys.exit(2)
    init_fixture(sys.argv[1])
