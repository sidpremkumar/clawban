#!/usr/bin/env python3
"""The rules of facts.py for what may run beside what, and for the test map. Processes, locks and files are made up."""
import contextlib
import io
import json
import os
import pathlib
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
            ("python3 blood/scripts/measure/usage_tests.py", "", set()),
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
        tests = "base/ids_tests.blood scripts/drive/drive.m fixtures/workshop-demo/server.py fixtures/a/b.blood phone/ui/PhoneTests.swift proofs/a/proof.py proofs/a/tests/proof.sh proofs/a/scripts/x/y.sh"
        for file in (tests + " proofs/a/native/drive.m proofs/a/check-archive.sh").split():
            self.assertTrue(facts.is_test(file), file)
        for file in "base/ids.blood shell/native/drive.m kit/scripts/a.blood workshop/surface.blood proofs/a/src/app.blood proofs/a/native/mac.m proofs/a/upload.sh".split():
            self.assertFalse(facts.is_test(file), file)

    def counted(self, budget, have, **limits):
        """What `lines` finds wrong, and what it prints, for a file of product and one of tests with this many lines."""
        with tempfile.TemporaryDirectory() as folder:
            root, said, files = pathlib.Path(folder), io.StringIO(), ["a/b.blood", "a/b_tests.blood"]
            (root / "scripts").mkdir()
            (root / "scripts/budget.txt").write_text(budget)
            (root / "a").mkdir()
            for name, lines in zip(files, have):
                (root / name).write_text("x\n" * lines)
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files, **limits), contextlib.redirect_stdout(said):
                return "".join(facts.lines()), said.getvalue()

    def test_all_steps_together_have_a_limit_of_their_own(self):
        self.assertEqual(facts.MOST, 88_000)
        self.assertEqual(self.counted("4 20 5 a\n", (10, 5), MOST=10)[0], "")
        self.assertEqual(self.counted("4 20 5 a\n", (11, 5), MOST=10)[0], "11 lines of product without proofs/, 1 over the 10 for all steps")

    def test_workshop_budget_is_isolated_from_port_cap_and_excludes_third_party(self):
        with tempfile.TemporaryDirectory() as folder:
            root, said = pathlib.Path(folder), io.StringIO()
            (root / "scripts").mkdir()
            (root / "scripts/budget.txt").write_text("4 20 5 a\nW 15 10 workshop fixtures third_party\n")
            files = ["a/b.blood", "workshop/c.blood", "fixtures/demo/server.py", "third_party/v/lib.c"]
            for name, count in zip(files, (10, 12, 8, 500)):
                p = root / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text("x\n" * count)
            (root / "third_party/v/LICENSE").write_text("MIT\n")
            (root / "third_party/v/UPSTREAM.md").write_text("Pinned: " + "a" * 40 + "\n")
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files, MOST=10), contextlib.redirect_stdout(said):
                self.assertEqual(facts.lines(), [])
            out = said.getvalue()
            self.assertIn("step W: product 12 of 15, tests 8 of 10", out)
            self.assertIn("without proofs/, which step 12 removes: product 10, tests 0", out)
            self.assertIn("vendored (third_party/): 500", out)
            # Missing LICENSE or unpinned UPSTREAM.md under third_party/<pkg>/ fails.
            (root / "third_party/v/LICENSE").unlink()
            (root / "third_party/v/UPSTREAM.md").write_text("unpinned\n")
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files, MOST=10), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(facts.lines(), ["third_party/v: missing LICENSE", "third_party/v: UPSTREAM.md must exist and name a pinned 40-hex commit SHA"])
            (root / "third_party/v/LICENSE").write_text("MIT\n")
            (root / "third_party/v/UPSTREAM.md").write_text("Pinned: " + "a" * 40 + "\n")
            # Step W still enforces its own product cap independently of MOST.
            (root / "workshop/c.blood").write_text("x\n" * 16)
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files, MOST=10), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(facts.lines(), ["step W has 16 lines of product, 1 over its budget"])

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
                found, said = self.counted(f"4 10 5 a\n{accepted}\n", have)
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
            (["b/b.blood", "a/c/native/x.c", "shell/native/menu.m"], native | {"bar", "drain", "frame", "box", "build", "mcp", "workshop"}, ["a.c", "shell"]),
            (["scripts/drive/box_tests.m"], {"hands", "box"}, []),
            (["scripts/bar_test.sh"], {"bar"}, []),
            (["scripts/engine/check.sh"], native | {"engine", "mcp", "workshop"}, ["engine.rounds"]),
            (["scripts/mcp/check.sh"], {"mcp"}, []),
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
        files = ["a/x.blood", "gone/x.blood", "c.m", "README.md", "scripts/new.sh", "proofs/x/x.m", "fixtures/demo/server.py", "third_party/lib/a.c", "workspace.blood"]
        self.assertEqual(facts.strangers(files, self.HAVE), ["gone/x.blood", "c.m"])

    def test_everything_runs_when_it_cant_tell(self):
        for args, files, says in (((), ["a/x.blood"], ""), ((), None, "can't be told"), ((), ["gone/x.blood"], "no package has gone/x.blood"), (("--all",), ["a/x.blood"], "")):
            with self.subTest(args=args, files=files), contextlib.redirect_stdout(io.StringIO()) as said:
                with mock.patch.multiple(facts, packages=lambda: self.HAVE, changed=lambda _base, files=files: files):
                    self.assertEqual(facts.chosen(*args), [])
                self.assertIn(says, said.getvalue())
                self.assertEqual("left " in said.getvalue(), args == () and files == ["a/x.blood"])
                self.assertEqual("note " in said.getvalue(), bool(says))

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
    def problems(self, says, *closing):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder) / "blood"
            for name, text in (
                ("scripts/budget.txt", "# STEP PRODUCT TESTS\n6      10 10\n11+12  10 10\n"),
                ("docs/test-map/made-up.md", f"| `a/src/a.rs` `it_works` | {says} |\n"),
                ("../rust/crates/a/src/a.rs", "#[test]\nfn it_works() {}\n"),
            ):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text)
            with mock.patch.object(facts, "ROOT", root), contextlib.redirect_stdout(io.StringIO()):
                return facts.test_map(*closing)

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
