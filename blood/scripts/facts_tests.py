#!/usr/bin/env python3
"""The rules of facts.py for what may run beside what, and for the test map. Processes, locks and files are made up."""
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
            ("/bin/bash ./measure.sh --rounds 1 --try", "", set()),
            ("measure-try ./measure.sh --try", "", set()),
            ("/tmp/bin/usage try /tmp/app", "", set()),
            ("/tmp/bin/usage may", "", set()),
            ("/bin/bash blood/scripts/measure/usage_tests.sh", "", set()),
            ("/made/up/bin/blood --db build/db/asan test --asan shell", "", {"a sanitizer run"}),
            ("blood test mac --ubsan", "", {"a sanitizer run"}),
            ("blood --db build/db/test test asan", "", set()),
            ("vim blood test --asan", "", set()),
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
        self.assertNotIn("the Rust check", facts.KEEPS_OUT["window"])
        self.assertIn("the Rust check", facts.KEEPS_OUT["timed"])
        self.assertEqual([work for work, jobs in facts.KEEPS_OUT.items() if "a sanitizer run" in jobs], ["play", "measurement"])
        self.assertTrue(all("a measurement" in jobs for jobs in facts.KEEPS_OUT.values()))
        self.assertLessEqual({"the Rust check", "a Blood check"}, set(facts.KEEPS_OUT["measurement"]))


class Lines(unittest.TestCase):
    def test_what_only_runs_tests_counts_as_tests(self):
        tests = "base/ids_tests.blood scripts/drive/drive.m phone/ui/PhoneTests.swift proofs/a/proof.py proofs/a/tests/proof.sh proofs/a/scripts/x/y.sh"
        for file in (tests + " proofs/a/native/drive.m proofs/a/check-archive.sh").split():
            self.assertTrue(facts.is_test(file), file)
        for file in "base/ids.blood shell/native/drive.m kit/scripts/a.blood workshop/surface.blood proofs/a/src/app.blood proofs/a/native/mac.m proofs/a/upload.sh".split():
            self.assertFalse(facts.is_test(file), file)

    def counted(self, budget, have, files=("a/b.blood", "a/b_tests.blood"), line="x\n", **limits):
        """What `lines` finds wrong, and what it prints, for files with this many lines: one of product and one of tests, if not said."""
        with tempfile.TemporaryDirectory() as folder:
            root, said = pathlib.Path(folder), io.StringIO()
            (root / "scripts").mkdir()
            (root / "scripts/budget.txt").write_text(budget)
            for name, lines in zip(files, have):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(line * lines)
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files, **limits), contextlib.redirect_stdout(said):
                return "".join(facts.lines()), said.getvalue()

    def test_all_steps_together_have_a_limit_of_their_own_and_flow_overhaul_has_only_its_budget(self):
        self.assertEqual(facts.MOST, 102_500)
        self.assertEqual(self.counted("4 20 5\n  a\n", (10, 5), MOST=10)[0], "")
        self.assertEqual(self.counted("4 20 5\n  a\n", (11, 5), MOST=10)[0], "11 lines of product without proofs/, 1 over the 10 for all steps")
        self.assertEqual(self.counted("F 20 5\n  a\n", (20, 5), MOST=10)[0], "")
        self.assertEqual(self.counted("F 20 5\n  a\n", (21, 6), MOST=10)[0], "step F has 21 lines of product, 1 over its budgetstep F has 6 lines of tests, 1 over its budget")
        self.assertIn("step F: product 0 of 20, 0 characters, tests 0 of 5\n", self.counted("4 20 5\n  a\nF 20 5\n  z\n", (1, 1))[1])

    def test_more_than_the_limit_of_all_steps_is_accepted_up_to_a_number(self):
        row = "4 20 5\n  a\naccepted all 12 0 the captain said so\n"
        found, said = self.counted(row, (12, 5), MOST=10)
        self.assertEqual(found, "")
        self.assertIn("all steps: OVER THE LIMIT by 2 lines of product, accepted up to 12: the captain said so", said)
        self.assertEqual(self.counted(row, (13, 5), MOST=10)[0], "13 lines of product without proofs/, 3 over the 10 for all steps")
        self.assertIn("within their limit again", self.counted(row, (10, 5), MOST=10)[0])

    def test_the_characters_of_product_are_printed_beside_its_lines_and_have_no_limit(self):
        files = ("a/b.blood", "a/c.m", "a/b_tests.blood", "proofs/d/e.blood")
        found, said = self.counted("5 9 9\n  a\n6 9 9\n  proofs\n", (2, 2, 2, 2), files, "é" * 900 + "\n")
        self.assertEqual(found, "")
        self.assertIn("step 5: product 4 of 9, 3,604 characters, tests 2 of 9\n", said)
        self.assertIn("step 6: product 2 of 9, 1,802 characters, tests 0 of 9\n", said)
        self.assertIn("without proofs/, which step 12 removes: product 4, 3,604 characters, tests 2\n", said)

    def test_a_step_has_each_path_once_on_a_line_of_its_own_in_order(self):
        for budget, fails in (
            ("4 9 9\n  a\n  b\n5 9 9\n  a/c\n", ""),
            ("4 9 9\n  b\n  a\n", "a after b: sort the paths of a step"),
            ("4 9 9\n  a\n5 9 9\n  a\n", "a twice"),
            ("4 9 9\n  a\n5 9 9 b\n", "paths in the row of step 5"),
            ("4 9 9\n  a/b.blood\n5 0 9\n  a\n", ""),
        ):
            with self.subTest(budget=budget):
                found = self.counted(budget, (2, 1))[0]
                self.assertEqual(bool(found), bool(fails))
                self.assertIn(fails, found)

    def test_an_accepted_overrun_is_printed_and_ends_at_its_number(self):
        line = "accepted 4 12 7 the captain said so"
        for have, accepted, printed, fails in (
            ((10, 5), "", "", ""),
            ((12, 5), "", "", "2 over its budget"),
            ((12, 5), line, "OVER BUDGET by 2 lines of product, accepted up to 12: the captain said so", ""),
            ((10, 7), line, "OVER BUDGET by 2 lines of tests, accepted up to 7: the captain said so", ""),
            ((13, 5), line, "", "3 over its budget, accepted up to 12"),
            ((12, 6), "accepted 4 12 0 why", "OVER BUDGET by 2 lines of product", "6 lines of tests, 1 over its budget"),
            ((10, 5), line, "", "step 4 is within its budget again"),
            ((10, 5), "accepted 5 12 7 why", "", "step 5, which it doesn't have"),
        ):
            with self.subTest(have=have, accepted=accepted):
                found, said = self.counted(f"4 10 5\n  a\n{accepted}\n", have)
                self.assertEqual(bool(found), bool(fails))
                self.assertIn(fails, found)
                self.assertEqual("OVER" in said, bool(printed))
                self.assertIn(printed, said)


