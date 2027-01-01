#!/usr/bin/env python3
"""The rules of grouped.py, with a made-up Blood: every test that the source has is run once, or the check is red."""
import collections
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

    elapsed = {}

    def run_with(self, *names, change=lambda number, said: None, code=0, texts=None, left=(), by="", kept=None, cones="", whole="", head="4" * 40, plan=None):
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

            if kept is not None:
                (root / "build/db").mkdir(parents=True)
                (root / "build/db/cones.json").write_text(kept if isinstance(kept, str) else json.dumps({"head": "1" * 40, "cones": kept}))
            self.root, self.lists, self.slowest, self.where = root, [], [], {}
            for name, text in (plan or {}).items():
                (root / "build/db").mkdir(parents=True, exist_ok=True)
                (root / "build/db" / name).write_text(json.dumps(text))

            def blood(command, **how):
                if command[:2] == ["git", "rev-parse"]:
                    return mock.Mock(stdout=head + "\n", returncode=0)
                if "--list" in command and "--json" in command:
                    asks = command[command.index("--list") + 1:]
                    self.lists.append(asks)
                    names = [name for ask in asks for name in (blood_names(ask) if ask in texts else [ask])]
                    if cones is None:
                        return mock.Mock(returncode=2, stdout="")
                    listed = cones or {}
                    return mock.Mock(returncode=0, stdout=json.dumps({"refusals": [], "choices": [{"name": name, "cone": listed.get(name, f"cone of {name}")} for name in names]}))
                if "--list" in command:
                    return mock.Mock(stdout="".join(f"{name} (depth 0, Direct) native\n" for name in blood_names(command[-1])))
                number, asks = command[2][-1], command[command.index("test") + 1:]
                # As Blood: --slowest N names how long each test took, at most N of them.
                slowest = int(asks[asks.index("--slowest") + 1]) if "--slowest" in asks else 0
                asks = [ask for at, ask in enumerate(asks) if ask != "--slowest" and asks[at - 1:at] != ["--slowest"]]
                self.asked.append(asks)
                self.slowest.append(slowest)
                self.where[number] = asks
                # As Blood: -k NAME --exact picks among what the others ask for, and over 500 named tests it refuses.
                picked = {asks[at + 1] for at, ask in enumerate(asks) if ask == "-k"}
                self.assertEqual("--exact" in asks, bool(picked))
                asks = [ask for at, ask in enumerate(asks) if ask not in ("-k", "--exact") and asks[at - 1:at] != ["-k"]]
                if sum(ask not in texts for ask in asks) > 500:
                    return mock.Mock(returncode=2, stdout=json.dumps({"refusals": [{"name": "selection", "why": "over 500 tests; pass --all-reaching"}], "choices": [], "ok": False}))
                names = [name for ask in asks for name in (blood_names(ask) if ask in texts else [ask])]
                said = {"refusals": [], "ok": code == 0, "choices": [result(name) for name in names if not picked or name in picked]}
                if slowest:
                    said["slowest"] = [{"name": one["name"], "elapsed_ms": self.elapsed.get(one["name"], 100)} for one in said["choices"]][:slowest]
                change(number, said)
                return mock.Mock(returncode=said.get("code", code), stdout=said.get("instead", json.dumps(said)))
            have = {"a": ("a",), "b": ("b",), "c": ("c",)}
            with mock.patch.multiple(facts, ROOT=root, files=lambda: sorted(texts), packages=lambda: have, not_on_27=lambda: [("test", one) for one in left], is_27=lambda: True), \
                    mock.patch.object(facts, "whole_why", lambda base, have, scope=None: whole), mock.patch.dict(os.environ, {"CLAWBAN_TESTS_BY": by, "CLAWBAN_TESTS_BASE": "base"}), \
                    mock.patch.object(subprocess, "run", blood), contextlib.redirect_stdout(io.StringIO()) as said, contextlib.redirect_stderr(io.StringIO()) as self.times:
                bad = grouped.main(*names)
                self.ran = json.loads((root / "build/db/cones.ran.json").read_text()) if (root / "build/db/cones.ran.json").exists() else None
                self.left = {name: json.loads((root / "build/db" / name).read_text()) for name in grouped.facts.BESIDE_DBS if (root / "build/db" / name).exists()}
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

    def test_by_cone_only_the_tests_whose_cone_isnt_mains_run_and_those_left_out_are_counted(self):
        same = {"a.one": "cone of a.one", "a.in.too": "cone of a.in.too", "b.two": "an older cone"}
        bad, said = self.run_with(by="cone", kept=same)
        self.assertFalse(bad, said)
        # a.in.too and a.one reach main's code: only b.two, whose cone changed, and the new one, which main hadn't, run. By name behind the files
        # that main's run asked for, and a group that runs all of them is asked for as there.
        self.assertEqual(sorted(self.asked), [["a/a_tests.blood", "a/in/b_tests.blood", "-k", 'a.a "b" $c.', "--exact"], ["b/b_tests.blood"]])
        self.assertEqual(said, ["left out: 2 tests, as each reaches the same code as main's green run of 111111111 (their cones are the same)",
                                "4 tests in 2 groups, each in exactly one: 2 ran and 0 were reused, 2 were left out, as the same code as main's green run of 111111111, failed=0 refused=0"])
        # The listing asks for the same as the run would.
        self.assertEqual(sorted(self.lists), [["a/a_tests.blood", "a/in/b_tests.blood"], ["b/b_tests.blood"]])
        # All the same: nothing runs, and all count.
        bad, said = self.run_with(by="cone", kept={name: f"cone of {name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")})
        self.assertEqual((bad, self.asked, said[-1]), (False, [], "4 tests in 0 groups, each in exactly one: 0 ran and 0 were reused, 4 were left out, as the same code as main's green run of 111111111, failed=0 refused=0"))
        # One that is left out and is also run, or that nobody knows of, is still red.
        bad, said = self.run_with(by="cone", kept=same, change=lambda number, said: number == "2" and said["choices"].append(result("a.one")))
        self.assertTrue(bad)
        self.assertIn("FAIL  in more than one group: a.one", said)

    def test_by_cone_over_500_tests_of_one_group_run_by_name_too(self):
        texts = {"a/a_tests.blood": "namespace a\n" + "".join(f'test "{n}" {{}}\n' for n in range(600)), "b/b_tests.blood": 'namespace b\ntest "two" {}\n'}
        bad, said = self.run_with(by="cone", texts=texts, kept={"a.0": "cone of a.0", "b.two": "cone of b.two"})
        self.assertFalse(bad, said)
        self.assertEqual(said[-1], "601 tests in 1 groups, each in exactly one: 599 ran and 0 were reused, 2 were left out, as the same code as main's green run of 111111111, failed=0 refused=0")
        self.assertEqual([ask for ask in self.asked[0] if ask.endswith(".blood")], ["a/a_tests.blood"])

    def test_by_cone_all_that_is_reached_runs_when_in_doubt(self):
        everything = [["a/a_tests.blood", "a/in/b_tests.blood"], ["b/b_tests.blood"]]
        same = {"a.one": "cone of a.one", "b.two": "cone of b.two"}
        for what, how, says in (
            ("nothing kept", dict(), "main's database has no cones"),
            ("cones that can't be read", dict(kept="{not json"), "main's cones can't be read"),
            ("something else changed", dict(kept=same, whole="blood/mac/native/link.m changed, which isn't Blood code: a test may build it, link it or read it"),
             "blood/mac/native/link.m changed, which isn't Blood code: a test may build it, link it or read it"),
            ("a cone that can't be listed", dict(kept=same, cones=None), "a cone can't be listed"),
        ):
            with self.subTest(what):
                bad, said = self.run_with(by="cone", **{"cones": {}, **how})
                self.assertFalse(bad, said)
                self.assertEqual(sorted(self.asked), everything)
                # As all ran, of all packages, it lists their cones too, after each group's run, unless they can't be listed.
                cones = "cones: none, as a cone can't be listed" if how.get("cones", {}) is None else "cones: 4 tests listed, at most 0 s after a group"
                self.assertEqual(said, [f"all that is reached runs: {says}", cones, "4 tests in 2 groups, each in exactly one: 4 ran and 0 were reused, failed=0 refused=0"])
        # Not in a check that doesn't ask for it: main's own, a release's or one that began from nothing.
        self.run_with(kept=same, cones={})
        self.assertEqual((sorted(self.asked), self.lists), (everything, []))

    def test_mains_fill_leaves_the_cones_of_all_tests_only_when_all_passed(self):
        self.run_with(by="keep", cones={})
        self.assertEqual(self.ran, {"all": True, "head": "4" * 40, "tree": "4" * 40, "cones": {name: f"cone of {name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")}})
        self.assertIn("cones: 4 tests listed", self.run_with(by="keep", cones={})[1])
        # Without them it says why, in a line that check.sh shows.
        for what, how, why in (("one failed", dict(change=lambda number, said: number == "2" and said["choices"][0]["observation"].update(stop="Failed")), "not all passed"),
                               ("not all packages", dict(names=("b",)), "not all packages ran"), ("a cone that can't be listed", dict(cones=None), "a cone can't be listed"),
                               ("not main's fill", dict(by=""), None)):
            with self.subTest(what):
                names = how.pop("names", ())
                said = self.run_with(*names, **{"by": "keep", "cones": {}, **how})[1]
                self.assertIsNone(self.ran)
                self.assertEqual([line for line in said if line.startswith("cones: ")], [f"cones: none, as {why}"] if why else [])

    def test_a_prs_check_by_cone_that_passed_leaves_mains_cones_with_those_it_listed_over_them(self):
        kept = {"a.one": "cone of a.one", "b.two": "an older cone", "gone.one": "of a test that main had"}
        self.run_with(by="cone", kept=kept)
        self.assertEqual(self.ran, {"all": True, "head": "4" * 40, "tree": "4" * 40, "cones": {**kept, **{name: f"cone of {name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")}}})
        # Red, or not by cone: nothing is left to offer main.
        for what, how in (("one failed", dict(kept=kept, change=lambda number, said: said["choices"][0]["observation"].update(stop="Failed"))), ("not by cone", dict(by="", kept=kept))):
            with self.subTest(what):
                self.run_with(**{"by": "cone", **how})
                self.assertIsNone(self.ran)

    def test_a_prs_check_by_cone_of_which_all_ran_lists_the_cones_of_all_and_leaves_them(self):
        kept = {"a.one": "cone of a.one", "b.two": "an older cone", "gone.one": "of a test that main had"}
        everything = {name: f"cone of {name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")}
        # Run whole as it was in doubt, or as nothing was kept: the cones of all that ran, and nothing of main's, each group's listed after its run.
        for what, how in (("in doubt", dict(kept=kept, whole="blood/mac/native/link.m changed")), ("nothing kept", dict())):
            with self.subTest(what):
                said = self.run_with(by="cone", cones={}, **how)[1]
                self.assertEqual(self.ran, {"all": True, "head": "4" * 40, "tree": "4" * 40, "cones": everything})
                self.assertIn("cones: 4 tests listed, at most 0 s after a group", said)
                self.assertEqual(sorted(self.lists), [["a/a_tests.blood", "a/in/b_tests.blood"], ["b/b_tests.blood"]])
        # A few that were only late: check.sh runs them again, and offers them only when they pass then.
        def late(number, said):
            if number == "2":
                said["choices"][0]["observation"].update(stop="Timeout")
                said.update(ok=False, code=1)
        said = self.run_with(by="cone", cones={}, change=late)[1]
        self.assertEqual((self.code, self.ran["cones"]), (75, everything))
        # Of some packages only, as most PRs that run all that they reach: without main's cones, those of all tests, also of a group that doesn't run;
        # with them, those of what ran over main's, which hold for what the PR doesn't reach.
        said = self.run_with("b", by="cone", cones={})[1]
        self.assertEqual((self.asked, sorted(self.lists), self.ran["cones"]), ([["b/b_tests.blood"]], [["a/a_tests.blood", "a/in/b_tests.blood"], ["b/b_tests.blood"]], everything))
        self.run_with("b", by="cone", cones={}, kept=kept, whole="blood/b/native/x.m changed")
        self.assertEqual((self.lists, self.ran["cones"]), ([["b/b_tests.blood"]], {**kept, "b.two": "cone of b.two"}))
        # Red, or with a cone that can't be listed: none, and it says why.
        for what, how, why in (("one failed", dict(change=lambda number, said: said["choices"][0]["observation"].update(stop="Failed")), "not all passed"),
                               ("a cone that can't be listed", dict(cones=None), "a cone can't be listed"), ("of some packages, one that can't be listed", dict(cones=None, names=("b",)), "a cone can't be listed")):
            with self.subTest(what):
                names = how.pop("names", ())
                said = self.run_with(*names, **{"by": "cone", "cones": {}, **how})[1]
                self.assertIsNone(self.ran)
                self.assertEqual([line for line in said if line.startswith("cones: ")], [f"cones: none, as {why}"])

    def test_a_prs_check_by_cone_of_packages_without_tests_offers_mains_cones_or_all_listed(self):
        kept = {"a.one": "cone of a.one", "b.two": "an older cone"}
        self.assertEqual(self.run_with("c", by="cone", kept=kept), (False, ["these packages have no tests of their own", "cones: main's, of 2 tests"]))
        self.assertEqual((self.asked, self.lists, self.ran["cones"]), ([], [], kept))
        everything = {name: f"cone of {name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")}
        self.assertEqual(self.run_with("c", by="cone", cones={}), (False, ["these packages have no tests of their own", "cones: 4 tests listed"]))
        self.assertEqual((self.asked, self.ran["cones"]), ([], everything))
        self.assertEqual(self.run_with("c", by="cone", cones=None)[1], ["these packages have no tests of their own", "cones: none, as a cone can't be listed"])
        self.assertIsNone(self.ran)
        # Not by cone: as before.
        self.assertEqual((self.run_with("c", kept=kept), self.ran), ((False, ["these packages have no tests of their own"]), None))

    def test_a_few_late_tests_dont_cost_the_cones_of_mains_fill_or_of_a_prs_check_by_cone(self):
        # check.sh runs those again, and keeps or offers nothing unless they pass then.
        def late(number, said):
            if number == "2":
                said["choices"][0]["observation"].update(stop="Timeout")
                said.update(ok=False, code=1)
        self.run_with(by="keep", cones={}, change=late)
        self.assertEqual((self.code, len(self.ran["cones"])), (75, 4))
        self.run_with(by="cone", kept={"a.one": "cone of a.one", "b.two": "an older cone"}, change=late)
        self.assertEqual((self.code, self.ran["cones"]["b.two"]), (75, "cone of b.two"))

    def test_cones_alone_lists_all_tests_and_runs_none(self):
        texts = self.TEXTS
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for f, text in texts.items():
                (root / f).parent.mkdir(parents=True, exist_ok=True)
                (root / f).write_text(text)
            asked = []

            def blood(command, **how):
                if command[:2] == ["git", "rev-parse"]:
                    return mock.Mock(stdout="5" * 40 + "\n", returncode=0)
                asked.append(command)
                if "--list" in command and "--json" in command:
                    asks = command[command.index("--list") + 1:]
                    return mock.Mock(returncode=0 if listing else 2, stdout=json.dumps({"refusals": [], "choices": [{"name": name, "cone": f"cone of {name}"} for ask in asks for name in self.BLOOD_NAMES.get(ask, [ask])]}))
                return mock.Mock(stdout="".join(f"{name} (depth 0, Direct) native\n" for name in self.BLOOD_NAMES[command[-1]]))
            for listing, parts in ((True, {}), (False, {}), (True, {"a": 2})):
                with self.subTest(listing=listing, parts=parts), mock.patch.dict(grouped.PARTS, parts, clear=True), mock.patch.multiple(facts, ROOT=root, files=lambda: sorted(texts), packages=lambda: {"a": ("a",), "b": ("b",), "c": ("c",)}, not_on_27=lambda: [], is_27=lambda: True), \
                        mock.patch.object(subprocess, "run", blood), contextlib.redirect_stdout(io.StringIO()) as said:
                    (root / "build/db/cones.ran.json").unlink(missing_ok=True)
                    self.assertEqual(grouped.only_cones(), 0 if listing else 1)
                    self.assertEqual(said.getvalue(), "cones: 4 tests listed\n" if listing else "cones: none, as a cone can't be listed\n")
                    ran = json.loads((root / "build/db/cones.ran.json").read_text()) if listing else None
                    self.assertEqual(ran, {"all": True, "head": "5" * 40, "tree": "5" * 40, "cones": {name: f"cone of {name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")}} if listing else None)
                    self.assertFalse((root / "build/db/cones.ran.json").exists() and not listing)
                    # Nothing ran: every call to Blood only listed.
                    self.assertTrue(all("--list" in command for command in asked))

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

    def test_groups_go_by_measured_times_and_a_package_stays_where_its_database_has_it(self):
        have = {"a": ("a",), "b": ("b",), "c": ("c",), "d": ("d",), "e": ("e",)}
        # By TIMES, the slowest first, each to the group that takes least: not by TAKES, which knows none of these.
        times = {"a": 90, "b": 50, "c": 45, "d": 40, "e": 10}
        self.assertEqual(sorted(map(sorted, grouped.grouped(have, placed={}, times=times))), [["a"], ["b", "e"], ["c", "d"]])
        # Those that PLAN has stay in their group, as their databases are there, whatever the times say now; a new one goes where least is.
        placed = {"a": 1, "b": 1, "c": 2, "d": 3}
        self.assertEqual(grouped.grouped(have, placed=placed, times=times), [["a", "b"], ["c"], ["d", "e"]])
        # One that doesn't fit this many groups is no plan.
        self.assertEqual(sorted(map(sorted, grouped.grouped(have, placed={"a": 4}, times=times))), [["a"], ["b", "e"], ["c", "d"]])
        # Without either, as before: by TAKES.
        self.assertEqual(grouped.grouped(have, placed={}, times={}), grouped.grouped(have, placed={}, times={"x": 1}))

    def test_mains_fill_leaves_which_group_each_was_in_and_from_nothing_how_long_each_took(self):
        # b's test took 300 ms of its group's time; a's three 100 each, of the other: each gets its group's seconds by those shares.
        type(self).elapsed = {"b.two": 300}
        try:
            self.run_with(by="keep", cones={})
        finally:
            type(self).elapsed = {}
        self.assertEqual(set(self.slowest), {grouped.SLOWEST})
        plan, times = self.left[grouped.PLAN], self.left[grouped.TIMES]
        self.assertEqual(sorted(plan), ["a", "b", "c"])
        self.assertEqual(self.where[str(plan["a"])][:2], ["a/a_tests.blood", "a/in/b_tests.blood"])
        self.assertEqual(sorted(times), ["a", "b"])
        self.assertTrue(all(isinstance(seconds, float) and seconds >= 0 for seconds in times.values()), times)
        # A check that begins from it keeps its groups, whatever the times say: here a in the third.
        self.run_with(by="cone", plan={grouped.PLAN: {"a": 3, "b": 1, "c": 2}, grouped.TIMES: {"a": 1, "b": 99}})
        self.assertEqual(sorted(self.where), ["1", "3"])
        self.assertEqual(self.where["3"], ["a/a_tests.blood", "a/in/b_tests.blood"])
        self.assertEqual((self.slowest, self.left), ([0, 0], {grouped.PLAN: {"a": 3, "b": 1, "c": 2}, grouped.TIMES: {"a": 1, "b": 99}}))
        # A fill from a copy, of which some were reused, keeps the groups but measures nothing; a red one leaves neither.
        def reused(number, said):
            said["choices"][0]["cached"] = True
        self.run_with(by="keep", cones={}, change=reused, plan={grouped.PLAN: {"a": 2, "b": 3, "c": 1}, grouped.TIMES: {"a": 5}})
        self.assertEqual(self.left, {grouped.PLAN: {"a": 2, "b": 3, "c": 1}, grouped.TIMES: {"a": 5}})
        self.run_with(by="keep", cones={}, change=lambda number, said: said["choices"][0]["observation"].update(stop="Failed"))
        self.assertEqual(self.left, {})

    def test_named_unescapes_quotes_and_backslashes(self):
        src = 'namespace work\ntest "say \\"hi\\" now" {}\ntest "a \\\\ b" {}\ntest "keep \\\\\\"both\\\\\\"" {}\n'
        self.assertEqual(grouped.named(src), ['work.say "hi" now', 'work.a \\ b', 'work.keep \\"both\\"'])

    def test_a_package_is_always_in_the_same_group_and_the_slow_ones_are_apart(self):
        have = facts.packages()
        groups = grouped.grouped(have, placed={}, times={})
        units = sorted(name if name not in grouped.PARTS else f"{name}#{part}" for name in have for part in range(1, grouped.PARTS.get(name, 1) + 1))
        self.assertEqual(sorted(unit for group in groups for unit in group), units)
        self.assertEqual(groups, grouped.grouped(dict(sorted(have.items(), reverse=True)), placed={}, times={}))
        self.assertEqual(len({number for number, group in enumerate(groups) for unit in group if unit in ("mac", "work", "engine")}), 3)
        self.assertEqual(sorted(set(grouped.TAKES) - set(have)), [])
        self.assertEqual(sorted(set(grouped.PARTS) - set(have)), [])

    def test_the_parts_of_a_package_are_in_groups_of_their_own_and_none_has_more_tests_than_blood_puts_in_one_program(self):
        have = facts.packages()
        groups, place = grouped.grouped(have, placed={}, times={}), grouped.units(have)
        for name, parts in grouped.PARTS.items():
            numbers = [number for number, group in enumerate(groups) for unit in group if unit.startswith(f"{name}#")]
            self.assertEqual((len(numbers), len(set(numbers))), (parts, parts))
            self.assertEqual(sorted(set(unit for f, unit in place.items() if f.endswith("_tests.blood") and facts.owner(f, have) == name)), [f"{name}#{part}" for part in range(1, parts + 1)])
        # Each file is in one place, and the tests of a place fit in one program of Blood's: else that package needs more parts.
        tests = collections.Counter()
        for f, unit in place.items():
            self.assertEqual(unit.split("#")[0], facts.owner(f, have))
            tests[unit] += len(grouped.named((facts.ROOT / f).read_text()))
        self.assertEqual({unit: n for unit, n in tests.items() if n > grouped.COHORT}, {})
        self.assertTrue(set(grouped.PARTS) <= {unit.split("#")[0] for unit in tests if "#" in unit})
        # Made up: three parts of a, apart, of eight files, in order.
        with mock.patch.multiple(grouped, PARTS={"a": 3}, GROUPS=3), mock.patch.multiple(facts, files=lambda: [f"a/{n}_tests.blood" for n in range(8)] + ["a/a.blood", "b/b_tests.blood"]):
            self.assertEqual(sorted(map(sorted, grouped.grouped({"a": ("a",), "b": ("b",)}, placed={}, times={}))), [["a#1"], ["a#2"], ["a#3", "b"]])
            self.assertEqual(grouped.units({"a": ("a",), "b": ("b",)}), {**{f"a/{n}_tests.blood": f"a#{1 + n * 3 // 8}" for n in range(8)}, "a/a.blood": "a#1", "b/b_tests.blood": "b"})


