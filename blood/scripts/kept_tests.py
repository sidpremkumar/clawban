#!/usr/bin/env python3
"""The rules of kept.py, on made-up databases: what isn't exactly what a green check left is never taken, nothing about it turns a check red,
and all of it has a limit."""
import contextlib
import io
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import kept  # noqa: E402

NOW = ["1", "blood 0.0.20", "26A1"]


class Kept(unittest.TestCase):
    def setUp(self):
        made = tempfile.TemporaryDirectory()
        self.addCleanup(made.cleanup)
        self.top = pathlib.Path(made.name).resolve()
        self.kept, self.build = kept.home(self.top / kept.NAME), self.top / "db"
        self.build.mkdir()

    def built(self, step, text="one", size=0):
        (self.build / step / "k2").mkdir(parents=True, exist_ok=True)
        (self.build / step / "k2/pack").write_text(text + "." * size)
        (self.build / step / "HEAD").write_text("head")

    def says(self, call, *args, **how):
        with contextlib.redirect_stderr(io.StringIO()) as out:
            self.gave = call(*args, **how)
        return out.getvalue()

    def keep(self, **how):
        return self.says(kept.keep, self.kept, self.build, NOW, **how)

    def take(self, step="check", now=NOW):
        kept.gone(self.build / step)
        return self.says(kept.take, self.kept, self.build / step, now)

    def there(self, step="check"):
        path = self.build / step / "k2/pack"
        return path.read_text() if path.exists() else None

    def test_what_a_green_check_left_is_there_the_next_time_and_a_run_changes_only_its_copy(self):
        for left in ("one", "two"):
            self.built("check", left)
            self.keep()
            self.built("check", "of a red run")
            self.assertIn("check: 0.0 GB taken", self.take())
            self.assertEqual((self.gave, self.there(), sorted(os.listdir(self.build / "check"))), (True, left, ["HEAD", "k2"]))
            self.assertEqual(os.listdir(self.kept), ["check"])
        self.assertIn("lint: from nothing, as none is kept", self.take("lint"))
        self.assertFalse(self.gave)

    def test_what_does_not_fit_or_is_broken_is_not_taken_and_goes(self):
        db = lambda name: self.kept / "check/db" / name
        def flips(path):
            path.write_bytes(b"X" + path.read_bytes()[1:])
        breaks = {
            "another Blood, macOS or clang": lambda: None,
            "a byte is another": lambda: flips(db("k2/pack")),
            "a file is cut short": lambda: db("k2/pack").write_text("o"),
            "a file is gone": lambda: db("HEAD").unlink(),
            "a file is new": lambda: db("more").write_text(""),
            "a link instead of a file": lambda: (db("HEAD").unlink(), db("HEAD").symlink_to("k2/pack")),
            "no database": lambda: kept.gone(self.kept / "check/db"),
            "no list": lambda: (self.kept / "check/made.json").unlink(),
            "half a list": lambda: os.truncate(self.kept / "check/made.json", 30),
            "another list": lambda: (self.kept / "check/made.json").write_text("[]"),
        }
        for what, does in breaks.items():
            with self.subTest(what):
                self.built("check")
                self.keep()
                does()
                self.assertIn("check: from nothing, as what was kept isn't good", self.take(now=[*NOW[:-1], "26A2"] if what.startswith("another Blood") else NOW))
                self.assertFalse(self.gave or (self.build / "check").exists() or (self.kept / "check").exists())

    def test_one_that_is_cut_off_at_any_moment_leaves_the_old_or_the_new_and_the_next_one_clears_up(self):
        self.built("check")
        self.keep()
        for name in ("mkdir", "copy", "files", "swap", "gone"):
            with self.subTest(name):
                kept.gone(self.kept / "check.new")
                self.built("check", name)
                of = kept.pathlib.Path if name == "mkdir" else kept
                with mock.patch.object(of, name, side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt):
                    self.keep()
                self.take()
                self.assertEqual(self.there(), name if name == "gone" else "one")
        self.built("check", "last")
        self.keep()
        self.take()
        self.assertEqual((self.there(), os.listdir(self.kept)), ("last", ["check"]))

    def test_one_that_another_run_clears_away_while_it_is_kept_is_not_taken(self):
        self.built("check")
        real = kept.copy
        with mock.patch.object(kept, "copy", lambda what, to: (real(what, to), (to / "HEAD").unlink())):
            self.keep()
        self.assertIn("check: from nothing, as what was kept isn't good", self.take())

    def test_all_of_it_has_a_limit_and_the_oldest_goes_first(self):
        self.assertLessEqual(kept.MOST, 10e9)
        for at, step in enumerate(("test-1", "check", "lint")):
            self.built(step, size=1000)
            self.keep()
            kept.gone(self.build / step)
            os.utime(self.kept / step / "made.json", (at, at))
        self.assertIn("test-1: removed", self.keep(most=2100))
        self.assertEqual(sorted(os.listdir(self.kept)), ["check", "lint"])
        self.keep(most=100)
        self.assertEqual(os.listdir(self.kept), [])

    def test_the_folder_has_its_name_and_no_link_leads_there(self):
        os.symlink(self.top, self.top / "link")
        for wrong in ("", kept.NAME, f"{self.top}/other", f"{self.top}/link/{kept.NAME}", f"{self.top}/x/../{kept.NAME}"):
            with self.subTest(wrong), self.assertRaises(ValueError):
                kept.home(wrong)
        self.assertFalse((self.top / "other").exists())

    def test_when_room_is_short_only_the_folder_is_emptied(self):
        for free, left in ((12, ["check"]), (11.9, [])):
            (self.kept / "check").mkdir(exist_ok=True)
            (self.kept / "check/it").write_text("")
            with mock.patch.object(kept.shutil, "disk_usage", return_value=mock.Mock(free=free * 1024 ** 3)):
                self.says(kept.room, self.kept, 12)
            self.assertEqual((os.listdir(self.kept), sorted(os.listdir(self.top))), (left, sorted([kept.NAME, "db"])))

    def test_only_the_first_run_of_a_pull_request_of_this_repository_that_is_no_release_uses_it(self):
        pull = lambda repo="o/r", *labels: {"pull_request": {"head": {"repo": {"full_name": repo}}, "labels": [{"name": name} for name in labels]}}
        event = self.top / "event.json"
        for what, given, why in (
            (pull("o/r", "blood"), {}, None),
            (pull("somebody/r"), {}, "from a fork"),
            (pull("o/r", "blood", "release"), {}, "a release"),
            (pull(), {"GITHUB_RUN_ATTEMPT": "2"}, "runs again"),
            (pull(), {"GITHUB_EVENT_NAME": "push"}, "no pull request"),
            (pull(), {"GITHUB_EVENT_NAME": "workflow_dispatch"}, "no pull request"),
            ({"pull_request": {"head": {"repo": None}, "labels": []}}, {}, "can't be told"),
            ({}, {}, "can't be told"),
            (pull(), {"GITHUB_EVENT_PATH": "/nowhere"}, "can't be told"),
            (pull(), {"KEPT": ""}, "isn't set"),
        ):
            with self.subTest(given=given, why=why):
                event.write_text(json.dumps(what))
                said = kept.allowed({"KEPT": "/it", "GITHUB_ACTIONS": "true", "GITHUB_EVENT_NAME": "pull_request", "GITHUB_EVENT_PATH": str(event), "GITHUB_REPOSITORY": "o/r", "GITHUB_RUN_ATTEMPT": "1", **given})
                self.assertIn(why, said) if why else self.assertIsNone(said)

    def test_another_sdk_is_told_apart_also_where_xcrun_only_knows_its_place(self):
        at, about = self.top / "sdk", "System/Library/CoreServices/SystemVersion.plist"
        for name, does in ("blood", "echo blood"), ("xcrun", f'case "$*" in "clang --version") echo clang ;; --show-sdk-path) echo "{at}" ;; *) exit 1 ;; esac'):
            (self.top / name).write_text(f"#!/bin/sh\n{does}\n")
            (self.top / name).chmod(0o755)
        with mock.patch.dict(os.environ, {"PATH": f"{self.top}:{os.environ['PATH']}"}):
            self.assertRaises(kept.ODD, kept.fits)
            (at / about).parent.mkdir(parents=True)
            seen = []
            for one, text in ("SDKSettings.json", "27.0"), (about, "26A1"), (about, "26A2"), ("SDKSettings.json", "27.1"):
                (at / one).write_text(text)
                seen.append(json.dumps(kept.fits()))
                self.assertEqual(json.loads(seen[-1]), kept.fits())
            self.assertEqual(len(set(seen)), 4)

    def test_a_command_that_fails_with_a_copy_or_never_ends_runs_from_nothing_unless_a_test_failed(self):
        self.build = self.top / "build/db"
        self.build.mkdir(parents=True)
        script = "import pathlib, sys; sys.path.insert(0, sys.argv[1]); import kept; kept.ROOT, kept.LONGEST = pathlib.Path.cwd(), {'check': int(sys.argv[3])}; kept.fits = lambda: %r; sys.exit(kept.main('run', 'check', '/bin/bash', '-c', sys.argv[2]))" % NOW
        env = {**{name: value for name, value in os.environ.items() if not name.startswith("GITHUB_")}, "KEPT": str(self.kept)}
        for with_one, code, wants in (("echo no; exit 1", 0, (0, "from nothing\n")), ("echo no; exit 1", 1, (1, "from nothing\n")), ("echo picked=1 failed=1 refused=0; exit 1", 0, (1, "picked=1 failed=1 refused=0\n")),
                                      ("echo '{\"failed\":2}'; exit 1", 0, (1, '{"failed":2}\n')), ("echo failed=0 refused=1; exit 2", 0, (0, "from nothing\n")), ("(sleep 987654 & echo failed=1; wait) | cat", 0, (0, "from nothing\n"))):
            with self.subTest(with_one=with_one, code=code):
                self.built("check")
                self.keep()
                does = f"if [ -e build/db/check ]; then {with_one}; fi; echo from nothing; exit {code}"
                done = subprocess.run([sys.executable, "-B", "-c", script, str(pathlib.Path(__file__).parent), does, "1" if "sleep" in with_one else "25"], cwd=self.top, env=env, capture_output=True, text=True, timeout=30)
                self.assertEqual((done.returncode, done.stdout, bool(re.search(r"wasn't done after 1 s, in which it computed for \d+ s, and was ended, so once more from nothing", done.stderr))), (*wants, "sleep" in with_one), done.stderr)
                # Only a run from nothing that is good says that what was kept was not.
                self.assertEqual((self.kept / "check").exists(), wants != (0, "from nothing\n"))
        self.assertEqual(subprocess.run(["pgrep", "-f", "^sleep 987654"], capture_output=True, text=True).stdout, "")

    def test_a_step_is_done_when_its_own_process_ends_and_what_it_left_behind_goes_on(self):
        self.build = self.top / "build/db"
        # With a copy, with one that isn't done in time, and from nothing.
        for has, late in (True, "[ -e again ] || { touch again; exec sleep 60; };"), (True, ""), (False, ""):
            with self.subTest(has=has, late=late), mock.patch.multiple(kept, ROOT=self.top, LONGEST={"test-1": 2}, fits=lambda: NOW, take=lambda *_: has), \
                    mock.patch.dict(os.environ, {"KEPT": str(self.kept), "GITHUB_ACTIONS": ""}), contextlib.redirect_stdout(io.StringIO()) as said:
                began = time.monotonic()
                self.says(kept.run, "test-1", "/bin/bash", "-c", f"cd {self.top}; (sleep 40 2>&1 & echo $! >>left); {late} echo one; echo two")
                self.assertEqual((self.gave, said.getvalue(), time.monotonic() - began < 20), (0, "one\ntwo\n", True))
        # But what a step left that was ended for its time has gone with it, also without a parent.
        ended, *left = map(int, (self.top / "left").read_text().split())
        self.assertNotIn(subprocess.run(["ps", "-o", "stat=", "-p", str(ended)], capture_output=True, text=True).stdout[:1], list("RSIUT"))
        for one in left:
            os.kill(one, signal.SIGKILL)  # It fails when that is gone.

    def test_whatever_is_wrong_with_the_folder_the_command_runs_and_nothing_turns_red(self):
        (self.top / "file").write_text("")
        for folder in ("", "/", str(self.top / "other"), str(self.top / "file" / kept.NAME)):
            with self.subTest(folder), mock.patch.dict(os.environ, {"KEPT": folder}), mock.patch.object(kept, "ROOT", self.top):
                self.says(kept.main, "run", "check", "/usr/bin/true")
                self.assertEqual(self.gave, 0)
                self.says(kept.main, "run", "check", "/usr/bin/false")
                self.assertEqual(self.gave, 1)
                for what in (("keep",), ("room", "1")):
                    self.says(kept.main, *what)
                    self.assertEqual(self.gave, 0)


if __name__ == "__main__":
    unittest.main()