class Deps(unittest.TestCase):
    def test_what_is_only_for_tests_stands_in_test_deps(self):
        table = "| `a` | `b`, `c`, `d` | no | What it is. `c` and `d` only for its tests |\n"
        dep = lambda name: f'Dep {{ name: "{name}", source: .Path {{ path: "../{name}" }}, caps: [.Fs] }}'
        late = lambda name: f"a/package.blood: {name} is only for the tests of a, so it belongs in test_deps"
        for product, tests, found in (("b", "cd", []), ("bc", "d", [late("c")]), ("bcd", "", [late("c"), late("d")]), ("", "bc", []), ("b", "e", ["a/package.blood: a may not depend on e"])):
            lists = [f"deps: [{' '.join(map(dep, product))}]", f"test_deps: [{' '.join(map(dep, tests))}]"]
            for order in (lists, lists[::-1]):
                with self.subTest(product=product, tests=tests, order=order), tempfile.TemporaryDirectory() as folder:
                    root = pathlib.Path(folder)
                    (root / "a").mkdir()
                    (root / "a/package.blood").write_text('Package {\n name: "a", caps: []\n ' + "\n ".join(order) + "\n}\n")
                    (root / "AGENTS.md").write_text(table)
                    with mock.patch.multiple(facts, ROOT=root, files=lambda: ["a/package.blood"]):
                        self.assertEqual(facts.deps(), found)


