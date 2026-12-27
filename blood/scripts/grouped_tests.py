#!/usr/bin/env python3
"""The rules of grouped.py, with a made-up Blood: every test that the source has is run once, or the check is red."""
import contextlib
import io
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import facts  # noqa: E402
import grouped  # noqa: E402


def result(name, stop="Complete", cached=False, refusal="", **more):
    return {"name": name, "refusal": refusal, "cached": cached, "observation": None if refusal else {"stop": stop, "detail": "", "stdout": "", "stderr": "", "rerun": "", **more}}


class Grouped(unittest.TestCase):
    TEXTS = {"a/a_tests.blood": 'namespace a\ntest "one" {}\ntest "a \\"b\\" $c." {}\n', "a/in/b_tests.blood": 'namespace a.in\n    test "too" {}\n', "b/b_tests.blood": 'namespace b\ntest "two" {}\n',
             "a/a.blood": 'namespace a\n// test "no"\n', "c/c.blood": "namespace c\n", "docs/x_tests.blood": 'namespace x\ntest "never" {}\n'}
    # What Blood itself reports for `TEXTS`, with escaped quotes unescaped (not reused from `grouped.named`).
    BLOOD_NAMES = {"a/a_tests.blood": ["a.one", 'a.a "b" $c.'], "a/in/b_tests.blood": ["a.in.too"], "b/b_tests.blood": ["b.two"], "a/a.blood": [], "c/c.blood": [], "docs/x_tests.blood": ["x.never"]}

    def run_with(self, *names, change=lambda number, said: None, code=0, texts=None, left=()):
        """What main says, with a Blood that runs what it is asked for, and `change` for what it says of a group."""
        custom = texts is not None
        texts, self.asked = texts or self.TEXTS, []
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for f, text in texts.items():
                (root / f).parent.mkdir(parents=True, exist_ok=True)
                (root / f).write_text(text)

            def blood_names(f):
                return grouped.named(texts[f]) if custom else self.BLOOD_NAMES[f]

            def blood(command, **how):
                if "--list" in command:
                    return mock.Mock(stdout="".join(f"{name} (depth 0, Direct) native\n" for name in blood_names(command[-1])))
                number, asks = command[2][-1], command[command.index("test") + 1:]
                self.asked.append(asks)
                said = {"refusals": [], "ok": code == 0, "choices": [result(name) for ask in asks for name in (blood_names(ask) if ask in texts else [ask])]}
                change(number, said)
                return mock.Mock(returncode=said.get("code", code), stdout=said.get("instead", json.dumps(said)))
            have = {"a": ("a",), "b": ("b",), "c": ("c",)}
            with mock.patch.multiple(facts, ROOT=root, files=lambda: sorted(texts), packages=lambda: have, not_on_27=lambda: [("test", one) for one in left], is_27=lambda: True), \
                    mock.patch.object(subprocess, "run", blood), contextlib.redirect_stdout(io.StringIO()) as said, contextlib.redirect_stderr(io.StringIO()) as self.times:
                bad = grouped.main(*names)
        self.code = bad
        return bool(bad), said.getvalue().splitlines()

    def test_all_tests_are_run_once_and_what_was_reused_is_told(self):
        def cached(number, said):
            said["choices"][0]["cached"] = number == "1"
        self.assertEqual(self.run_with(change=cached), (False, ["4 tests in 2 groups, each in exactly one: 3 ran and 1 were reused, failed=0 refused=0"]))
        self.assertEqual(sorted(self.asked), [["a/a_tests.blood", "a/in/b_tests.blood"], ["b/b_tests.blood"]])
        # And how long each group took, to standard error.
        self.assertRegex(self.times.getvalue(), r"^group test-1: 2 test files, of the large packages none; 0 s\ngroup test-2: 1 test files, of the large packages none; 0 s\n$")
        self.assertEqual(self.run_with("b"), (False, ["1 tests in 1 groups, each in exactly one: 1 ran and 0 were reused, failed=0 refused=0"]))
        self.assertEqual(self.run_with("c"), (False, ["these packages have no tests of their own"]))
        self.assertEqual(self.run_with(left=["a.one"])[1], ["left  a.one: not run on macOS 27", "3 tests in 2 groups, each in exactly one: 3 ran and 0 were reused, failed=0 refused=0"])

    def test_one_that_is_in_no_group_or_in_two_is_red(self):
        for what, change, says in (
            ("not run", lambda number, said: number == "1" and said["choices"].pop(0), "FAIL  in no group: a.one"),
            ("twice", lambda number, said: number == "2" and said["choices"].append(result("a.in.too")), "FAIL  in more than one group: a.in.too"),
            ("unknown", lambda number, said: number == "2" and said["choices"].append(result("a.new")), "FAIL  nobody knows of it: a.new"),
        ):
            with self.subTest(what):
                bad, said = self.run_with(change=change)
                self.assertTrue(bad)
                self.assertEqual(said[0], says)
                self.assertNotIn("exactly", said[-1])
        # In a file that no group is given.
        self.assertEqual(self.run_with(texts={**self.TEXTS, "c/c.blood": 'namespace c\ntest "here" {}\n'})[1][0], "FAIL  in no group: c.here")

    def test_what_fails_is_told_as_check_sh_reads_it(self):
        def late(number, said):
            if number == "1":
                said["choices"][0] = result("a.one (timed)", "Timeout", detail="late\nby far", rerun="blood test 'a.one (timed)'")
        bad, said = self.run_with(change=late, code=1, texts={**self.TEXTS, "a/a_tests.blood": 'namespace a\ntest "one (timed)" {}\n'})
        self.assertTrue(bad)
        self.assertEqual(said[:4], ["FAIL  a.one (timed): Timeout", "  late", "  by far", "  rerun: blood test 'a.one (timed)'"])
        self.assertRegex(said[-1], " failed=1 .*refused=0")
        # Blood's own word doesn't count for more than its results.
        self.assertEqual(self.run_with(change=lambda number, said: number == "2" and said["choices"][0]["observation"].update(stop="Failed"))[1][-2], "FAIL  Blood calls it good, and not all passed")

    def test_it_ends_with_75_only_when_a_few_tests_were_late_and_nothing_else_is_wrong(self):
        many = {"a/a_tests.blood": "namespace a\n" + "".join(f'test "{n}" {{}}\n' for n in range(12)), "b/b_tests.blood": 'namespace b\ntest "two (timed)" {}\n'}
        for stops, code, more, wants in (
            ({"a.1": "Timeout"}, 1, {}, 75), ({"a.1": "Timeout", "b.two (timed)": "Failed"}, 1, {}, 75), ({f"a.{n}": "Timeout" for n in range(10)}, 1, {}, 75),
            ({f"a.{n}": "Timeout" for n in range(11)}, 1, {}, 1), ({"a.1": "Timeout", "a.2": "Failed"}, 1, {}, 1), ({"a.1": "Failed"}, 1, {}, 1),
            ({"a.1": "Timeout"}, 1, {"refusals": [{"name": "request", "why": "a type"}]}, 1), ({"a.1": "Timeout"}, 1, {"choices": [result("a.1", "Timeout")]}, 1), ({}, 1, {}, 1), ({}, 0, {}, 0),
        ):
            def change(number, said):
                for one in said["choices"]:
                    one["observation"]["stop"] = stops.get(one["name"], "Complete")
                said.update(more if number == "1" else {})
                said["code"] = code if not stops else int(any(one["name"] in stops for one in said["choices"]))
                said["ok"] = not said["code"]
            with self.subTest(stops=stops, more=more):
                said = self.run_with(change=change, code=code, texts=many)[1]
                self.assertEqual((self.code, [line[6:] for line in said if line.startswith("late  ")]), (wants, list(stops) if wants == 75 else []))

    def test_in_a_prs_check_up_to_ten_that_failed_in_any_way_get_a_second_run_and_nothing_else_does(self):
        many = {"a/a_tests.blood": "namespace a\n" + "".join(f'test "{n}" {{}}\n' for n in range(12)), "b/b_tests.blood": 'namespace b\ntest "two" {}\n'}
        for stops, more, wants, late, once in (
            ({"a.1": "Failed"}, {}, 75, [], ["a.1"]), ({"a.1": "Timeout", "a.2": "Failed", "b.two": "Crashed"}, {}, 75, ["a.1"], ["a.2", "b.two"]),
            ({f"a.{n}": "Failed" for n in range(10)}, {}, 75, [], [f"a.{n}" for n in range(10)]), ({f"a.{n}": "Failed" for n in range(11)}, {}, 1, [], []),
            ({"a.1": "Failed"}, {"refusals": [{"name": "request", "why": "a type"}]}, 1, [], []), ({}, {}, 0, [], []),
        ):
            def change(number, said):
                for one in said["choices"]:
                    one["observation"]["stop"] = stops.get(one["name"], "Complete")
                said.update(more if number == "1" else {})
                said["code"] = int(any(one["name"] in stops for one in said["choices"]) or bool(said["refusals"]))
                said["ok"] = not said["code"]
            with self.subTest(stops=stops, more=more), mock.patch.dict(os.environ, {"CLAWBAN_AGAIN_FAILED": "yes"}):
                said = self.run_with(change=change, texts=many)[1]
                self.assertEqual((self.code, [line[6:] for line in said if line.startswith("late  ")], [line[6:] for line in said if line.startswith("once  ")]), (wants, late, once))
            # Elsewhere one that failed with an assert is red at once.
            with self.subTest(stops=stops, more=more, where="main"), mock.patch.dict(os.environ, {"CLAWBAN_AGAIN_FAILED": ""}):
                self.run_with(change=change, texts=many)
                self.assertEqual(self.code, int(bool(stops or more)))

    def test_one_that_failed_once_and_is_right_alone_is_named_and_one_that_fails_again_is_red(self):
        for stop, wants, says in (("Complete", 0, ["ok    a.two", "ok    a.one", "failed once, right alone: a.one"]), ("Failed", 1, ["ok    a.two", "FAIL  a.one: Failed", "FAIL  a.one"])):
            with self.subTest(stop=stop), tempfile.TemporaryDirectory() as folder:
                root = pathlib.Path(folder)
                (root / "a_tests.blood").write_text('namespace a\ntest "one" {}\ntest "two" {}\n')
                (root / "log").write_text("FAIL  a.one: Failed\nFAIL  a.two: Timeout\nlate  a.two\nonce  a.one\n")
                asked = []
                def blood(command, **how):
                    asked.append(command[-2:])
                    one = stop if command[-1] == "a.one" else "Complete"
                    return mock.Mock(returncode=int(one != "Complete"), stdout=json.dumps({"refusals": [], "ok": one == "Complete", "choices": [result(command[-1], one)]}))
                with mock.patch.multiple(facts, ROOT=root, files=lambda: ["a_tests.blood"], packages=lambda: {"a": ("",)}, owner=lambda f, have: "a"), mock.patch.object(subprocess, "run", blood), \
                        contextlib.redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(grouped.again(root / "log"), wants)
                # Both with the longer limit, the late one first as the log names it.
                self.assertEqual(asked, [["--timeout=120", "a.two"], ["--timeout=120", "a.one"]])
                self.assertEqual([line for line in out.getvalue().splitlines() if not line.startswith(("  ", "2 that"))], says)

    def test_each_that_was_late_runs_by_itself_with_a_longer_limit_and_one_that_failed_with_its_usual_one_and_has_to_pass(self):
        seen = "a.many (depth 0, Direct) native\n  pass cases=8\n" + "".join(f"a.{name} (depth 0, Direct) native\n  fail cases=1: a wrong answer\n" for name in ("one", "two"))
        for kind, stop, ran, code, wants in (("test", "Complete", "a.one", 0, 0), ("test", "Timeout", "a.one", 1, 1), ("test", "Failed", "a.one", 1, 1), ("test", "Complete", "a.other", 0, 1),
                                             ("asan", "Complete", "a.one", 0, 0), ("asan", "Failed", "a.one", 1, 1), ("ubsan", "Complete", "a.one", 0, 1)):
            with self.subTest(kind=kind, stop=stop, ran=ran), tempfile.TemporaryDirectory() as folder:
                root = pathlib.Path(folder)
                (root / "a_tests.blood").write_text('namespace a\ntest "one" {}\ntest "two" {}\n')
                (root / "log").write_text("FAIL  a.one: Timeout\nlate  a.one\nlate  a.two\n" if kind == "test" else f"{seen}picked=9 failed={2 if kind == 'asan' else 3} skipped=0\n")
                asked, names = [], {"a.one": ran}
                def blood(command, **how):
                    asked.append(command)
                    good = command[-1] != "a.one"
                    said = {"refusals": [], "ok": good or not code, "choices": [result(names.get(command[-1], command[-1]), "Complete" if good else stop)]}
                    return mock.Mock(returncode=0 if good else code, stdout=json.dumps(said))
                with mock.patch.multiple(facts, ROOT=root, files=lambda: ["a_tests.blood"], packages=lambda: {"a": ("",)}, owner=lambda f, have: "a"), mock.patch.object(subprocess, "run", blood), \
                        contextlib.redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(grouped.again(root / "log", kind), wants)
                self.assertEqual(asked, [["blood", "--db", f"build/db/{'test-1' if kind == 'test' else kind}", "--json", "test", *(["--timeout=120"] if kind == "test" else [f"--{kind}"]), name] for name in ("a.one", "a.two")])
                self.assertIn("a.one; a.two", out.getvalue().splitlines()[-1])

    def test_a_group_that_never_came_to_its_tests_is_red_and_says_why(self):
        for change, code, says in (
            (lambda number, said: said.update(instead="no words\n"), 0, "exit 0, and no result: no words"),
            (lambda number, said: said.update(instead=""), 3, "exit 3, and no result: "),
            (lambda number, said: said.update(refusals=[{"name": "request", "why": "a type"}], choices=[]), 2, "FAIL  refused request: a type"),
            (lambda number, said: said["choices"].__setitem__(0, result(said["choices"][0]["name"], refusal="too long")), 2, ": too long"),
        ):
            with self.subTest(says):
                bad, said = self.run_with(change=change, code=code)
                self.assertTrue(bad)
                self.assertIn(says, "\n".join(said))
                self.assertNotIn("refused=0", said[-1])

    def test_named_unescapes_quotes_and_backslashes(self):
        src = 'namespace work\ntest "say \\"hi\\" now" {}\ntest "a \\\\ b" {}\ntest "keep \\\\\\"both\\\\\\"" {}\n'
        self.assertEqual(grouped.named(src), ['work.say "hi" now', 'work.a \\ b', 'work.keep \\"both\\"'])

    def test_a_package_is_always_in_the_same_group_and_the_slow_ones_are_apart(self):
        have = facts.packages()
        groups = grouped.grouped(have)
        self.assertEqual(sorted(name for group in groups for name in group), sorted(have))
        self.assertEqual(groups, grouped.grouped(dict(sorted(have.items(), reverse=True))))
        self.assertEqual(len({number for number, group in enumerate(groups) for name in group if name in ("mac", "work", "engine")}), 3)
        self.assertEqual(sorted(set(grouped.TAKES) - set(have)), [])


if __name__ == "__main__":
    unittest.main()