class PlanOnlyList(unittest.TestCase):
    """Blood 0.0.26+ plan-only `--list` (`listing: true, cone: ""`) with cones returned on completed run choices."""

    TEXTS = Grouped.TEXTS
    BLOOD_NAMES = Grouped.BLOOD_NAMES

    def run_plan_only(self, *names, by="", kept=None, kept_head="1" * 40, changed_by_ref=None, reaching=None, whole_by_ref=None, is_ancestor=True, base_commit="1" * 40):
        changed_by_ref = changed_by_ref or {}
        whole_by_ref = whole_by_ref or {}
        reaching = set() if reaching is None else set(reaching)
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for f, text in self.TEXTS.items():
                (root / f).parent.mkdir(parents=True, exist_ok=True)
                (root / f).write_text(text)
            if kept is not None:
                (root / "build/db").mkdir(parents=True, exist_ok=True)
                (root / "build/db/cones.json").write_text(json.dumps({"head": kept_head, "cones": kept}))
            lists, reaching_calls, asked = [], [], []

            def blood(command, **how):
                if command[:2] == ["git", "rev-parse"]:
                    return mock.Mock(stdout="4" * 40 + "\n", returncode=0)
                if command[:3] == ["git", "merge-base", "--is-ancestor"]:
                    return mock.Mock(returncode=0 if is_ancestor else 1, stdout="")
                if command[:2] == ["git", "merge-base"]:
                    return mock.Mock(returncode=0, stdout=base_commit + "\n")
                if "--list" in command and "--all-reaching" in command:
                    asks = command[command.index("--all-reaching") + 1:]
                    reaching_calls.append(asks)
                    return mock.Mock(returncode=0, stdout=json.dumps({"listing": True, "refusals": [], "choices": [{"name": name, "cone": ""} for name in sorted(reaching)]}))
                if "--list" in command and "--json" in command:
                    asks = command[command.index("--list") + 1:]
                    lists.append(asks)
                    test_names = [name for ask in asks for name in (self.BLOOD_NAMES[ask] if ask in self.TEXTS else [ask])]
                    return mock.Mock(returncode=0, stdout=json.dumps({"listing": True, "refusals": [], "choices": [{"name": name, "cone": ""} for name in test_names]}))
                asks = command[command.index("test") + 1:]
                asks = [ask for at, ask in enumerate(asks) if ask != "--slowest" and asks[at - 1:at] != ["--slowest"]]
                asked.append(asks)
                picked = {asks[at + 1] for at, ask in enumerate(asks) if ask == "-k"}
                file_asks = [ask for at, ask in enumerate(asks) if ask not in ("-k", "--exact") and asks[at - 1:at] != ["-k"]]
                test_names = [name for ask in file_asks for name in self.BLOOD_NAMES[ask] if not picked or name in picked]
                choices = [{**result(name), "cone": f"run-cone:{name}"} for name in test_names]
                return mock.Mock(returncode=0, stdout=json.dumps({"refusals": [], "ok": True, "choices": choices}))

            have = {"a": ("a",), "b": ("b",), "c": ("c",)}
            with mock.patch.multiple(facts, ROOT=root, files=lambda: sorted(self.TEXTS), packages=lambda: have, not_on_27=lambda: [], is_27=lambda: True), \
                    mock.patch.object(facts, "whole_why", lambda ref, h=None, scope=None: whole_by_ref.get(ref, "")), \
                    mock.patch.object(facts, "changed", lambda ref, head=None: changed_by_ref.get(ref, [])), \
                    mock.patch.dict(os.environ, {"CLAWBAN_TESTS_BY": by, "CLAWBAN_TESTS_BASE": "origin/main"}), \
                    mock.patch.object(subprocess, "run", blood), contextlib.redirect_stdout(io.StringIO()) as out, contextlib.redirect_stderr(io.StringIO()):
                code = grouped.only_cones() if by == "--cones" else grouped.main(*names)
                ran = json.loads((root / "build/db/cones.ran.json").read_text()) if (root / "build/db/cones.ran.json").exists() else None
        return code, out.getvalue().splitlines(), lists, reaching_calls, asked, ran

    def test_keep_and_whole_use_run_cones_without_dead_list_calls(self):
        # --keep reads cones directly from run results: 0 --list calls.
        code, said, lists, _, _, ran = self.run_plan_only(by="keep")
        self.assertEqual((code, lists), (0, []))
        self.assertEqual(ran["cones"], {name: f"run-cone:{name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")})
        self.assertIn("cones: 4 tests listed", said)
        # whole (full run, no kept): 0 --list calls, all cones from run results.
        code, _, lists, _, _, ran = self.run_plan_only(by="cone")
        self.assertEqual((code, lists), (0, []))
        self.assertEqual(ran["cones"], {name: f"run-cone:{name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")})
        # whole (partial run, no kept): 0 --list calls for the ran group ("b"), 1 plan-only --list for the idle group ("a").
        code, _, lists, _, asked, ran = self.run_plan_only("b", by="cone")
        self.assertEqual((code, asked, lists), (0, [["b/b_tests.blood"]], [["a/a_tests.blood", "a/in/b_tests.blood"]]))
        self.assertEqual(ran["cones"], {"a.one": "listed", 'a.a "b" $c.': "listed", "a.in.too": "listed", "b.two": "run-cone:b.two"})

    def test_by_cone_lists_once_per_group_and_diffs_against_kept_head(self):
        kept = {name: f"old:{name}" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")}
        # Commits landed between kept_head and origin/main (origin/main diff is empty, kept_head diff touches a/a.blood).
        code, said, lists, reaching_calls, asked, ran = self.run_plan_only(
            by="cone", kept=kept, kept_head="1" * 40, base_commit="2" * 40,
            changed_by_ref={"origin/main": [], "1" * 40: ["a/a.blood"]}, reaching={"a.one"},
        )
        self.assertEqual(code, 0, said)
        # Exactly one --list call per group (2 groups), not two.
        self.assertEqual(len(lists), 2)
        self.assertEqual(reaching_calls, [["a/a.blood"]])
        self.assertEqual(asked, [["a/a_tests.blood", "a/in/b_tests.blood", "-k", "a.one", "--exact"]])
        self.assertEqual(ran["cones"]["a.one"], "run-cone:a.one")
        # If kept_head is not behind HEAD, fall back to running all reached tests.
        code, said, lists, reaching_calls, asked, ran = self.run_plan_only(
            by="cone", kept=kept, kept_head="1" * 40, base_commit="2" * 40, is_ancestor=False,
        )
        self.assertEqual((code, reaching_calls, len(asked)), (0, [], 2))
        self.assertIn("all that is reached runs: main's kept head 111111111 is not behind HEAD", said)
        # If kept_head..origin/main touched a test outside a partial run's `names`, do not carry stale cones into cones.ran.json.
        code, said, _, _, asked, ran = self.run_plan_only(
            "b", by="cone", kept=kept, kept_head="1" * 40, base_commit="2" * 40,
            changed_by_ref={"1" * 40: ["a/a.blood"]}, reaching={"a.one"},
        )
        self.assertEqual((code, asked, ran), (0, [], None))
        # Same for a partial `whole` run when kept_head != merge-base(origin/main).
        code, _, _, _, asked, ran = self.run_plan_only(
            "b", by="cone", kept=kept, kept_head="1" * 40, base_commit="2" * 40,
            whole_by_ref={"origin/main": "b/native/x.m changed"},
        )
        self.assertEqual((code, asked, ran), (0, [["b/b_tests.blood"]], None))

    def test_only_cones_and_no_test_packages_work_with_plan_only_list(self):
        code, said, lists, _, _, ran = self.run_plan_only(by="--cones")
        self.assertEqual((code, len(lists), said), (0, 2, ["cones: 4 tests listed"]))
        self.assertEqual(ran["cones"], {name: "listed" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")})
        # Package with no tests of its own and no kept cones.
        code, said, lists, _, asked, ran = self.run_plan_only("c", by="cone")
        self.assertEqual((code, asked, len(lists), said), (0, [], 2, ["these packages have no tests of their own", "cones: 4 tests listed"]))
        self.assertEqual(ran["cones"], {name: "listed" for name in ("a.one", 'a.a "b" $c.', "a.in.too", "b.two")})


class RealCones(unittest.TestCase):
    """With the real Blood, in a made-up workspace: b's test reaches a only through c. A line of a that breaks it changes its cone, so a PR's check
    runs it, and a test that reaches nothing changed is left out."""
    FILES = {"workspace.blood": 'Workspace {\n    members: ["a", "b", "c"]\n    toolchain: "0.0.30"\n}\n', "a/package.blood": 'Package { name: "a", caps: [] }\n',
             "a/a.blood": "namespace a\n\npub fn value() -> u64 { 1u64 }\n", "c/package.blood": 'Package { name: "c", caps: [], deps: [Dep { name: "a", source: .Path { path: "../a" } }] }\n',
             "c/c.blood": "namespace c\n\npub fn twice() -> u64 { a.value() * 2u64 }\n", "b/package.blood": 'Package { name: "b", caps: [], deps: [Dep { name: "c", source: .Path { path: "../c" } }] }\n',
             "b/b.blood": "namespace b\n\npub fn more() -> u64 { c.twice() + 1u64 }\n",
             "b/b_tests.blood": 'namespace b\n\ntest "more is three" { assert more() == 3u64 }\ntest "alone" { assert 1u64 + 1u64 == 2u64 }\n'}

    def checked(self, root, by, base="base"):
        with mock.patch.multiple(facts, ROOT=root, files=lambda: sorted(self.FILES), not_on_27=lambda: [], is_27=lambda: True), mock.patch.object(facts, "whole_why", lambda ref, have, scope=None: ""), \
                mock.patch.dict(os.environ, {"CLAWBAN_TESTS_BY": by, "CLAWBAN_TESTS_BASE": base}), contextlib.redirect_stdout(io.StringIO()) as said, contextlib.redirect_stderr(io.StringIO()):
            code = grouped.only_cones() if by == "--cones" else grouped.main()
        return code, said.getvalue().splitlines()

    def test_a_broken_line_reached_only_through_another_package_is_selected_and_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for f, text in self.FILES.items():
                (root / f).parent.mkdir(parents=True, exist_ok=True)
                (root / f).write_text(text)
            git = lambda *args: subprocess.run(["git", *args], cwd=root, check=True, capture_output=True, text=True).stdout.strip()
            git("init", "-q", "-b", "base")
            git("add", "-A")
            git("-c", "user.name=a", "-c", "user.email=a@example.com", "commit", "-qm", "base")
            head = git("rev-parse", "HEAD")
            # main's fill: all pass, and their cones are left for keeping.
            code, said = self.checked(root, "keep")
            self.assertEqual((code, said[-1]), (0, "2 tests in 1 groups, each in exactly one: 2 ran and 0 were reused, failed=0 refused=0"), said)
            cones = json.loads((root / "build/db/cones.ran.json").read_text())["cones"]
            self.assertEqual(sorted(cones), ["b.alone", "b.more is three"])
            # --cones works on Blood 0.0.30's plan-only --list too.
            (root / "build/db/cones.ran.json").unlink()
            code, said = self.checked(root, "--cones")
            self.assertEqual((code, said), (0, ["cones: 2 tests listed"]), said)
            self.assertEqual(sorted(json.loads((root / "build/db/cones.ran.json").read_text())["cones"]), ["b.alone", "b.more is three"])
            (root / "build/db" / facts.CONES).write_text(json.dumps({"head": head, "cones": cones}))
            # A PR that changes nothing of it runs nothing.
            code, said = self.checked(root, "cone")
            self.assertEqual((code, said[-1]), (0, f"2 tests in 0 groups, each in exactly one: 0 ran and 0 were reused, 2 were left out, as the same code as main's green run of {head[:9]}, failed=0 refused=0"), said)
            # One that breaks a, which b's test reaches only through c: it runs, and is red. The other is left out.
            (root / "a/a.blood").write_text("namespace a\n\npub fn value() -> u64 { 2u64 }\n")
            code, said = self.checked(root, "cone")
            self.assertEqual(code, 1, said)
            self.assertIn(f"left out: 1 tests, as each reaches the same code as main's green run of {head[:9]} (their cones are the same)", said)
            self.assertIn("FAIL  b.more is three: Failed", said)
            self.assertIn("  5 != 3", said)
            self.assertEqual(said[-1], f"2 tests in 1 groups: 1 ran and 0 were reused, 1 were left out, as the same code as main's green run of {head[:9]}, failed=1 refused=0")
            # Even if that change landed on origin/main after `head` (so diff against origin/main is empty), diffing against `head` still catches it.
            git("add", "a/a.blood")
            git("-c", "user.name=a", "-c", "user.email=a@example.com", "commit", "-qm", "advance main")
            git("branch", "-f", "origin_main", "HEAD")
            code, said = self.checked(root, "cone", base="origin_main")
            self.assertEqual(code, 1, said)
            self.assertIn("FAIL  b.more is three: Failed", said)
            self.assertEqual(said[-1], f"2 tests in 1 groups: 1 ran and 0 were reused, 1 were left out, as the same code as main's green run of {head[:9]}, failed=1 refused=0")


if __name__ == "__main__":
    unittest.main()