class Chosen(unittest.TestCase):
    # `a` is what the engine's program is built from, `b` what the server's and the app are, and `shell` has native code, as has `a.c`.
    HAVE = {"a": ("a", False, []), "a.c": ("a/c", True, ["a"]), "b": ("b", False, ["a"]), "shell": ("shell", True, []), "engine.rounds": ("scripts/engine", True, ["a"]), "mcp.server": ("mcp/server", False, ["b"]), "workshop.main": ("workshop/main", False, ["b"]), "mac": ("mac", False, ["b", "shell"])}
    ALL = {"asan", "ubsan", "build", "engine", "mcp", "workshop", *facts.ABOUT}

    def test_a_change_runs_what_it_can_have_broken(self):
        native = {"asan", "ubsan"}
        for files, steps, names in (
            (["docs/a.md"], set(), []),
            (["b/b.blood"], {"build", "mcp", "workshop"}, []),
            (["a/x.blood"], {"build", "engine", "mcp", "workshop"}, []),
            (["a/c/x.blood"], native, ["a.c"]),
            (["b/b.blood", "a/c/native/x.c", "shell/native/menu.m"], native | {"bar", "drain", "frame", "drop", "box", "build", "mcp", "workshop"}, ["a.c", "shell"]),
            (["scripts/drive/box_tests.m"], {"hands", "box"}, []),
            (["scripts/bar_test.sh"], {"bar"}, []),
            (["scripts/engine/check.sh"], native | {"engine", "mcp", "workshop"}, ["engine.rounds"]),
            (["scripts/mcp/check.sh"], {"mcp"}, []),
            (["pack/check.sh"], {"pack"}, []),
            (["scripts/workshop/check.sh"], {"workshop"}, []),
            (None, self.ALL, []),
        ):
            with self.subTest(files=files):
                run, left = facts.choose(files, self.HAVE)
                self.assertEqual(set(run), steps)
                self.assertEqual(set(left), self.ALL - steps)
                self.assertTrue(all(left.values()))
                self.assertEqual((run.get("asan", []), run.get("ubsan", [])), (names, names))

    def test_code_that_nobody_has_is_named(self):
        files = ["a/x.blood", "gone/x.blood", "c.m", "README.md", "scripts/new.sh", "pack/pack.sh", "proofs/x/x.m", "third_party/lib/a.c", "workspace.blood"]
        self.assertEqual(facts.strangers(files, self.HAVE), ["gone/x.blood", "c.m"])

    def test_everything_runs_when_it_cant_tell(self):
        for args, files, says in (((), ["a/x.blood"], ""), ((), None, "can't be told"), ((), ["gone/x.blood"], "no package has gone/x.blood"), (("--all",), ["a/x.blood"], "")):
            with self.subTest(args=args, files=files), contextlib.redirect_stdout(io.StringIO()) as said:
                with mock.patch.multiple(facts, packages=lambda: self.HAVE, changed=lambda _base, files=files: files):
                    self.assertEqual(facts.chosen(*args), [])
                self.assertIn(says, said.getvalue())
                self.assertEqual("left " in said.getvalue(), args == () and files == ["a/x.blood"])
                self.assertEqual("note " in said.getvalue(), bool(says))

    def test_a_release_leaves_out_what_is_run_by_hand_and_nothing_else(self):
        said = {}
        for how in ("--all", "--release"):
            with contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(facts.chosen(how), [])
            said[how] = out.getvalue().splitlines()
        out = ["asan", "bar", "box", "drain", "drop", "engine", "frame", "hands", "mcp", "test", "ubsan", "workshop"]
        self.assertEqual({line.split()[1] for line in said["--all"]}, set(facts.ABOUT) | set(facts.PROGRAMS) | {"asan", "ubsan", "test"})
        self.assertEqual(sorted(line for line in said["--release"] if line.startswith("run ")), ["run build", "run pack", "run takeover"])
        self.assertEqual(sorted(line.split(":")[0] for line in said["--release"] if not line.startswith("run ")), [f"left {step}" for step in out])
        # These have no choice in check.sh, so a release has them too.
        script = (facts.ROOT / "scripts/check.sh").read_text()
        self.assertEqual(re.findall(r"(?m)^step (\w+) ", script), ["deps", "lines", "map", "guard", "check", "lint"])

    def test_what_changed_is_all_since_the_branch_began(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder) / "blood"
            root.mkdir()
            git = lambda *args: subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@example.com", *args], cwd=root, check=True, capture_output=True)
            put = lambda name, text: (root / name).write_text(text)
            version = lambda n: put("workspace.blood", f'Workspace {{ members: [], toolchain: "{n}" }}\n')
            version("1")
            for name in ("moved", "gone", "same", "edited"):
                put(name, f"{name} has some words of its own\n")
            git("init", "-q", "-b", "main")
            git("add", ".")
            git("commit", "-qm", "a")
            git("checkout", "-qb", "ours")
            git("mv", "moved", "here")
            git("rm", "-q", "gone")
            git("commit", "-qm", "b")
            # What the base got since isn't ours.
            git("checkout", "-q", "main")
            put("theirs", "x")
            git("add", ".")
            git("commit", "-qm", "c")
            git("checkout", "-q", "ours")
            put("edited", "x")
            put("new", "x")
            with mock.patch.object(facts, "ROOT", root):
                self.assertEqual(facts.changed("main"), ["edited", "gone", "here", "moved", "new"])
                self.assertIsNone(facts.changed("nowhere"))
                version("2")
                self.assertIsNone(facts.changed("main"))

    def test_the_real_packages_are_all_read(self):
        have = facts.packages()
        self.assertTrue(have["shell"][1] and not have["base"][1])
        self.assertLessEqual({"engine", "store"}, set(have["engine.rounds"][2]))
        self.assertIn("mcp", have["mcp.server"][2])


