"""Run rust/scripts/tests/test_*.py in parallel. Every test uses its own TemporaryDirectory and env."""
import concurrent.futures
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import unittest

TESTS_DIR = pathlib.Path(__file__).resolve().parent
RUST_DIR = TESTS_DIR.parents[1]


def collect(suite):
    for item in suite:
        if isinstance(item, unittest.TestSuite):
            yield from collect(item)
        else:
            yield item


def run_one(case):
    result = unittest.TestResult()
    t0 = time.monotonic()
    case.run(result)
    return case, result, time.monotonic() - t0


def main():
    patterns = sys.argv[1:] or ["test_*.py"]
    sys.path.insert(0, str(TESTS_DIR))
    loader = unittest.TestLoader()
    cases = []
    for pattern in patterns:
        cases.extend(collect(loader.discover(str(TESTS_DIR), pattern=pattern)))

    # Pre-compile ed25519.swift once so worker threads share one cached native binary instead of racing swiftc.
    cache_dir = os.environ.get("CLAWBAN_ED25519_CACHE")
    temp_cache = None
    if not cache_dir:
        temp_cache = tempfile.TemporaryDirectory(prefix="clawban-ed25519-")
        cache_dir = temp_cache.name
        os.environ["CLAWBAN_ED25519_CACHE"] = cache_dir
    try:
        # Warm the cache with a no-op compile trigger (usage exits 1 after compiling the binary).
        subprocess.run(
            [str(RUST_DIR / "scripts/ed25519.sh")],
            env={**os.environ, "CLAWBAN_ED25519_CACHE": cache_dir},
            capture_output=True,
            check=False,
        )
        t0 = time.monotonic()
        workers = min(len(cases) or 1, max(2, min(8, os.cpu_count() or 4)))
        failures, errors = [], []
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
            for case, result, _ in pool.map(run_one, cases):
                if result.wasSuccessful():
                    sys.stderr.write(".")
                elif result.failures:
                    sys.stderr.write("F")
                    failures.extend(result.failures)
                else:
                    sys.stderr.write("E")
                    errors.extend(result.errors)
                sys.stderr.flush()
        elapsed = time.monotonic() - t0
        sys.stderr.write(f"\n{'-' * 70}\nRan {len(cases)} tests in {elapsed:.3f}s\n\n")
        for kind, items in (("FAIL", failures), ("ERROR", errors)):
            for case, tb in items:
                sys.stderr.write(f"{'=' * 70}\n{kind}: {case}\n{'-' * 70}\n{tb}\n")
        if failures or errors:
            sys.stderr.write(f"FAILED (failures={len(failures)}, errors={len(errors)})\n")
            return 1
        sys.stderr.write("OK\n")
        return 0
    finally:
        if temp_cache is not None:
            temp_cache.cleanup()


if __name__ == "__main__":
    sys.exit(main())
