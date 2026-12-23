#!/usr/bin/env python3
"""The rules of facts.py for what may run beside what. The locks are in a temporary folder, the processes made up."""
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import time
import unittest

sys.dont_write_bytecode = True
import facts  # noqa: E402

MENTIONS = "bash -c sleep 2; : rust/scripts/check.sh blood/scripts/measure/measure.sh"


class Beside(unittest.TestCase):
    def found(self, command, folder="", me=0):
        return facts.running(f"  1     0 /sbin/launchd\n 40     1 {command}\n 41    40 python3 facts.py busy\n", me, lambda _: folder)

    def test_who_is_running(self):
        for command, folder, want in (
            ("/bin/bash scripts/check.sh", "rust", {"the Rust check"}),
            ("/bin/bash rust/scripts/check.sh", "", {"the Rust check"}),
            ("/bin/bash scripts/check.sh", "blood", {"a Blood check"}),
            ("/bin/bash /made/up/blood/scripts/check.sh --alone", "", {"a Blood check"}),
            ("/bin/bash ./measure.sh --rounds 1", "", {"a measurement"}),
            ("bash -x blood/scripts/measure/measure.sh", "", {"a measurement"}),
            ("/tmp/bin/usage run /tmp/app", "", {"a measurement"}),
            (MENTIONS, "rust", set()),
            ("vim rust/scripts/check.sh", "rust", set()),
            ("/bin/bash scripts/check.sh", "another", set()),
        ):
            with self.subTest(command=command, folder=folder):
                self.assertEqual(self.found(command, folder), want)

    def test_the_caller_and_its_parents_do_not_count(self):
        self.assertEqual(self.found("/bin/bash rust/scripts/check.sh", me=41), set())

    def test_a_check_may_run_beside_the_rust_check_but_nothing_beside_a_measurement(self):
        self.assertNotIn("the Rust check", facts.KEEPS_OUT["check"])
        self.assertIn("the Rust check", facts.KEEPS_OUT["window"])
        self.assertTrue(all("a measurement" in jobs for jobs in facts.KEEPS_OUT.values()))
        self.assertLessEqual({"the Rust check", "a Blood check"}, set(facts.KEEPS_OUT["measurement"]))


class Alone(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.lock = pathlib.Path(folder.name) / "check.lock"

    def start(self, *command, minutes=1):
        code = "import facts, pathlib, sys; print(*facts.alone(*sys.argv[3:], lock=pathlib.Path(sys.argv[1]), minutes=float(sys.argv[2])))"
        args = [sys.executable, "-B", "-c", code, str(self.lock), str(minutes), *command]
        process = subprocess.Popen(args, cwd=pathlib.Path(__file__).parent, stdout=subprocess.PIPE, text=True)
        self.addCleanup(process.stdout.close)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        return process

    def owner(self):
        """Has the lock, and a child that outlives it."""
        process = self.start("/bin/bash", "-c", "sleep 30 >/dev/null & echo $!; wait")
        child = int(process.stdout.readline())
        self.addCleanup(os.kill, child, signal.SIGKILL)
        return process

    def test_a_second_check_waits_and_says_for_whom(self):
        first = self.owner()
        second = self.start("/bin/echo", "in")
        self.assertIn(f"for the Blood check of process {first.pid} in ", second.stdout.readline())
        time.sleep(1.5)
        self.assertIsNone(second.poll())
        first.terminate()
        self.assertEqual(second.stdout.readline(), "in\n")

    def test_the_lock_of_a_killed_check_is_free_though_its_child_lives(self):
        first = self.owner()
        first.kill()
        first.wait()
        second = self.start("/bin/echo", "in")
        self.assertEqual(second.stdout.readline(), "in\n")

    def test_waiting_ends(self):
        self.owner()
        second = self.start("/bin/echo", "in", minutes=0.01)
        self.assertIn("FAIL  busy: waited 0.01 minutes for the Blood check of process", second.communicate(timeout=20)[0])

    def test_it_runs_under_nice(self):
        nice = self.start("/bin/bash", "-c", "ps -o nice= -p $$").stdout.readline()
        self.assertEqual(int(nice), min(os.nice(0) + 10, 19))


if __name__ == "__main__":
    unittest.main()