class Colours(unittest.TestCase):
    def test_no_package_thins_a_finished_colour(self):
        table = "| `a` | none | no |\n"
        for file, text, found in (("a/b.blood", "x.scale_alpha(0.3)", True), ("a/b.blood", "t.laid(x, 0.3)", False), ("proofs/c.blood", "x.scale_alpha(0.3)", False)):
            with self.subTest(file=file, text=text), tempfile.TemporaryDirectory() as folder:
                root = pathlib.Path(folder)
                (root / file).parent.mkdir()
                (root / file).write_text(text)
                (root / "AGENTS.md").write_text(table)
                with mock.patch.multiple(facts, ROOT=root, files=lambda file=file: [file]):
                    self.assertEqual(facts.deps(), [f"{file}: draw see-through colours with Theme.laid, not scale_alpha"] if found else [])


class Map(unittest.TestCase):
    def problems(self, says, *closing, rust="it_works", more=()):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder) / "blood"
            for name, text in (
                ("scripts/budget.txt", "# STEP PRODUCT TESTS\n6      10 10\n11+12  10 10\n"),
                ("docs/test-map/made-up.md", f"| `a/src/a.rs` `it_works` | {says} |\n"),
                ("../rust/crates/a/src/a.rs", "".join(f"#[test]\nfn {name}() {{}}\n" for name in rust.split())),
                *more,
            ):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text)
            with mock.patch.object(facts, "ROOT", root), contextlib.redirect_stdout(io.StringIO()) as said:
                found = facts.test_map(*closing)
            self.said = said.getvalue()
            return found

    def test_no_test_says_that_words_are_absent_that_it_could_never_hear(self):
        # Blood's `speak` has a `?` for each byte of "…" and the like, so such words are looked for with `hands.spoken`.
        absent = re.compile(r"!\s*(?:\w+\.)*(?:says|all_says|spoken|said|heard)(?:\(\))?\.contains\((\"[^\"]*\"|\w+)\)")
        def deaf(line):
            return any(not (m[1] if m[1][0] == '"' else line).isascii() for m in absent.finditer(line))
        self.assertTrue(deaf('    assert !r.says().contains("Open…")') and deaf('    for w in ["Open…"] { assert !says.contains(w) }'))
        self.assertFalse(deaf('    assert !r.says().contains(hands.spoken("Open…")) && said.contains("Open…") && !said.contains("Open")'))
        found = [f"{f}: {line.strip()}" for f in facts.files() if f.endswith("_tests.blood") for line in open(f, encoding="utf-8") if deaf(line)]
        self.assertEqual(found, [])

    def test_the_tests_a_macro_makes_count_too(self):
        plain = "#[test]\n#[ignore]\n// Why.\nfn plain() {}\nfn helper() {}\n"
        self.assertEqual(facts.rust_tests(plain), {"plain"})
        # One of each kind the Rust app has, as it is written there.
        for macro, made in (
            ("webkit_tests", "    /// Why.\n    fn made() {\n        fn inner() {}\n    }\n"),
            ("goldens", '    made => "board/busy",\n'),
            ("goldens", '    made: "open" => "prs",\n'),
            ("workbenches", '    made => "workbench", "missions/workbench";\n'),
            ("reached_with_tab", '    made => "missions/board";\n'),
        ):
            for test, want in (("$(#[test]\n        ", {"plain", "made"}), ("", {"plain"})):
                with self.subTest(macro=macro, made=made, makes_tests=bool(test)):
                    rules = f"macro_rules! {macro} {{\n    () => {{\n        {test}fn $name() {{}}\n    }};\n}}\n"
                    self.assertEqual(facts.rust_tests(f"{plain}{rules}{macro}! {{\n{made}}}\n"), want)
        proptest = "proptest! {\n    #![proptest_config(ProptestConfig::with_cases(9))]\n    #[test]\n    fn made(n in 0..9) {}\n}\n"
        self.assertEqual(facts.rust_tests(plain + proptest), {"plain", "made"})

    def test_a_step_is_not_done_while_a_row_waits_for_it(self):
        for says, closing, wants in (
            ("later: step 6: why", (), None),
            ("later: step 6: why", ("11",), None),
            ("later: step 6: why", ("6",), "it_works still waits for step 6"),
            ("later: step 12: why", ("12",), "it_works still waits for step 12"),
            ("later: step 7: why", (), "no step 7"),
            ("not covered: why", ("6",), None),
            ("not covered: why", ("7",), "no step 7"),
            ("later: step 6:", (), "no reason and no later step"),
            ("later: why", (), "no reason and no later step"),
        ):
            with self.subTest(says=says, closing=closing):
                found = self.problems(says, *closing)
                self.assertEqual(len(found), 1 if wants else 0, found)
                self.assertIn(wants or "", "".join(found))

    def test_in_ci_a_change_in_rust_is_a_note_and_a_blood_test_that_is_gone_still_fails(self):
        row, there = '`a/a_tests.blood` "it works"', ("a/a_tests.blood", 'test "it works" {}\n')
        new, gone, lost = "made-up.md: a/src/a.rs newer has no row", "made-up.md: a/src/a.rs has no test it_works", 'made-up.md: no test "it works" in a/a_tests.blood'
        for rust, more, behind, fails in (
            ("it_works", [there], [], []),
            ("it_works newer", [there], [new], []),
            ("newer", [there], [gone, new], []),
            ("it_works", [], [], [lost]),
            ("it_works newer", [], [new], [lost]),
        ):
            with self.subTest(rust=rust, more=more):
                self.assertEqual(self.problems(row, "--notes", rust=rust, more=more), fails)
                self.assertEqual([one for one in self.said.splitlines() if one.startswith("note ")], [f"note {one}" for one in behind])
                for by_hand in ((), ("6",)):
                    self.assertEqual(sorted(self.problems(row, *by_hand, rust=rust, more=more)), sorted(behind + fails))
                    self.assertNotIn("note ", self.said)


class Shows(unittest.TestCase):
    def test_a_step_that_failed_shows_first_what_failed_further_up_and_then_its_end(self):
        shows = next(line for line in (facts.ROOT / "scripts/check.sh").read_text().splitlines() if line.startswith("shows() "))
        end = [f"ok    {n}" for n in range(39)]
        for above, first in (
            (["ok    a", "FAIL  the box", "  fail cases=1: b", "ok    failure is told", "failures are fine"], ["FAIL  the box", "  fail cases=1: b"]),
            ([f"FAIL  {n}" for n in range(30)], [f"FAIL  {n}" for n in range(20)]),
            ([], []),
        ):
            with self.subTest(above=above), tempfile.NamedTemporaryFile("w+") as log:
                log.write("\n".join([*above, "FAIL  at the end", *end]) + "\n")
                log.flush()
                said = subprocess.run(["/bin/bash", "-c", shows + '; shows "$1"', "-", log.name], check=True, capture_output=True, text=True).stdout
                self.assertEqual(said.splitlines(), ["        " + line for line in [*first, "FAIL  at the end", *end]])


class Alone(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.lock = pathlib.Path(folder.name) / "check.lock"

    def start(self, *command, minutes=1, first="pass"):
        code = first + "; import facts, pathlib, sys; print(*facts.alone(*sys.argv[3:], lock=pathlib.Path(sys.argv[1]), minutes=float(sys.argv[2])))"
        args = [sys.executable, "-B", "-c", code, str(self.lock), str(minutes), *command]
        process = subprocess.Popen(args, cwd=pathlib.Path(__file__).parent, stdout=subprocess.PIPE, text=True)
        self.addCleanup(process.stdout.close)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        return process

    def owner(self, **how):
        """Has the lock, and a child that outlives it."""
        process = self.start("/bin/bash", "-c", "sleep 30 >/dev/null & echo $!; wait", **how)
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

    def test_a_lock_that_is_opened_as_file_9_is_kept_as_well(self):
        self.owner(first="import os; [os.dup2(0, n) for n in range(3, 9)]")
        second = self.start("/bin/echo", "in")
        self.assertIn("for the Blood check of process", second.stdout.readline())
        time.sleep(1.5)
        self.assertIsNone(second.poll())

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

    def test_what_it_starts_can_do_without_the_lock_and_it_keeps_it(self):
        first = self.start("/bin/bash", "-c", "[ -e /dev/fd/9 ] && bash -c '[ -e /dev/fd/9 ] || echo closed' 9>&-; read -r _ < <(sleep 5)")
        self.assertEqual(first.stdout.readline(), "closed\n")
        self.assertIn("FAIL  busy", self.start("/bin/echo", "in", minutes=0.01).communicate(timeout=20)[0])

    def test_it_runs_under_nice(self):
        nice = self.start("/bin/bash", "-c", "ps -o nice= -p $$").stdout.readline()
        self.assertEqual(int(nice), min(os.nice(0) + 10, 19))


class Writers(unittest.TestCase):
    def test_every_place_that_writes_a_log_a_notification_or_a_debug_text_is_listed(self):
        with mock.patch.multiple(facts, CLEANED={"a.blood"}, OWN_WORDS={"b.blood"}):
            for file, text, found in (
                ("c.blood", "folder.append(name, text, 9)", "Put what others wrote"), ("c.blood", "home.inner(.Logs)", "Put what others wrote"),
                ("c.blood", 'std.sys.Stdio.eprintln("$why")', "Put what others wrote"), ("c.m", 'NSLog(@"%s", why);', "Put what others wrote"),
                ("c.blood", ".Some(.Notify {\n        id: one", "Put what others wrote"), ("c.blood", "wish is .Notify { id, .. }", ""), ("c.blood", "// folder.append(name)", ""),
                ("c.blood", "all.append_move(more)", ""), ("a.blood", "folder.append(name, redactor.line(text), 9)", ""), ("a.blood", "folder.append(name, text, 9)", "puts nothing through"),
                ("b.blood", "folder.append(name, OWN, 9)", ""), ("b.blood", "nothing", "take it out"), ("a.blood", "redactor.clean(text)", "take it out"),
            ):
                with self.subTest(file=file, text=text):
                    bad = facts.unlisted_writers({file: text})
                    self.assertEqual(len(bad), bool(found))
                    self.assertIn(found, "".join(bad))

    def test_the_lists_name_only_files_there_are(self):
        self.assertEqual({f for f in facts.CLEANED | facts.OWN_WORDS if not (facts.ROOT / f).is_file()}, set())


class Shortened(unittest.TestCase):
    def test_what_is_shortened_before_it_is_cleaned_is_found(self):
        for text, found in (("base.first_chars(redactor.line(words), 60)", False), ("redactor.line(base.first_chars(words, 60))", True), ("shown(secrets, one_line(input, 200))", True),
                            ("one_line(shown(secrets, input), 200)", False), ("first_line(mask(what), 120)", False), ("mask(first_line(what, 120))", True),
                            ("quoted: base.start_of(said, 300)", False), ("quoted: base.first_chars(said, 300)", True), ("mask(name) // first_line(what)", False)):
            with self.subTest(text=text):
                self.assertEqual(facts.cuts_first(text), found)


class Sheets(unittest.TestCase):
    def test_what_covers_the_window_without_kit_is_found(self):
        for text, found in (("ui.Style { overlay: true, blocks_input: true }", True), ("v.describe_dialog()", True), ("ui.kit.dialog(mut v, key)", True),
                            ("blocks_input: true } kit.sheet(mut v, key)", False), ("blocks_input: true } kit.question(mut v)", False), ("blocks_input: s.open } kit.plain_sheet(mut v)", False),
                            ("ui.Style { overlay: true, blocks_input: false }", False), ("kit.sheet(mut v, key)", False)):
            with self.subTest(text=text):
                self.assertEqual(facts.unseen_sheet(text), found)

    def test_a_script_in_a_page_that_counts_as_a_press_is_found(self):
        ours = (facts.ROOT / "shell/native/page.m").read_text()
        after = "    [page callAsyncJavaScript:MEASURE arguments:@{} inFrame:nil];"
        for text, found in ((ours, False), ("shell_page_run(page, world, MEASURE, @[], nil);", False), (after, True), (ours + after, True),
                            (after + ours, True), ("[page evaluateJavaScript:js completionHandler:nil];", True), ("[page _evaluateJavaScript:js];", True)):
            with self.subTest(text=text[-60:]):
                self.assertEqual(facts.runs_as_press(text), found)


class Built(unittest.TestCase):
    def test_a_program_of_other_code_is_refused_and_a_change_that_is_not_in_it_is_none(self):
        """`up` uses `low`, and `other` is nobody's. Each change is made after `up` was built, and taken back after the look."""
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            put = lambda at, text: ((root / at).parent.mkdir(parents=True, exist_ok=True), (root / at).write_text(text))
            put("workspace.blood", 'members: ["up", "low", "other"]')
            for name, uses in ("up", "low"), ("low", ""), ("other", ""):
                put(f"{name}/package.blood", f'Package {{ name: "{name}" deps: [{f"""Dep {{ name: "{uses}" }}""" if uses else ""}] }}')
                put(f"{name}/main.blood", "old")
            listed = lambda: sorted(str(f.relative_to(root)) for f in root.rglob("*") if f.is_file() and "build" not in f.relative_to(root).parts)

            def blood(command, **_):
                put(command[-1], "a program")
                if self.breaks:
                    put("low/main.blood", "changed meanwhile")
                return mock.Mock(returncode=0)

            self.breaks = False
            with mock.patch.object(facts, "ROOT", root), mock.patch.object(facts, "files", listed), mock.patch.object(facts.subprocess, "run", blood):
                self.assertIn("isn't built from", facts.build("--built", "up:one")[0])
                put("build/one", "from before anybody wrote that down")
                self.assertIn("isn't built from", facts.build("--built", "up:one")[0])
                self.assertEqual((facts.build("up:one"), facts.build("--built", "up:one")), ([], []))
                for at, counts in ("up/main.blood", True), ("low/main.blood", True), ("low/new.c", True), ("workspace.blood", True), ("other/main.blood", False), ("low/main_tests.blood", False):
                    with self.subTest(at=at):
                        was = (root / at).read_text() if (root / at).is_file() else None
                        put(at, (was or "") + " ")
                        self.assertEqual(bool(facts.build("--built", "up:one")), counts)
                        (root / at).unlink() if was is None else put(at, was)
                        self.assertEqual(facts.build("--built", "up:one"), [])
                self.breaks = True
                facts.build("up:one")
                self.assertEqual(len(facts.build("--built", "up:one")), 1)


class Lint(unittest.TestCase):
    def found(self, *names, severity="advice"):
        """What it says when lint has a finding in each of these, with one package in the top folder and one under scripts/."""
        findings = [{"def_name": name, "rule": "sleep_in_test", "message": "it sleeps", "severity": severity} for name in names]
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            (root / "AGENTS.md").write_text("| `web` | none | yes |\n| `webtest` | `web` | yes |\n")
            for place, name in (("web", "web"), ("scripts/web", "webtest")):
                (root / place).mkdir(parents=True)
                (root / place / "package.blood").write_text(f'Package {{ name: "{name}" }}')
            with mock.patch.object(facts, "ROOT", root), mock.patch("sys.stdin", io.StringIO(json.dumps({"findings": findings}))):
                return facts.lint()

    def test_our_packages_are_named_wherever_they_lie_and_blood_s_are_not(self):
        for name in ("web.ask", "webtest.a test: with a. dot"):
            with self.subTest(name=name):
                self.assertEqual(self.found("ui.row", name), [f"{name}: sleep_in_test: it sleeps"])
        self.assertEqual(self.found("ui.row", "website.page"), [])

    def test_a_warning_is_named_even_when_it_is_none_of_ours(self):
        self.assertEqual(self.found("ui.row", severity="warning"), ["ui.row: sleep_in_test: it sleeps"])

    def test_no_findings_at_all_is_not_a_pass(self):
        with mock.patch("sys.stdin", io.StringIO("{}")):
            self.assertEqual(facts.lint(), ["blood lint gave no findings; see check"])


if __name__ == "__main__":
    unittest.main()
