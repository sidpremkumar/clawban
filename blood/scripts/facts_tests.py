#!/usr/bin/env python3
"""The rules of facts.py for what may run beside what, and for the test map. Processes, locks and files are made up."""
import ast
import contextlib
import hashlib
import io
import json
import os
import pathlib
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import facts  # noqa: E402
import proofs  # noqa: E402

MENTIONS = "bash -c sleep 2; : blood/scripts/check.sh blood/scripts/measure/measure.sh"
# What the made-up programs are links to, one file of each text. macOS looks at a program's file the first time it starts, for up to a second on a busy
# Mac, and a new file is new to it: with a link that is once for all tests.
PROGRAMS = tempfile.TemporaryDirectory()


def program(path, text):
    """A made-up program at PATH that runs TEXT, as a link. Nothing may write into it: the end of the run looks."""
    one = pathlib.Path(PROGRAMS.name, hashlib.sha256(text.encode()).hexdigest())
    if not one.exists():
        new = one.with_suffix(".new")
        new.write_text(text)
        new.chmod(0o755)
        new.rename(one)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.unlink(missing_ok=True)
    os.link(one, path)


def tearDownModule():
    changed = [one.name for one in pathlib.Path(PROGRAMS.name).iterdir() if hashlib.sha256(one.read_bytes()).hexdigest() != one.name]
    PROGRAMS.cleanup()
    assert not changed, f"a test wrote into the made-up programs {changed}"


def unread_in(text, root):
    """The files and folders in `text` that lie where facts.UNREAD says no test reads. Of a path that is put together it is the folder, and only what is there counts."""
    found = {at if "$" not in at else at.split("$")[0].rpartition("/")[0] + "/" for at in re.findall(r'"([^"\n]*)"', text)}
    return {at for at in found if at.strip("./") and not (at in facts.UNREAD and (root / at).is_dir()) and any(facts.lies_in(at, one) for one in facts.UNREAD) and (root / at).exists()}


class Beside(unittest.TestCase):
    def found(self, command, folder="", me=0):
        return facts.running(f"  1     0 /sbin/launchd\n 40     1 {command}\n 41    40 python3 facts.py busy\n", me, lambda _: folder)

    def test_who_is_running(self):
        for command, folder, want in (
            ("/bin/bash scripts/check.sh", "/made/up/blood", {"a Blood check"}),
            ("/bin/bash /made/up/blood/scripts/check.sh --alone", "", {"a Blood check"}),
            ("/bin/bash ./measure.sh --rounds 1", "", {"a measurement"}),
            ("bash -x blood/scripts/measure/measure.sh", "", {"a measurement"}),
            ("/bin/bash ./measure.sh --rounds 1", "/made/up/blood/scripts/measure", {"a measurement"}),
            ("bash scripts/measure/measure.sh", "/made/up/blood", {"a measurement"}),
            ("bash ../measure/measure.sh", "/made/up/blood/scripts/drive", {"a measurement"}),
            ("bash /made/up/blood/scripts/measure/measure.sh --app A.app", "/", {"a measurement"}),
            # Another project's script of that name.
            ("bash /made/up/another/measure/measure.sh lint -- scripts/lint.sh", "/made/up/another", set()),
            ("bash another/measure/measure.sh", "/made/up", set()),
            ("bash another/measure/measure.sh", "", set()),
            ("/bin/bash ./measure.sh", "/made/up/another/measure", set()),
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
            (MENTIONS, "blood", set()),
            ("vim blood/scripts/check.sh", "blood", set()),
            ("/bin/bash scripts/check.sh", "another", set()),
            ("/bin/bash another/scripts/check.sh", "blood", set()),
        ):
            with self.subTest(command=command, folder=folder):
                self.assertEqual(self.found(command, folder), want)

    def test_the_caller_and_its_parents_do_not_count(self):
        self.assertEqual(self.found("/bin/bash blood/scripts/check.sh", me=41), set())

    def test_nothing_runs_beside_a_measurement_and_it_beside_nothing(self):
        self.assertEqual([work for work, jobs in facts.KEEPS_OUT.items() if "a sanitizer run" in jobs], ["play", "measurement"])
        self.assertTrue(all("a measurement" in jobs for jobs in facts.KEEPS_OUT.values()))
        self.assertIn("a Blood check", facts.KEEPS_OUT["measurement"])


class Tests(unittest.TestCase):
    def test_what_only_runs_tests_counts_as_tests(self):
        tests = "base/ids_tests.blood scripts/drive/drive.m phone/ui/PhoneTests.swift"
        for file in tests.split():
            self.assertTrue(facts.is_test(file), file)
        for file in "base/ids.blood shell/native/drive.m kit/scripts/a.blood workshop/surface.blood".split():
            self.assertFalse(facts.is_test(file), file)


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
    # `hands` is what only the tests of `b` use.
    HAVE = {"a": ("a", False, [], []), "a.c": ("a/c", True, ["a"], []), "b": ("b", False, ["a"], ["hands"]), "hands": ("scripts/hands", False, [], []), "shell": ("shell", True, [], []), "engine.rounds": ("scripts/engine", True, ["a"], []), "mcp.server": ("mcp/server", False, ["b"], []), "workshop.main": ("workshop/main", False, ["b"], []), "mac": ("mac", False, ["b", "shell"], [])}
    ALWAYS = {"check", "lint"}
    ALL = {"check", "lint", "test", "asan", "ubsan", *facts.ABOUT, *facts.PROGRAMS}

    def setUp(self):
        patcher = mock.patch.dict(os.environ, {"CLAWBAN_CHECK_REACH": ""})
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_a_change_runs_what_it_can_have_broken(self):
        native = {"asan", "ubsan"}
        # The packages with native code that changed, and those whose tests run: None is none, [] is all.
        for files, steps, names, tests in (
            (["docs/a.md", "PLAN.md"], self.ALWAYS, [], None),
            (["b/b.blood"], self.ALWAYS | {"build", "mcp", "workshop"}, [], ["b", "mac", "mcp.server", "workshop.main"]),
            (["a/x.blood"], self.ALWAYS | {"build", "engine", "mcp", "workshop"}, [], ["a", "a.c", "b", "engine.rounds", "mac", "mcp.server", "workshop.main"]),
            (["a/c/x.blood"], self.ALWAYS | native, ["a.c"], ["a.c"]),
            (["b/b.blood", "a/c/native/x.c", "shell/native/menu.m"], self.ALWAYS | native | {"bar", "drain", "frame", "drop", "box", "build", "mcp", "workshop"}, ["a.c", "shell"], ["a.c", "b", "mac", "mcp.server", "shell", "workshop.main"]),
            (["scripts/hands/x.blood"], self.ALWAYS, [], ["b", "hands"]),
            (["scripts/drive/box_tests.m"], self.ALWAYS | {"hands", "box"}, [], ["mac"]),
            (["scripts/bar_test.sh"], self.ALWAYS | {"bar"}, [], None),
            (["scripts/ios/files_tests.c"], self.ALWAYS | {"phone"}, [], None),
            (["link/Sources/GateCore/Gate.swift"], self.ALWAYS | {"link"}, [], None),
            (["scripts/engine/check.sh"], self.ALWAYS | native | {"engine", "mcp", "workshop"}, ["engine.rounds"], ["engine.rounds"]),
            *(([f"scripts/{one}/check.sh"], self.ALWAYS | {one}, [], None) for one in ("mcp", "recover", "workshop", "landing")),
            *(([one], self.ALWAYS | {"pack", "publishing"}, [], None) for one in ("pack/check.sh", "scripts/pack/signtrial/trial.sh")),
            (["scripts/facts.py"], self.ALWAYS | {"hands", "publishing"}, [], None),
            (["scripts/check.sh"], self.ALWAYS | {"publishing"}, [], None),
            (["../.github/workflows/ci.yml"], {"publishing"}, [], None),
            (["../scripts/ci-release-plan.sh"], {"publishing"}, [], None),
            (["b/sample.sql"], self.ALWAYS | {"build", "mcp", "workshop"}, [], ["b", "mac", "mcp.server", "workshop.main"]),
            (["scripts/not-on-27.txt"], self.ALWAYS | {"box"}, [], []),
            (["package.lock"], self.ALWAYS, [], []),
            (["somewhere/new.json", "docs/a.md"], self.ALWAYS, [], []),
            (None, self.ALL, [], []),
        ):
            with self.subTest(files=files):
                run, left = facts.choose(files, self.HAVE)
                steps = steps if tests is None else steps | {"test"}
                self.assertEqual(run.get("test"), tests)
                self.assertEqual(set(run), steps)
                self.assertEqual(set(left), self.ALL - steps)
                self.assertTrue(all(left.values()))
                self.assertEqual((run.get("asan", []), run.get("ubsan", [])), (names, names))

    def test_a_step_runs_for_all_that_its_programs_use(self):
        have = facts.packages()
        for step, more in facts.PROGRAMS.items():
            for used in facts.used_by(*(one.split(":")[0] for one in more), have=have):
                self.assertIn(step, facts.choose([f"{have[used][0]}/x.blood"], have)[0], used)

    def test_test_deps_do_not_propagate_transitively_to_product_dependents(self):
        have = facts.packages()
        # `parts` is no longer in `kit`'s test_deps (cycle broken); changing it only tests `parts` and `windows`.
        parts_tested = set(facts.tested(["scripts/parts/x.blood"], have))
        direct_parts = {"parts"} | {name for name, (_, _, pd, td) in have.items() if "parts" in pd or "parts" in td}
        self.assertEqual(parts_tested, direct_parts)
        self.assertNotIn("kit", parts_tested)
        self.assertNotIn("mac", parts_tested)
        self.assertNotIn("shell", parts_tested)
        # `hands` is in `kit`'s test_deps (and other UI packages); changing it triggers `kit` (1 hop) without propagating to `kit`'s product dependent `shell`.
        hands_tested = set(facts.tested(["scripts/hands/x.blood"], have))
        self.assertEqual(hands_tested, {"hands"} | {name for name, (_, _, pd, td) in have.items() if "hands" in pd or "hands" in td})
        self.assertIn("kit", hands_tested)
        self.assertNotIn("shell", hands_tested)

    def test_code_that_nobody_has_is_named(self):
        files = ["a/x.blood", "gone/x.blood", "c.m", "README.md", "scripts/new.sh", "pack/pack.sh", "third_party/lib/a.c", "workspace.blood", "../scripts/x.sh"]
        self.assertEqual(facts.strangers(files, self.HAVE), ["gone/x.blood", "c.m"])

    def test_everything_runs_when_it_cant_tell(self):
        for args, files, says in (((), ["a/x.blood"], ""), ((), None, "can't be told"), ((), ["gone/x.blood"], "no package has gone/x.blood"), (("--all",), ["a/x.blood"], "")):
            with self.subTest(args=args, files=files), contextlib.redirect_stdout(io.StringIO()) as said:
                with mock.patch.multiple(facts, packages=lambda: self.HAVE, changed=lambda _base, files=files: files, not_on_27=list):
                    self.assertEqual(facts.chosen(*args), [])
                self.assertIn(says, said.getvalue())
                left = {line.split(":")[0][5:] for line in said.getvalue().splitlines() if line.startswith("left ")}
                self.assertEqual(left - {"asan", "ubsan"} != set(), args == () and files == ["a/x.blood"])
                self.assertEqual({"asan", "ubsan"} <= left, args == ())
                self.assertEqual("note " in said.getvalue(), bool(says))

    def test_a_pull_request_leaves_out_the_sanitizers_and_nothing_else_and_names_what_they_would_have_had(self):
        files = ["a/c/x.blood", "shell/native/menu.m"]
        why = "a pull request's check doesn't run the sanitizers, only --all does; for "
        for args, changed, names in (("--base", "HEAD^1"), files, "a.c shell"), ((), files, "a.c shell"), (("--base", "HEAD^1"), None, "all packages"):
            with self.subTest(args=args, changed=changed), contextlib.redirect_stdout(io.StringIO()) as out:
                with mock.patch.multiple(facts, packages=lambda: self.HAVE, changed=lambda _base, changed=changed: changed, not_on_27=list):
                    self.assertEqual(facts.chosen(*args), [])
                said = out.getvalue().splitlines()
                self.assertEqual([line for line in said if "san: " in line], [f"left {step}: {why}{names}" for step in ("asan", "ubsan")])
                # Of the slow steps, those whose own files changed: box, for shell/native/menu.m.
                moved = set() if changed is None else {step for step in facts.MOVED if not any(facts.lies_in(f, one) for f in changed for one in facts.OWN[step])}
                # And guard's tests that read the tree in place of all of guard, as no script changed.
                tree = set() if changed is None else {"tree"}
                self.assertEqual({line.split()[1] for line in said if line.startswith("run ")}, set(facts.choose(changed, self.HAVE)[0]) - {"asan", "ubsan"} - moved | tree)

    def test_a_pull_request_leaves_the_slow_steps_to_main_unless_their_own_scripts_changed(self):
        # Each has its own scripts, and main's check runs all of them.
        self.assertEqual(set(facts.NOT_FOR_A_PULL) - set(facts.SANITIZERS), set(facts.OWN))
        self.assertEqual(set(facts.MOVED), set(facts.OWN))
        self.assertFalse(set(facts.OWN) & set(facts.NOT_FOR_A_RELEASE))
        everything = ["base/ids.blood", "shell/links.blood", "pack/pack.sh", "scripts/facts.py", "scripts/check.sh", "recover/keep.blood", "mcp/server/x.blood", "workshop/main/x.blood"]
        for files, runs in (
            # A change that reaches all of them runs none: as #866 did, which changed `shell`.
            (everything, set()),
            (["scripts/pack/workflow_tests.rb"], {"publishing"}),
            (["../.github/workflows/ci.yml"], {"publishing"}),
            (["../scripts/ci-bundle.sh"], {"publishing"}),
            (["scripts/pack/check.sh"], {"publishing", "pack"}),
            (["scripts/recover/check.sh"], {"recover"}),
            (["scripts/bar_test.sh"], {"bar"}),
            (["scripts/drop_test.sh", "shell/links.blood"], {"drop"}),
            (["scripts/drive/box_tests.m"], {"box"}),
            (["scripts/drive/play_tests.sh"], {"hands"}),
            # Box: what its programs are built from, and nothing else of scripts/drive.
            (["shell/native/menu.m"], {"bar", "drain", "box"}),
            (["shell/native/frame.m"], {"frame"}),
            (["shell/native/stage.m"], set()),
            (["scripts/drive/still.h"], {"box"}),
            (["scripts/drive/box_tests.sh"], {"box"}),
            (["scripts/drive/drive.m", "scripts/drive/eyes.swift"], set()),
            (["scripts/measure/usage_tests.sh"], {"hands"}),
            (["scripts/engine/check.sh"], {"engine"}),
            (["scripts/mcp/check.sh"], {"mcp"}),
            (["scripts/mcp/tools.py"], {"mcp"}),
            (["scripts/workshop/fixtures/workshop-demo/server.py"], {"workshop"}),
            (["mcp/tools/x.blood"], {"mcp"}),
            (["scripts/workshop/check.sh"], {"workshop"}),
            (["scripts/landing/check.sh"], {"landing"}),
            # What can't be told runs them all.
            (None, set(facts.MOVED)),
        ):
            with self.subTest(files=files), contextlib.redirect_stdout(io.StringIO()) as out:
                with mock.patch.multiple(facts, packages=facts.packages, changed=lambda _base, files=files: files, not_on_27=list):
                    self.assertEqual(facts.chosen(), [])
                said = out.getvalue().splitlines()
                ran = {line.split()[1] for line in said if line.startswith("run ")}
                self.assertEqual(ran & set(facts.OWN), runs)
                self.assertFalse([line for line in said if line.startswith("after")])
                # What the change would have run says why it doesn't.
                for step in (set(facts.OWN) - runs) & set(facts.choose(files, facts.packages())[0]):
                    where = "main's release check runs it" if step in facts.FOR_A_RELEASE else "main's run of the slow steps has it"
                    self.assertTrue(any(line.startswith(f"left {step}: {where}, and nothing changed in ") for line in said), step)
                self.assertTrue(set(facts.OWN) - runs <= {line.split(":")[0][5:] for line in said if line.startswith("left ")})

    def test_a_pull_request_that_changes_no_script_runs_only_the_guards_tests_that_read_the_tree(self):
        def said(*args, files):
            with mock.patch.multiple(facts, changed=lambda _base: files, not_on_27=list), contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(facts.chosen(*args), [])
            lines = out.getvalue().splitlines()
            return "tree" if "run tree" in lines and any(line.startswith("left guard: ") for line in lines) else "guard" if not any(line.split()[1] in ("tree", "guard:") for line in lines) else lines
        for files, wants in ((["base/ids.blood"], "tree"), (["shell/native/menu.m", "docs/a.md"], "tree"), (["../docs/releasing.md"], "tree"), ([], "tree"),
                             (["base/ids.blood", "scripts/check.sh"], "guard"), (["scripts/drive/box_tests.m"], "guard"), (["../.github/workflows/ci.yml"], "tree"),
                             (["../.github/workflows/ci.yml", "../scripts/ci-bundle.sh"], "guard"),
                             (["../scripts/ci-bundle.sh"], "guard"), (["workspace.blood"], "guard"), (None, "guard")):
            with self.subTest(files=files):
                self.assertEqual(said(files=files), wants)
        for how in "--all", "--release", "--slow", "--sanitizers":
            with self.subTest(how=how):
                self.assertEqual(said(how, files=["base/ids.blood"]), "guard")

    def test_the_parts_side_by_side_have_each_test_once_and_end_as_one_run_would(self):
        tests = [f"t{n}" for n in range(23)]
        shared = [share(tests, f"{n}/{PARTS}") for n in range(PARTS)]
        self.assertEqual((sorted(sum(shared, [])), max(map(len, shared)) - min(map(len, shared))), (sorted(tests), 1))
        # Anything wrong is wrong; only late is late; told to stop, it stops.
        for codes, wants in (([0] * PARTS, 0), ([0, 75, 0], 75), ([75, 1, 75], 1), ([0, 1], 1), ([143, 75], 143), ([75, 75], 75)):
            self.assertEqual(worst(codes), wants, codes)

    def test_what_tree_leaves_out_reads_only_scripts_and_is_named_by_what_is_there(self):
        every = lambda suite: [one for part in suite for one in (every(part) if isinstance(part, unittest.TestSuite) else [part])]
        with mock.patch.dict(os.environ):
            os.environ.pop("CLAWBAN_GUARD", None)
            names = {f"{type(one).__name__}.{one._testMethodName}" for one in every(unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__]))}
        self.assertLessEqual(set(facts.REAL), names)
        self.assertLessEqual(set(facts.APART), {name.split(".")[0] for name in names})
        with mock.patch.dict(os.environ, {"CLAWBAN_GUARD": "tree"}), contextlib.redirect_stderr(io.StringIO()) as told:
            kept = {f"{type(one).__name__}.{one._testMethodName}" for one in every(unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__]))}
        self.assertEqual(names - kept, {name for name in names if name.split(".")[0] in facts.APART} - set(facts.REAL))
        self.assertRegex(told.getvalue(), r"^tree: \d+ of \d+ tests; ")
        # Where they name a file of the tree, it is a script: a test that reads anything else belongs in REAL.
        source = pathlib.Path(__file__).read_text()
        for node in ast.parse(source).body:
            if isinstance(node, ast.ClassDef) and node.name in facts.APART:
                for one in node.body:
                    if isinstance(one, ast.FunctionDef) and f"{node.name}.{one.name}" not in facts.REAL:
                        text = ast.get_source_segment(source, one)
                        self.assertEqual([m for m in re.findall(r"facts\.ROOT\s*/\s*f?\"([^\"]*)", text) if not any(facts.lies_in(m, place) for place in facts.GUARD_READS)], [], one.name)
                        self.assertNotIn("ROOT.parent", text, one.name)
                        self.assertNotRegex(text, r"facts\.(files|packages|not_on_27)\(\)", one.name)

    def test_the_steps_that_build_parts_of_shell_run_for_exactly_the_native_files_they_build_from(self):
        def follow(files):
            seen, todo = set(), sorted(files)
            while todo:
                at = todo.pop()
                if at in seen:
                    continue
                seen.add(at)
                self.assertTrue((facts.ROOT / at).is_file(), at)
                for name in re.findall(r'#(?:include|import) "([^"]+)"', (facts.ROOT / at).read_text()):
                    todo.append(os.path.normpath(os.path.join(os.path.dirname(at), name)))
            return seen
        braces = lambda text: re.sub(r"(\S*)\{([^}]*)\}(\S*)", lambda m: " ".join(f"{m[1]}{one}{m[3]}" for one in m[2].split(",")), text)
        built = {}
        for step in "bar", "drain", "frame", "drop":
            script = (facts.ROOT / f"scripts/{step}_test.sh").read_text()
            command, rest = script.split("\nclang ", 1)[1].split("<<'END'", 1)
            # What the program by itself, written into the script, includes, from shell/native (-I).
            own = [f"shell/native/{name}" for name in re.findall(r'#(?:include|import) "([^"/]+)"', rest.split("\nEND\n")[0])]
            built[step] = follow({*re.findall(r"shell/native/\w+\.[mh]", braces(command.replace("\\\n", " "))), *own})
        script = (facts.ROOT / "scripts/drive/box_tests.sh").read_text()
        self.assertEqual(re.search(r'(?m)^all="(.*)"$', script)[1].split(), list(facts.BOX))
        cases = re.findall(r"(?m)^ +([a-z |]+)\) (build .*?) ;;$", script.split("\nmade() {")[1].split("\n}\n")[0])
        self.assertEqual(sorted(one for names, _ in cases for one in names.split(" | ")), sorted(facts.BOX))
        files = {f for names, line in cases for one in names.split(" | ") for f in re.findall(r"[\w/.]+\.[mh]\b", braces(line.replace("$1", one)).replace("$native", "shell/native").replace('"', ""))}
        built["box"] = follow(files)
        self.assertGreater(len(built["box"]), 30)
        for step, files in built.items():
            with self.subTest(step=step):
                self.assertEqual(sorted(f for f in files if not any(facts.lies_in(f, one) for one in facts.OWN[step])), [])
                self.assertEqual(sorted(f for f in facts.OWN[step] if f.startswith("shell/") and f not in files), [])

    def test_a_release_runs_all_but_the_tests_the_sanitizers_the_iphones_scripts_and_the_slow_steps_which_have_a_run_of_their_own(self):
        self.assertEqual(set(facts.SLOW) | set(facts.FOR_A_RELEASE), set(facts.MOVED))
        self.assertFalse(set(facts.SLOW) & set(facts.FOR_A_RELEASE))
        said = {}
        for how in ("--all", "--release", "--slow"):
            with mock.patch.object(facts, "not_on_27", list), contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(facts.chosen(how), [])
            said[how] = out.getvalue().splitlines()
        self.assertEqual({line.split()[1] for line in said["--all"]}, set(facts.ABOUT) | set(facts.PROGRAMS) | {"check", "lint", "asan", "ubsan", "test"})
        # What guards updating and coming back after a crash holds up a beta.
        self.assertEqual(sorted(line.split()[1] for line in said["--release"] if line.startswith("run ")), sorted({"build", "check", "lint", *facts.FOR_A_RELEASE}))
        self.assertEqual(sorted(line.split(":")[0][5:] for line in said["--release"] if line.startswith("left ")), sorted({"asan", "link", "phone", "test", "ubsan", *facts.SLOW}))
        self.assertFalse([line for line in said["--release"] if line.startswith("after")])
        # The run of the slow steps has them alone, after their programs are built, and not the app's.
        self.assertEqual(sorted(line.split()[1] for line in said["--slow"] if line.startswith("run ")), sorted(facts.SLOW))
        self.assertEqual([line for line in said["--slow"] if line.startswith("after ")], ["after " + " ".join(facts.SLOW)])
        self.assertIn("left build: the release check runs it", said["--slow"])
        self.assertEqual({line.split()[1] for line in said["--release"] + said["--slow"] if line.startswith("run ")} | {"test", "asan", "ubsan", "phone", "link"},
                         {line.split()[1] for line in said["--all"]})
        # These have no choice in check.sh, so a release has them too.
        script = (facts.ROOT / "scripts/check.sh").read_text()
        self.assertEqual(re.findall(r"(?m)^always (\w+) ", script), ["deps", "map", "guard"])
        # Each of them is started by `some`, which keeps it for after the build.
        for step in facts.MOVED:
            self.assertRegex(script, rf"(?m)^(some {step} |.*\bsome \$name .*\b{step}\b|for name in .*\b{step}\b)")

    def test_the_daily_run_has_the_sanitizers_alone_of_all_packages_whatever_changed(self):
        with mock.patch.multiple(facts, not_on_27=list, changed=lambda _base: self.fail("it asked what changed")), contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(facts.chosen("--sanitizers"), [])
        self.assertEqual(out.getvalue().splitlines(), ["run asan", "run ubsan", "left all but the sanitizers: the daily run on main runs only them, of all packages"])

    def test_main_keeps_its_database_with_check_lint_the_build_and_all_tests_and_nothing_else_whatever_changed(self):
        with mock.patch.multiple(facts, not_on_27=list, changed=lambda _base: self.fail("it asked what changed")), contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(facts.chosen("--keep"), [])
        said = out.getvalue().splitlines()
        self.assertEqual(sorted(line for line in said if line.startswith("run ")), ["run build", "run check", "run lint", "run test"])
        self.assertEqual({line.split(":")[0][5:] for line in said if line.startswith("left ")} | {"build", "check", "lint", "test"}, set(facts.choose(None, facts.packages())[0]))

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
            for name in (".github/workflows", "scripts", "docs/deep", "another"):
                (root.parent / name).mkdir(parents=True)
                put(f"../{name}/it", "a")
            git("init", "-q", "-b", "main", "..")
            git("add", "..")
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
            with mock.patch.object(facts, "ROOT", root), contextlib.redirect_stdout(io.StringIO()) as said:
                for base in ("main", "ours", "nowhere"):
                    facts.concerns("--base", base)
                git("stash", "-qu")
                facts.concerns("--base", "ours")
                put("../another/it", "b")
                facts.concerns("--base", "ours")
                git("checkout", "-q", "../another/it")
                git("stash", "pop", "-q")
            self.assertEqual(said.getvalue().split(), ["yes", "yes", "yes", "no", "no"])
            for name in (".github/workflows", "scripts", "docs/deep", "another"):
                put(f"../{name}/it", "b")
            with mock.patch.object(facts, "ROOT", root):
                self.assertEqual(facts.changed("main"), ["../.github/workflows/it", "../scripts/it", "edited", "gone", "here", "moved", "new"])
                self.assertIsNone(facts.changed("nowhere"))
                version("2")
                self.assertIsNone(facts.changed("main"))
                # Of a PR's head: what it committed since it left main, and nothing of the checkout, neither its Blood.
                self.assertEqual(facts.changed("main", "ours"), ["gone", "here", "moved"])
                self.assertEqual(facts.reached("main", ["ours", "main"]), ["gone", "here", "moved"])
                self.assertIsNone(facts.reached("main", ["ours", "nowhere"]))

    def test_a_pr_alone_and_a_check_of_only_what_prs_taken_out_reach(self):
        mine = ["a/x.blood"]
        def changed(_base, head=None):
            return mine if head == "abc" else self.fail(f"asked what changed of {head}")
        def chosen(*args, env=None, files=mine):
            with mock.patch.dict(os.environ, env or {}), contextlib.redirect_stdout(io.StringIO()) as out:
                with mock.patch.multiple(facts, packages=lambda: self.HAVE, changed=changed, reached=lambda _base, heads: files if heads == ["abc", "def"] else self.fail(heads), not_on_27=list):
                    self.assertEqual(facts.chosen(*args), [])
            return out.getvalue().splitlines()
        with mock.patch.dict(os.environ, {"CLAWBAN_CHECK_REACH": ""}):
            with mock.patch.multiple(facts, packages=lambda: self.HAVE, changed=lambda _base, head=None: mine, not_on_27=list), contextlib.redirect_stdout(io.StringIO()) as out:
                facts.chosen("--base", "main")
        plain = out.getvalue().splitlines()
        self.assertEqual(chosen("--base", "main", "--of", "abc"), plain)
        reach = chosen("--base", "main", env={"CLAWBAN_CHECK_REACH": "abc def"})
        self.assertEqual(reach[0], "note only what abc, def reach runs: they were taken out of a bundle in which all else passed")
        self.assertEqual(reach[1:], plain)
        self.assertIn("note everything runs: what changed against main can't be told", chosen("--base", "main", env={"CLAWBAN_CHECK_REACH": "abc def"}, files=None))

    def test_the_real_packages_are_all_read(self):
        have = facts.packages()
        self.assertTrue(have["shell"][1] and not have["base"][1])
        self.assertLessEqual({"engine", "store"}, set(have["engine.rounds"][2]))
        self.assertIn("mcp", have["mcp.server"][2])
        self.assertIn("hands", have["mac"][3])

    def test_what_a_test_reads_outside_its_package_is_known(self):
        have, found = facts.packages(), set()
        for f in facts.files():
            if f.endswith(".blood") and not f.endswith("package.blood") and (name := facts.owner(f, have)):
                found |= {(name, at) for at in unread_in((facts.ROOT / f).read_text(), facts.ROOT) if facts.owner(at, have) != name}
        unknown = {(name, at) for name, at in found if not any(facts.lies_in(at, one) and name in names for one, names in facts.READS.items())}
        self.assertEqual(unknown, set(), "facts.READS doesn't have them")
        self.assertEqual({name for name, _ in found}, set().union(*facts.READS.values()))
        self.assertEqual([one for one in facts.READS if not any(facts.lies_in(at, one) for _, at in found)], [])
        # No test reads TEXT: then a change there runs no test (whole_why), and the Blood code that names it is found above.
        self.assertEqual([one for one in facts.READS if any(facts.lies_in(one, text) for text in facts.TEXT)], [])

    def test_a_path_is_seen_wherever_it_stands(self):
        with tempfile.TemporaryDirectory() as at:
            root = pathlib.Path(at) / "blood"
            for one in ("docs/a.md", "pack/info.sh", "scripts/drive/cases/one.txt", "PLAN.md", "base/own.txt", "../docs/deep/a.sql"):
                (root / one).parent.mkdir(parents=True, exist_ok=True); (root / one).write_text("")
            for text, sees in {'Fs.read_text("docs/a.md")?': {"docs/a.md"}, 'let it = "pack/info.sh"': {"pack/info.sh"}, '["PLAN.md", "../docs/deep/a.sql"]': {"PLAN.md", "../docs/deep/a.sql"},
                               'let it = "scripts/drive/cases/$name.txt"': {"scripts/drive/cases/"}, 'let it = "scripts/drive/cases/o${n}e.txt"': {"scripts/drive/cases/"},
                               '"docs" "../" ".." "../gone.txt" "docs/gone.md" "/docs/a.md" "base/own.txt"': set()}.items():
                self.assertEqual(unread_in(text, root), sees, text)


class Phone(unittest.TestCase):
    def test_the_iphones_own_things_build_it_on_a_pull_request_and_all_it_is_made_of_uploads_it_from_main(self):
        have, top = facts.packages(), facts.ROOT.parent
        folders = {name: f"blood/{have[name][0]}/" for name in have}
        ours = facts.used_by("ios", have=have)
        self.assertTrue({"ios", "base", "kit"} <= ours, ours)
        beside = ["blood/link/Package.swift", "blood/pack/toolchain.sh", "blood/package.lock", "blood/shell/native/ahead.h", "blood/workspace.blood"]
        text = (top / ".github/workflows/ios.yml").read_text()
        paths = re.findall(r"(?m)^      - '(.*)'$", re.search(r"(?m)^  pull_request:\n    paths:\n((?:      .*\n)+)", text)[1])
        workflow = [".github/workflows/ios.yml", "scripts/app-store.sh", "scripts/ci-ios-plan.sh", "scripts/testflight.sh"]
        # A pull request archives it for the iPhone's own things only. Below, each of them is in the plan's list for main, with all packages.
        self.assertEqual(sorted(paths[:-1]), sorted([*beside, *workflow, "blood/link/Sources/ClawbanLink/**", f"{folders['ios']}**"]))
        # GitHub goes by the last one that fits, so this has to come after what it takes from.
        self.assertEqual(paths[-1], "!blood/**/*_tests.blood")
        with tempfile.TemporaryDirectory() as folder:
            git = lambda *args: subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@example.com", "-c", "commit.gpgsign=false", *args], cwd=folder, check=True, capture_output=True,
                                              env={**os.environ, "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z"})  # At most one upload a day.
            git("init", "-q", "-b", "main")
            script = pathlib.Path(folder, "scripts/ci-ios-plan.sh")
            script.parent.mkdir()
            script.write_bytes((top / "scripts/ci-ios-plan.sh").read_bytes())

            def plan(*files, message="a"):
                git("add", "-A")
                git("commit", "-q", "--allow-empty", "-m", "before")
                git("tag", "-f", "ios-build-1")
                for f in files:
                    pathlib.Path(folder, f).parent.mkdir(parents=True, exist_ok=True)
                    pathlib.Path(folder, f).write_text(f"{time.monotonic_ns()}")
                git("add", "-A")
                git("commit", "-q", "-m", message)
                return subprocess.run(["bash", script], check=True, capture_output=True, text=True).stdout.strip()

            for one in [*beside, "blood/link/Sources/ClawbanLink/Wire.swift", "blood/ios/app/PhoneView.m", "blood/ios/app/project.yml", *(f"{folders[name]}x.blood" for name in ours)]:
                self.assertEqual(plan(one), "testflight", one)
            others = [f"{folders[name]}x.blood" for name in have if name not in ours]
            self.assertGreater(len(others), 10)
            self.assertEqual(plan(*others, "blood/ios/x_tests.blood", "blood/ios/app/PhoneTests.swift", "blood/docs/a.md", "blood/link/Sources/GateCore/Gate.swift", "blood/link/relay/relay.py", "blood/pack/switch", "project.yml", "docs/ios.md",
                                  "scripts/app-store.sh", "scripts/testflight.sh", ".github/workflows/ios.yml"), "none")
            self.assertEqual(plan("blood/ios/x.blood", message="a [skip testflight]"), "none")


class NotOn27(unittest.TestCase):
    def test_the_list_names_only_what_there_is(self):
        have, named = facts.packages(), facts.not_on_27()
        of = {"test": lambda name: any(f'test "{name.split(".", 1)[1]}"' in (facts.ROOT / f).read_text() for f in facts.files() if f.endswith("_tests.blood") and facts.owner(f, have) == name.split(".", 1)[0]),
              "box": lambda name: f'@"{name}"' in (facts.ROOT / "scripts/drive/picture_tests.m").read_text()}
        self.assertEqual([one for one in named if not of[one[0]](one[1])], [])
        self.assertEqual(named, list(dict.fromkeys(named)))

    def test_it_is_named_each_time_and_left_out_only_there(self):
        texts = {"a/a_tests.blood": 'test "one" {}\ntest "two" {}\n', "a/b_tests.blood": 'test "four" {}\n', "b/b_tests.blood": 'test "three" {}\n', "a/a.blood": ""}
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            for f, text in texts.items():
                (root / f).parent.mkdir(exist_ok=True)
                (root / f).write_text(text)
            listed = "query\na.one (depth 0, Direct) native\na.two (depth 0, Direct) native\nok listed=2\n"
            for there, args, asks, left in (
                (False, ("test",), [], False),
                (False, ("asan", "a"), ["--asan", "--all-reaching", "a/a_tests.blood", "a/b_tests.blood"], False),
                (True, ("test",), ["--all-reaching", "a.one", "a/b_tests.blood", "b/b_tests.blood"], True),
                (True, ("ubsan", "a"), ["--ubsan", "--all-reaching", "a.one", "a/b_tests.blood"], True),
                (True, ("test", "b"), ["--all-reaching", "b/b_tests.blood"], False),
            ):
                with self.subTest(there=there, args=args), contextlib.redirect_stdout(io.StringIO()) as said:
                    with mock.patch.multiple(facts, ROOT=root, files=lambda: sorted(texts), packages=lambda: {"a": ("a",), "b": ("b",)}, not_on_27=lambda: [("test", "a.two"), ("box", "x")], is_27=lambda there=there: there), \
                            mock.patch.object(facts.subprocess, "run", return_value=mock.Mock(stdout=listed)), mock.patch.object(facts.os, "chdir"), mock.patch.object(facts.os, "execvp") as became:
                        facts.tests(*args)
                        self.assertEqual(became.call_args[0], ("blood", ["blood", "--db", f"build/db/{args[0]}", "test", *asks]))
                        self.assertEqual("left  a.two: not run on macOS 27" in said.getvalue(), left)
                        facts.chosen("--all")
                        self.assertIn("left test: not run on macOS 27: a.two\n" if there else "note test: not run on macOS 27, but here: a.two\n", said.getvalue())
                        facts.left_out("box")
                        self.assertEqual(said.getvalue().endswith("\nx\n"), there)


class Colours(unittest.TestCase):
    def test_no_package_thins_a_finished_colour(self):
        table = "| `a` | none | no |\n"
        for file, text, found in (("a/b.blood", "x.scale_alpha(0.3)", True), ("a/b.blood", "t.laid(x, 0.3)", False), ("scripts/c.blood", "x.scale_alpha(0.3)", False)):
            with self.subTest(file=file, text=text), tempfile.TemporaryDirectory() as folder:
                root = pathlib.Path(folder)
                (root / file).parent.mkdir()
                (root / file).write_text(text)
                (root / "AGENTS.md").write_text(table)
                with mock.patch.multiple(facts, ROOT=root, files=lambda file=file: [file]):
                    self.assertEqual(facts.deps(), [f"{file}: draw see-through colours with Theme.laid, not scale_alpha"] if found else [])


class Map(unittest.TestCase):
    def problems(self, says, *closing, more=()):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder) / "blood"
            for name, text in (
                ("docs/test-map/made-up.md", f"| `a/src/a.rs` `it_works` | {says} |\n"),
                *more,
            ):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text)
            with mock.patch.multiple(facts, ROOT=root, STEPS={"6", "11", "12"}), contextlib.redirect_stdout(io.StringIO()):
                return facts.test_map(*closing)

    def test_no_test_says_that_words_are_absent_that_it_could_never_hear(self):
        # Blood's `speak` has a `?` for each byte of "…" and the like, so such words are looked for with `hands.spoken`.
        absent = re.compile(r"!\s*(?:\w+\.)*(?:says|all_says|spoken|said|heard)(?:\(\))?\.contains\((\"[^\"]*\"|\w+)\)")
        def deaf(line):
            return any(not (m[1] if m[1][0] == '"' else line).isascii() for m in absent.finditer(line))
        self.assertTrue(deaf('    assert !r.says().contains("Open…")') and deaf('    for w in ["Open…"] { assert !says.contains(w) }'))
        self.assertFalse(deaf('    assert !r.says().contains(hands.spoken("Open…")) && said.contains("Open…") && !said.contains("Open")'))
        found = [f"{f}: {line.strip()}" for f in facts.files() if f.endswith("_tests.blood") for line in open(facts.ROOT / f, encoding="utf-8") if deaf(line)]
        self.assertEqual(found, [])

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

    def test_what_a_row_names_of_ours_has_to_be_there(self):
        there = ("a_tests.blood", 'test "it works" {}\n'), ("scripts/drive/cases/a.txt", "")
        for says, more, wants in (
            ("not covered: why", (), None),
            ('`a_tests.blood` "it works"', there, None),
            ('`a_tests.blood` "it works"', (), 'no test "it works" in a_tests.blood'),
            ('`a_tests.blood` "it works", "another"', there, 'no test "another" in a_tests.blood'),
            ("`scripts/drive/cases/a.txt`", there, None),
            ("`scripts/drive/cases/a.txt`", (), "no case scripts/drive/cases/a.txt"),
            ("later: why", (), "no reason and no later step"),
        ):
            with self.subTest(says=says, there=bool(more)):
                found = self.problems(says, more=more)
                self.assertEqual(len(found), 1 if wants else 0, found)
                self.assertIn(wants or "", "".join(found))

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


def load_tests(loader, tests, pattern):
    """With CLAWBAN_GUARD=tree, as check.sh's `tree` asks: all but APART, whose tests read only scripts, and of those REAL all the same."""
    if os.environ.get("CLAWBAN_GUARD") != "tree":
        return tests
    every = lambda suite: [one for part in suite for one in (every(part) if isinstance(part, unittest.TestSuite) else [part])]
    kept = [one for one in every(tests) if type(one).__name__ not in facts.APART or f"{type(one).__name__}.{one._testMethodName}" in facts.REAL]
    print(f"tree: {len(kept)} of {len(every(tests))} tests; those of {', '.join(facts.APART)} read only scripts, which didn't change", file=sys.stderr)
    return unittest.TestSuite(kept)


def code(result):
    """What these tests end with: 75 when nothing was wrong but that programs took longer than their time limit, maybe as the Mac is busy."""
    late = lambda told: told.count("Traceback (most recent call last)") == 1 and re.match(r"subprocess\.TimeoutExpired: .* timed out after ", told.rstrip().splitlines()[-1])
    if result.wasSuccessful():
        return 0
    return 75 if result.errors and not result.failures and not result.unexpectedSuccesses and all(late(told) for _, told in result.errors) else 1


class Again(unittest.TestCase):
    """The part of check.sh that reads the results, with made-up steps and a Mac that is free after a moment."""
    TIMED = "  rerun: blood test 'a.b (timed)'"
    ANOTHER = "  rerun: blood test 'a.c'"

    def results(self, *steps, alone=0, free=3, args=""):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index("# Whether a busy Mac may be why"):script.index("# These run in every check, unless")] + script[script.index("# What gets another run"):script.index("# These start real programs")]
        with tempfile.TemporaryDirectory() as folder:
            at = pathlib.Path(folder)
            (at / "scripts").mkdir()
            program(at / "scripts/facts.py", f'#!/bin/bash\n[ "$1" != ticks ] || {{ echo 0 0 0 0; exit; }}\n[ "$1" != quiet ] || if [ "$3" = --anyway ]; then [ "$2" -le 30 ] && shift 3 && exec "$@"; else [ "$2" -gt 1000 ] && shift 2 && exec "$@"; fi\nn=$(($(cat turns 2>/dev/null || echo 0) + 1)); echo $n >turns; [ $n -ge {free} ] || {{ echo "a measurement is running"; exit 1; }}\n')
            program(at / "scripts/drive/box_tests.sh", f"#!/bin/bash\necho \"box${{*:+ $*}}, after $(cat turns) looks\"\n[ {alone} != 75 ] || printf 'recess:\\nlate it goes down by 2 points: this Mac was too busy to look\\nbox:\\nFAIL a picture took longer than 2 s\\n'\nexit {alone}\n")
            program(at / "scripts/grouped.py", f'#!/bin/bash\n[ {alone} != 0 ] || sed -n "s/^once  /failed once, right alone: /p" "$2"; echo "$*, after $(cat turns) looks"; exit {alone}\n')
            begins = f"set -- {args}\nlogs=. names=() pids=()\nshows() {{ cat \"$1\"; }}\nsleep() {{ SECONDS=$((SECONDS + ${{1%.*}})); }}\nown() {{ (\"$@\"); }}\nhands() {{ echo hands, after $(cat turns) looks; return {alone}; }}\nguard() {{ echo guard, after $(cat turns) looks; return {alone}; }}\ntests() {{ echo tests $1, after $(cat turns) looks; return {alone}; }}\n"
            for name, code, lines in steps:
                (at / f"{name}.log").write_text("\n".join(lines) + "\n")
                begins += f"(exit {code}) & names+=({name}) pids+=($!)\n"
            done = subprocess.run(["/bin/bash", "-c", "set -uo pipefail\n" + begins + part + "exit $failed"], cwd=at, capture_output=True, text=True, timeout=180)
            self.assertEqual(done.stderr, "")
            self.turns = int((at / "turns").read_text()) if (at / "turns").exists() else 0
            return done.returncode, [line for line in done.stdout.splitlines() if "after 3 looks" in line and "FAIL" not in line or ", alone" in line or line.startswith(("late  box, not seen", "failed once"))]

    def test_what_was_only_late_runs_again_once_the_mac_is_free_and_that_counts(self):
        late = ("asan", 1, [self.ANOTHER, "listed=0 failed=10 skipped=0 refused=0"])
        for step, says in ((late, "ok    asan, alone: --again ./asan.log asan, after 3 looks"), (("test", 75, ["late  a.b"]), "ok    test, alone: --again ./test.log test, after 3 looks"),
                           (("hands", 75, ["FAIL  that took longer than 5 s"]), "ok    hands, alone: hands, after 3 looks"),
                           (("guard", 75, ["subprocess.TimeoutExpired: that timed out after 10 seconds"]), "ok    guard, alone: guard, after 3 looks"),
                           (("box", 75, ["FAIL a picture took longer than 2 s"]), "ok    box, alone: box, after 3 looks"),
                           # Of box, only the programs that were late.
                           (("box", 75, ["recess:", "late it goes down by 2 points: this Mac was too busy to look", "to run again: recess seam"]), "ok    box, alone: box recess seam, after 3 looks")):
            with self.subTest(step=step[0]):
                self.assertEqual(self.results(step), (0, [says]))
                code, said = self.results(step, alone=1)
                self.assertEqual((code, said[0]), (1, f"FAIL  {step[0]}, alone"))

    def test_a_box_that_is_late_again_passes_in_a_prs_check_naming_what_it_couldnt_see_and_fails_elsewhere(self):
        box = ("box", 75, ["late it goes down by 2 points: this Mac was too busy to look"])
        for args in ("", "--base main"):
            with self.subTest(args=args):
                self.assertEqual(self.results(box, alone=75, args=args), (0, ["late  box, not seen: it goes down by 2 points; a picture took longer than 2 s, as this Mac was too busy to look, also alone"]))
        for args in ("--slow", "--all"):
            with self.subTest(args=args):
                code, said = self.results(box, alone=75, args=args)
                self.assertEqual((code, said[0]), (1, "FAIL  box, alone"))
        # Only box: another step late again is red in a PR's check too, and so is a box that saw something wrong.
        for step, alone in ((("hands", 75, ["FAIL  that took longer than 5 s"]), 75), (box, 1)):
            code, said = self.results(step, alone=alone)
            self.assertEqual((code, said[0]), (1, f"FAIL  {step[0]}, alone"))

    def test_in_a_prs_check_box_waits_30_s_at_most_for_a_free_mac_and_then_runs_all_the_same_and_elsewhere_as_long_as_before(self):
        box = ("box", 75, ["recess:", "late it goes down by 2 points: this Mac was too busy to look", "to run again: recess"])
        started = time.monotonic()
        self.assertEqual(self.results(box, free=10**9), (0, ["ok    box, alone: box recess, after " + str(self.turns) + " looks"]))
        self.assertLess(time.monotonic() - started, 90)
        # Elsewhere box waits as long as anything: here the stand-in's Mac is free after 3 looks.
        self.assertEqual(self.results(box, args="--all"), (0, ["ok    box, alone: box recess, after 3 looks"]))

    def test_in_a_prs_check_a_test_or_guard_that_failed_in_any_way_runs_again_alone_and_right_alone_it_is_green_and_named(self):
        guard = ("guard", 1, ["FAIL: test_one (__main__.A.test_one)", "AssertionError: 1 != 2", "ERROR: test_two (__main__.A.test_two)", "FAIL: test_one (__main__.A.test_one)"])
        test = ("test", 75, ["FAIL  a.c: Failed", "once  a.c"])
        self.assertEqual(self.results(guard), (0, ["ok    guard, alone: guard, after 3 looks", "failed once, right alone: guard (test_one, test_two)"]))
        self.assertEqual(self.results(test), (0, ["ok    test, alone: --again ./test.log test, after 3 looks", "failed once, right alone: a.c"]))
        # Late, it passes as before, without that line.
        self.assertEqual(self.results(("guard", 75, ["subprocess.TimeoutExpired: that timed out after 10 seconds"])), (0, ["ok    guard, alone: guard, after 3 looks"]))
        # A real fault fails twice: red.
        for step in guard, test:
            with self.subTest(step=step[0]):
                code, said = self.results(step, alone=1)
                self.assertEqual((code, said[0], any(line.startswith("failed once") for line in said)), (1, f"FAIL  {step[0]}, alone", False))

    def test_what_failed_in_another_way_too_is_red_at_once(self):
        for step in (("asan", 1, [self.TIMED, "listed=0 failed=11 skipped=0 refused=0"]), ("ubsan", 1, ["  crash cases=1: signal 11: ", self.TIMED, "listed=0 failed=1 skipped=0 refused=0"]), ("asan", 1, [self.TIMED, "listed=0 failed=1 skipped=0 refused=1"]), ("test", 1, [self.TIMED]),
                     ("hands", 1, ["FAIL  that took longer than 5 s", "FAIL  the box"]), ("box", 1, ["FAIL a picture took longer than 2 s", "FAIL a letter"]), ("map", 75, [])):
            with self.subTest(step=step):
                self.assertEqual(self.results(step), (1, []))
        # Elsewhere than in a PR's check, a guard that failed otherwise than late.
        self.assertEqual(self.results(("guard", 1, ["subprocess.TimeoutExpired: that timed out after 10 seconds", "AssertionError: 1 != 2"]), args="--all"), (1, []))
        # What a sanitizer finds says nothing about how busy the Mac is.
        for found in "AddressSanitizer: heap-buffer-overflow", "UndefinedBehaviorSanitizer: undefined-behavior":
            self.assertEqual(self.results(("asan", 1, [f"SUMMARY: {found}", self.TIMED, "listed=0 failed=1 skipped=0 refused=0"])), (1, []))
        # Beside one that was only late, too: that one still gets its run.
        code, said = self.results(("map", 1, []), ("hands", 75, []))
        self.assertEqual((code, len(said)), (1, 1))

    def test_these_tests_end_with_75_only_when_nothing_was_wrong_but_a_time_limit(self):
        late, wrong, broken = "subprocess.run(['sleep', '9'], timeout=0.01)", "self.fail('no')", "{}['no']"
        both = f"\n   try: {wrong}\n   finally: {late}"
        for tests, wants in ([], 0), (["pass"], 0), ([late], 75), ([late, "pass", late], 75), ([f"\n   with self.subTest(): {late}"], 75), ([wrong], 1), ([broken], 1), ([late, wrong], 1), ([late, broken], 1), ([both], 1):
            with self.subTest(tests=tests):
                here = {"subprocess": subprocess}
                exec("\n".join(["import unittest", "class Made(unittest.TestCase):", "  def test_nothing(self): pass", *(f"  def test_{n}(self): {does}" for n, does in enumerate(tests))]), here)
                result = unittest.TestResult()
                unittest.defaultTestLoader.loadTestsFromTestCase(here["Made"]).run(result)
                self.assertEqual(code(result), wants)

    def test_the_settings_that_the_box_keeps_are_this_runs_own(self):
        script = (facts.ROOT / "scripts/drive/box_tests.sh").read_text()
        self.assertRegex(script, r'(?m)^place="dev\.clawban\.blood\.place-tests\.\$\$"$')
        self.assertEqual(re.findall(r"place-tests(?!\.\$\$)", script), [])

    def test_told_to_stop_it_ends_its_steps_and_all_that_these_started_and_nothing_else(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        long = f"sleep 9{os.getpid()}"
        # A step that doesn't hear it, one with a grandchild, and one whose child has a group of its own.
        steps = f"""for one in "trap '' TERM INT; {long}; :" "({long}; :) | cat" "set -m; {long} & wait"; do /bin/bash -c "$one" & done\n"""
        part = script[script.index("# Told to stop"):script.index("if ! why=")] + steps
        beside = subprocess.Popen(long.split())
        self.addCleanup(beside.wait)
        self.addCleanup(subprocess.run, ["pkill", "-9", "-f", long])
        # Not in a `subTest`: what one that came late leaves behind would be a wrong answer in the next.
        for what, told, code, wants in ("wait", signal.SIGINT, 130, 1), ("wait", signal.SIGTERM, 143, 1), ("exit 3", None, 3, 4):
            # In the background, where the tests run, INT isn't heard by itself.
            check = subprocess.Popen(["/bin/bash", "-c", part + what], stderr=subprocess.DEVNULL, preexec_fn=lambda: signal.signal(signal.SIGINT, signal.SIG_DFL))
            time.sleep(1)
            if told:
                check.send_signal(told)
            self.assertIn(check.wait(60), (code, 128 - code), what)
            left = subprocess.run(["pgrep", "-f", f"^{long}$"], capture_output=True, text=True).stdout.split()
            self.assertEqual(len(left), wants, (what, told))

    def test_the_check_says_how_busy_the_mac_is_when_it_begins_and_ends(self):
        script = (facts.ROOT / "scripts/check.sh").read_text().splitlines()
        self.assertEqual((script.count("load"), script.index("load") < script.index("logs=build/check"), script[-3]), (2, True, "load"))
        said = subprocess.run(["/bin/bash", "-c", "\n".join(line for line in script if line.startswith(("load() ", "ours() ", "busy() ", "others() ", "pace() "))) + "\nload"], capture_output=True, text=True, cwd=facts.ROOT).stdout
        self.assertRegex(said, r"^      load \d+[.,]\d+ \d+[.,]\d+ \d+[.,]\d+, \d+ cores \d+% busy; \d+ blood, \d+ clawban, \d+ of our tests\n"
                               r"      (no clawban that this check didn't start|\d+ clawban that this check didn't start: the oldest for [^,]+, \d+ s of processor time in all, \d+\.\d cores now)"
                               r"; all that this check didn't start: \d+\.\d of \d+ cores \(\d+%\)\n"
                               r"      pace: one core \d+\.\d\d s \(\d+\.\d\d s of processor\), all \d+ at once \d+\.\d\d s at the median and \d+\.\d\d s the slowest; "
                               r"a write with fsync \d+\.\d ms \(\d+\.\d at most\); nice -?\d+, (not )?in the background; memory pressure \d+, swap \d+\.\d GB\n$")
        self.assertNotIn("/", said)

    def test_the_pace_line_says_whether_the_check_is_niced_or_in_the_background_and_leaves_nothing(self):
        with tempfile.TemporaryDirectory() as folder:
            # Whatever this check runs with itself: a guard that is niced, or in the background, still passes.
            mine = os.getpriority(os.PRIO_PROCESS, 0)
            for before, wants in (([], f"; nice {mine}, "), (["nice", "-n", "7"], f"; nice {min(mine + 7, 20)}, "), (["taskpolicy", "-b"], ", in the background;")):
                with self.subTest(before=before):
                    said = subprocess.run([*before, sys.executable, str(facts.ROOT / "scripts/facts.py"), "pace", folder, "4"], check=True, capture_output=True, text=True).stdout
                    self.assertIn(wants, said)
                    self.assertIn("all 4 at once", said)
            self.assertEqual(os.listdir(folder), [])

    def test_of_the_clawban_programs_that_the_check_didnt_start_it_says_how_many_how_old_and_what_they_cost_and_nothing_else(self):
        listed = "\n".join([
            "  100     1 02-03:00:00  10:00.60   1.5 /Applications/Made Up.app/Contents/MacOS/Clawban",
            "  101     1    05:00     0:30.00  20.0 /somewhere/else/clawban-mcp",
            "  200     1    01:00     0:01.00  99.0 /usr/bin/another",
            "  300     1    00:10     0:02.00  50.0 /bin/bash",
            "  301   300    00:09     0:03.00  50.0 /a/check/build/clawban-mcp-server",
            "  302   301    00:08     0:04.00  50.0 /a/check/build/Clawban"])
        # Not ours: 1.5 + 20 + 99 of a hundred.
        for me, wants in (("300", "      2 clawban that this check didn't start: the oldest for 2 d 3 h, 631 s of processor time in all, 0.2 cores now; all that this check didn't start: 1.2 of 4 cores (30%)\n"),
                          ("1", "      no clawban that this check didn't start; all that this check didn't start: 0.0 of 4 cores (0%)\n")):
            with self.subTest(me=me), contextlib.redirect_stdout(io.StringIO()) as said:
                self.assertEqual(facts.others(me, listed, 4), [])
            self.assertEqual(said.getvalue(), wants)
            self.assertNotIn("/", said.getvalue())
        self.assertEqual([facts.seconds_of(one) for one in ("0:30.00", "10:00.50", "01:02:03", "2-00:00:01")], [30, 600.5, 3723, 172801])

    def test_the_times_say_per_step_how_long_it_took_its_processor_time_and_how_busy_the_mac_was_and_niced(self):
        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()) as said:
            at = pathlib.Path(folder)
            # Over 10 s, 4 cores: 1000 ticks each, 4000 in all. During `test`, 3000 were busy, 2000 of them niced.
            (at / "test.time").write_text("60 70 20.5 4.5 100 100 100 100 600 600 1100 2100\n")
            (at / "box.time").write_text(f"65 75 1 1 {2**32 - 50} 0 0 0 950 0 3000 0\n")
            (at / "broken.time").write_text("60 70\n")
            # A part of a step: listed, and its processor time is counted with its step's.
            (at / "test.part.time").write_text("61 69 15 5 100 100 100 100 600 600 1100 2100\n")
            (at / "check.ticks").write_text("0 0 0 0\n3000 1000 4000 0 100\n")
            self.assertEqual(facts.times(folder, 4), [])
        self.assertEqual(said.getvalue().splitlines(), [
            "times, in minutes since the check began; the Mac has 4 cores",
            "time  test             1:00 to   1:10,    10 s, processor      25 s =  2.5 cores; meanwhile the Mac  3.0 cores busy,  2.0 of them niced",
            "time  test.part        1:01 to   1:09,     8 s, processor      20 s =  2.5 cores; meanwhile the Mac  3.0 cores busy,  2.0 of them niced",
            "time  box              1:05 to   1:15,    10 s, processor       2 s =  0.2 cores; meanwhile the Mac  1.0 cores busy,  0.0 of them niced",
            "time  all              100 s: the Mac 2.0 cores busy on average, 0.0 of them niced; our steps 0.3 cores (27 s), so 1.7 cores from elsewhere"])

    def test_mains_release_check_takes_an_offer_at_once_before_its_place_and_fails_nothing_for_it(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index('if [ "${1:-}" != --placed ]; then'):script.index("\nfi\nshift\n") + 4]
        for args, fails, wants in ((["--release"], "", ["kept adopt HEAD TREE --behind", "placed --release"]), (["--release"], "kept", ["kept adopt HEAD TREE --behind", "placed --release"]),
                                   (["--base", "origin/main"], "", ["placed --base origin/main"]), (["--keep"], "", ["placed --keep"])):
            with self.subTest(args=args, fails=fails), tempfile.TemporaryDirectory() as folder:
                (pathlib.Path(folder) / "scripts").mkdir()
                program(pathlib.Path(folder, "scripts/facts.py"), f'#!/bin/bash\n[ "$1" != placed ] || set -- placed "${{@:4}}"\necho "$*" >>said\n[ "$1" != "{fails or 'none'}" ] || {{ echo nothing done >&2; exit 1; }}\n')
                git = 'git() { case "$*" in "rev-parse HEAD") echo HEAD ;; "rev-parse HEAD^{tree}") echo TREE ;; esac; }\n'
                done = subprocess.run(["/bin/bash", "-c", "set -uo pipefail\n" + git + part, "check.sh", *args], cwd=folder, capture_output=True, text=True, timeout=60)
                self.assertEqual(pathlib.Path(folder, "said").read_text().splitlines(), wants, done.stdout + done.stderr)

    def test_guards_scripts_run_side_by_side_say_what_they_said_in_order_and_end_as_the_worst_of_them(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        guards = script[script.index("guards() {"):script.index("\n}\n", script.index("guards() {")) + 3]
        names = ("grouped_tests.py", "facts_tests.py", "workshop/facts_tests.py")
        # Each notes that it began; the first goes on only once the others have, so one after the other it ends with 9, and it is the last to end.
        # A run of tree tells them, as it told facts_tests.py before.
        first = 'for ((i = 0; i < 100; i++)); do [ "$(ls began.* 2>/dev/null | wc -l)" -lt 3 ] || break; sleep 0.05; done; [ $i -lt 100 ] || exit 9; sleep 0.2; '
        for codes, wants in (((0, 0, 0), 0), ((0, 75, 0), 75), ((75, 1, 0), 1), ((1, 75, 75), 1), ((75, 0, 75), 75), ((0, 0, 143), 143)):
            with self.subTest(codes=codes), tempfile.TemporaryDirectory() as folder:
                for n, (name, one) in enumerate(zip(names, codes)):
                    program(pathlib.Path(folder, "scripts", name), f"#!/bin/bash\ntouch began.{n}; {first if n == 0 else ''}echo \"{name} ${{CLAWBAN_GUARD:-}}\"; exit {one}\n")
                done = subprocess.run(["/bin/bash", "-c", f"set -uo pipefail\n{guards}CLAWBAN_GUARD=tree guards; echo $?"], cwd=folder, capture_output=True, text=True, timeout=60)
                self.assertEqual(done.stdout.splitlines(), [*(f"{name} tree" for name in names), str(wants)], done.stderr)
        # own() strips CLAWBAN_CHECK_REACH from child steps (so guard's tests don't inherit it) while keeping it in check.sh itself.
        own_line = next(line for line in script.splitlines() if line.startswith("own() "))
        done = subprocess.run(["/bin/bash", "-c", f"set -uo pipefail\n{own_line}\nexport CLAWBAN_CHECK_REACH=abc\nown bash -c 'echo child:${{CLAWBAN_CHECK_REACH:-}}'\necho parent:$CLAWBAN_CHECK_REACH\n"], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.stdout.splitlines(), ["child:", "parent:abc"], done.stderr)

    def test_a_timed_step_keeps_its_output_and_its_code_and_notes_when_it_ran_and_its_processor_time(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        timed = script[script.index("timed() {"):script.index("\n}\n", script.index("timed() {")) + 3]
        with tempfile.TemporaryDirectory() as folder:
            done = subprocess.run(["/bin/bash", "-c", f"logs={folder}\n{timed}\ntimed spin bash -c 'echo said; echo oops >&2; exit 3' >{folder}/spin.log 2>&1; echo $?"],
                                  capture_output=True, text=True, cwd=facts.ROOT, timeout=60)
            self.assertEqual((done.stdout, done.stderr, pathlib.Path(folder, "spin.log").read_text()), ("3\n", "", "said\noops\n"))
            noted = pathlib.Path(folder, "spin.time").read_text().split()
            self.assertEqual((len(noted), sorted(os.listdir(folder))), (12, ["spin.log", "spin.time"]))
            self.assertTrue(all(re.fullmatch(r"\d+(\.\d+)?", one) for one in noted), noted)

    def test_the_sanitizers_start_when_the_other_tests_are_done_however_those_ended(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index("tests() {"):script.index("some box ")]
        for runs, wants in ("check test asan ubsan", ["test begins", "test ends", "asan", "ubsan"]), ("check asan ubsan", ["asan", "ubsan"]):
            with self.subTest(runs), tempfile.TemporaryDirectory() as folder:
                at = pathlib.Path(folder, "scripts")
                at.mkdir()
                program(at / "grouped.py", "#!/bin/bash\necho test begins >>said; sleep 1; echo test ends >>said; exit 1\n")
                program(at / "facts.py", '#!/bin/bash\n[ "$1" != beside ] || { shift; exec "$@"; }\necho $2 >>said\n')
                begins = f"logs=.; echo 0 >check.code; packages() {{ :; }}; runs() {{ [[ ' {runs} ' = *\" $1 \"* ]]; }}; some() {{ ! runs $1 || \"${{@:2}}\" & }}\n"
                subprocess.run(["/bin/bash", "-c", "set -uo pipefail\n" + begins + part + "wait"], cwd=folder, timeout=180)
                said = pathlib.Path(folder, "said").read_text().splitlines()
                self.assertEqual(said[:-2] + sorted(said[-2:]), wants)

    def test_the_groups_begin_beside_check_and_the_sanitizers_wait_for_its_word(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index("tests() {"):script.index("some box ")]
        for code, last in (0, "asan"), (1, "FAIL  not run, as check failed"):
            with self.subTest(code=code), tempfile.TemporaryDirectory() as folder:
                at = pathlib.Path(folder, "scripts")
                at.mkdir()
                program(at / "grouped.py", "#!/bin/bash\necho test begins >>said; sleep 0.2; echo test ends >>said\n")
                program(at / "facts.py", '#!/bin/bash\n[ "$1" != beside ] || { shift; exec "$@"; }\necho $2 >>said\n')
                begins = f"logs=.; (sleep 5; echo check >>said; echo {code} >check.code) & packages() {{ :; }}; runs() {{ [[ ' check test asan ' = *\" $1 \"* ]]; }}; some() {{ ! runs $1 || \"${{@:2}}\" >>said & }}\n"
                subprocess.run(["/bin/bash", "-c", "set -uo pipefail\n" + begins + part.replace("for kind in asan ubsan", "for kind in asan") + "wait"], cwd=folder, timeout=180)
                said = pathlib.Path(folder, "said").read_text().splitlines()
                # The groups began before check had said anything, and the sanitizers only after it.
                self.assertEqual((sorted(said), said.index("test begins") < said.index("check"), said[-1]), (sorted(["test begins", "test ends", "check", last]), True, last))

    def test_on_main_the_slow_steps_come_two_at_a_time_and_the_box_alone(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index("batches=() pair="):script.index('\necho "$(scripts/facts.py ticks) $SECONDS"')]
        with tempfile.TemporaryDirectory() as folder:
            # Each notes when it begins and ends; hands is only late the first time, and mcp fails.
            one = 'echo "$1 begins" >>said; sleep 0.3; echo "$1 ends" >>said; case $1 in hands) [ -e again ] || { touch again; exit 75; } ;; mcp) exit 1 ;; esac'
            names = ["hands", "publishing", "bar", "drain", "frame", "drop", "box", "engine", "mcp", "workshop", "pack", "recover"]
            begins = (f"logs=.; failed=0; one() {{ {one}; }}; later=({' '.join(f'\'{name} one {name}\'' for name in names)})\n"
                      "own() { \"$@\"; }; step() { local name=\"$1\"; shift; own \"$@\" >\"$logs/$name.log\" 2>&1 & names+=(\"$name\") pids+=($!); }\n"
                      "only_late() { [ \"$3\" = 75 ]; }; shows() { :; }; alone() { one \"$1\"; }; timed() { shift; \"$@\"; }\n")
            done = subprocess.run(["/bin/bash", "-c", "set -uo pipefail\n" + begins + part + "\necho failed=$failed"], cwd=folder, capture_output=True, text=True, timeout=180)
            self.assertTrue(pathlib.Path(folder, "said").exists(), done.stdout + done.stderr)
            said = pathlib.Path(folder, "said").read_text().splitlines()
            going, most = set(), 0
            for line in said:
                name, what = line.split()
                going = going | {name} if what == "begins" else going - {name}
                most = max(most, len(going))
                self.assertFalse("box" in going and len(going) > 1, said)
            self.assertEqual(most, 2, said)
            # The late one runs again only once the other of its pair is done.
            self.assertLess(said.index("publishing ends"), len(said) - 1 - said[::-1].index("hands begins"), said)
            self.assertEqual(sorted({line.split()[0] for line in said}), sorted(names))
            out = done.stdout.splitlines()
            self.assertIn("wait  hands again, alone", out, done.stdout)
            self.assertTrue(any(line.startswith("ok    hands, alone") for line in out), done.stdout)
            self.assertIn("FAIL  mcp", out, done.stdout)
            self.assertEqual(out[-1], "failed=1", done.stdout + done.stderr)
            self.assertEqual(sum(line.startswith("ok    ") for line in out), len(names) - 1, done.stdout)

    def test_lint_begins_with_what_a_good_check_made_and_else_from_nothing(self):
        part = (facts.ROOT / "scripts/check.sh").read_text().split("\nlint() {")[1].split("\n}\n")[0]
        # Blood ends with 1 for a warning, also one that is accepted, and with another number when it found out nothing.
        for code, there, ends, clean, fails, wants in (0, 1, 0, 0, 0, ["copy"]), (0, 1, 1, 0, 0, ["copy"]), (0, 1, 2, 0, 1, ["copy"]), (0, 1, 0, 1, 1, ["copy"]), (1, 1, 0, 0, 0, ["nothing"]), (0, 0, 0, 0, 0, ["nothing"]):
            with self.subTest(code=code, there=there, ends=ends, clean=clean), tempfile.TemporaryDirectory() as folder:
                does = f"""mkdir -p build/db/lint scripts; {'mkdir build/db/check; ' * there}logs=.; runs() {{ :; }}; (sleep 0.3; echo {code} >check.code) &
                    blood() {{ [ -d build/db/lint ] && echo copy >>said || echo nothing >>said; return {ends}; }}; export -f blood; printf '#!/bin/bash\n[ $1 = lint ] || {{ shift; "$@"; exit; }}\nexit {clean}\n' >scripts/facts.py; chmod +x scripts/facts.py\n"""
                done = subprocess.run(["/bin/bash", "-c", "set -uo pipefail\n" + does + "lint() {" + part + "\n}\nlint"], cwd=folder, capture_output=True, text=True, timeout=180)
                self.assertEqual((done.returncode, pathlib.Path(folder, "said").read_text().split()), (fails, wants), done.stderr)

    def test_the_box_is_only_late_when_no_program_of_it_failed_in_another_way(self):
        script = (facts.ROOT / "scripts/drive/box_tests.sh").read_text()
        ends = script[script.index("failed=0"):].replace('"$(scripts/facts.py left_out box)"', "")
        names = re.search(r'(?m)^all="(.*)"$', script)[1].split()
        cases = [({}, 0, names, []), ({"picture": 75}, 75, names, ["picture"]), ({"picture": 75, "box": 75}, 75, names, ["picture", "box"]), ({"picture": 75, "copy": 1}, 1, names, ["picture"]),
                 ({"picture": 1, "box": 75}, 1, names, ["box"]), ({"box": 139}, 1, names, []),
                 # Named, only those run, in the usual order, and only those are named again.
                 ({"seam": 75, "picture": 75}, 75, ["seam", "recess"], ["seam"])]
        for codes, wants, wanted, late in cases:
            with self.subTest(codes=codes, wanted=wanted), tempfile.TemporaryDirectory() as folder:
                programs = pathlib.Path(folder, "build/drive")
                programs.mkdir(parents=True)
                for name in names:
                    program(programs / f"{name}_tests", f"#!/bin/bash\nexit {codes.get(name, 0)}\n")
                begins = f"set -euo pipefail\nplace=it all='{' '.join(names)}' wanted='{' '.join(wanted)}'\n"
                done = subprocess.run(["/bin/bash", "-c", begins + ends], cwd=folder, env={**os.environ, "HOME": folder}, capture_output=True, text=True)
                ran = [f"{name}:" for name in names if name in wanted]
                self.assertEqual((done.returncode, done.stdout.splitlines()), (wants, ran + ([f"to run again: {' '.join(late)}"] if late else [])), done.stderr)

class BoxKept(unittest.TestCase):
    """box_tests.sh with a stand-in for clang, whose programs only say that they ran, in a folder of their own."""
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.at = pathlib.Path(folder.name)
        self.repo, self.kept = self.at / "repo", self.at / "kept"
        drive = self.repo / "scripts/drive"
        drive.mkdir(parents=True)
        (drive / "box_tests.sh").write_text((facts.ROOT / "scripts/drive/box_tests.sh").read_text())
        for one in facts.BOX:
            (drive / f"{one}_tests.m").write_text(f"// {one}\n")
        (drive / "still.h").write_text("")
        (self.repo / "shell/native").mkdir(parents=True)
        for one in "app", "page", "voice":
            (self.repo / f"shell/native/{one}.m").write_text(f"// {one}\n")
        program(self.repo / "scripts/facts.py", "#!/bin/bash\n")

    def run_it(self, world="9"):
        (self.at / "calls").write_text("")
        env = {**os.environ, "PATH": f"{self.at / 'bin'}:{os.environ['PATH']}", "CALLS": str(self.at / "calls"), "CLAWBAN_BOX_KEPT": str(self.kept), "HOME": str(self.at)}
        program(self.at / "bin/clang", f'#!/bin/bash\ncase "$1" in --version) echo clang {world} ;; -###) echo "target 9" >&2 ;; *) while [ "$1" != -o ]; do shift; done\n'
                "echo \"${2#build/drive/}\" >>\"$CALLS\"; printf '#!/bin/bash\\necho ran\\n' >\"$2\"; chmod +x \"$2\" ;; esac\n")
        done = subprocess.run(["bash", "scripts/drive/box_tests.sh"], cwd=self.repo, env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual((done.returncode, done.stdout.count("ran\n")), (0, len(facts.BOX)), done.stderr)
        return sorted(line.removesuffix("_tests") for line in (self.at / "calls").read_text().split())

    def test_a_program_is_built_once_for_its_files_and_clang_and_place_every_time(self):
        self.assertEqual(self.run_it(), sorted(facts.BOX))
        self.assertEqual(self.run_it(), ["place"])
        # Linked, not copied: macOS has looked through it before.
        self.assertEqual(os.stat(self.repo / "build/drive/box_tests").st_ino, os.stat(next(self.kept.glob("box-*"))).st_ino)
        (self.repo / "scripts/drive/seam_tests.m").write_text("// seam, later\n")
        self.assertEqual(self.run_it(), ["place", "seam"])
        (self.repo / "scripts/drive/still.h").write_text("// later\n")
        self.assertEqual(self.run_it(), sorted(facts.BOX))
        (self.repo / "shell/native/web.m").write_text("// new\n")
        self.assertEqual(self.run_it(), sorted(facts.BOX))
        self.assertEqual(self.run_it(world="10"), sorted(facts.BOX))
        self.assertEqual(self.run_it(world="10"), ["place"])
        # One that wasn't used for a week goes.
        old = time.time() - 8 * 86400
        for one in self.kept.iterdir():
            os.utime(one, (old, old))
        self.assertEqual(self.run_it(world="10"), sorted(facts.BOX))
        self.assertEqual(len(list(self.kept.iterdir())), len(facts.BOX) - 1)


class Kept(unittest.TestCase):
    """Main's kept database and the copies that checks begin from, in a folder of their own, with made-up databases."""
    KEY = "kept 1\nblood 9.9.9\nmacOS 99A1 arm64\n"
    HEAD, LATER = "1" * 40, "2" * 40

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.at = pathlib.Path(folder.name)
        self.kept, self.main = self.at / "kept", self.at / "main/build/db"

    def made(self, of, text, names=facts.KEPT_DBS):
        for name in names:
            (of / name / "k2").mkdir(parents=True, exist_ok=True)
            (of / name / "k2/verdicts").write_text(f"{name} {text}")

    def said(self, call, *args, **how):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(call(*args, at=self.kept, key=how.pop("key", self.KEY), **how), [])
        return out.getvalue().strip()

    def taken(self, key=KEY):
        into = self.at / f"check{len(list(self.at.glob('check*')))}"
        return self.said(facts.take, into=into, key=key), into

    def test_the_groups_go_with_the_databases_and_the_times_also_to_a_check_from_nothing(self):
        plan, times = '{"a": 1}', '{"a": 9.5}'
        self.made(self.main, "of main")
        for name, text in zip(facts.BESIDE_DBS, (plan, times)):
            (self.main / name).write_text(text)
        self.said(facts.keep, self.HEAD, of=self.main)
        whose = self.kept / os.readlink(self.kept / "now")
        self.assertEqual([(whose / name).read_text() for name in facts.BESIDE_DBS], [plan, times])
        # A copy has both, in place of what an earlier check left there.
        into = self.at / "check0"
        into.mkdir()
        (into / facts.BESIDE_DBS[0]).write_text('{"a": 3}')
        self.said(facts.take, into=into)
        self.assertEqual([(into / name).read_text() for name in facts.BESIDE_DBS], [plan, times])
        # A check from nothing, as main's fill once in FRESH_HOURS, has the times to split its groups by, and no groups: its databases are new.
        (whose / "fresh").write_text("0\n")
        self.assertTrue(self.said(facts.take, into=into, fresh_hours=20).startswith("from nothing: once in 20 hours"))
        self.assertEqual([(into / name).exists() for name in facts.BESIDE_DBS], [False, True])
        # What a PR offers, and main adopts, has them as well.
        tree = "a" * 40
        self.said(facts.offer, tree, of=self.main)
        self.said(facts.adopt, self.LATER, tree)
        whose = self.kept / os.readlink(self.kept / "now")
        self.assertEqual([(whose / name).read_text() for name in facts.BESIDE_DBS], [plan, times])

    def test_with_nothing_kept_a_check_begins_from_nothing(self):
        said, into = self.taken()
        self.assertEqual((said, list(into.iterdir())), ("from nothing: nothing is kept", [into / "began"]))

    def test_a_check_begins_from_a_copy_of_what_main_kept_and_what_it_writes_there_reaches_nothing_kept(self):
        self.made(self.main, "of main")
        self.assertRegex(self.said(facts.keep, self.HEAD, of=self.main), r"^kept: check build test-1 test-2 test-3 of 111111111, 0\.0 GB; no cones$")
        said, into = self.taken()
        self.assertEqual(said, "from main's database of 111111111, kept 0 h ago: check build test-1 test-2 test-3; no cones")
        self.assertEqual({one.name: (one / "k2/verdicts").read_text() for one in into.iterdir() if one.is_dir()}, {name: f"{name} of main" for name in facts.KEPT_DBS})
        # A PR's verdicts are its own.
        for name in facts.KEPT_DBS:
            (into / name / "k2/verdicts").write_text("of a PR")
        (into / "test-1/k2/more").write_text("of a PR")
        _, other = self.taken()
        self.assertEqual({(one / "k2/verdicts").read_text() for one in other.iterdir() if one.is_dir()} | {str((other / "test-1/k2/more").exists())}, {f"{name} of main" for name in facts.KEPT_DBS} | {"False"})
        # What a check has already, it keeps: the sanitizers' and lint's are never there.
        (self.at / "check9/test-2").mkdir(parents=True)
        self.assertEqual(self.said(facts.take, into=self.at / "check9"), "from main's database of 111111111, kept 0 h ago: check build test-1 test-3; no cones")
        self.assertEqual(list((self.at / "check9/test-2").iterdir()), [])

    def test_the_cones_of_a_green_fill_of_all_tests_are_kept_beside_it_and_a_check_takes_them_with_its_head(self):
        cones = {"a.one": "c1", "b.two": "c2"}
        ran = lambda **more: (self.main / "cones.ran.json").write_text(json.dumps({"all": True, "head": self.HEAD, "cones": cones, **more}))
        self.made(self.main, "of main")
        ran()
        # Both say so: a check that runs all can say why.
        self.assertRegex(self.said(facts.keep, self.HEAD, of=self.main), r"^kept: .* GB; the cones of 2 tests$")
        said, into = self.taken()
        self.assertTrue(said.endswith("kept 0 h ago: check build test-1 test-2 test-3; the cones of 2 tests"), said)
        self.assertEqual(json.loads((into / facts.CONES).read_text()), {"head": self.HEAD, "cones": cones})
        # Not of all tests, of another head, or unreadable: none are kept, and a check that takes the next has none, also none left from before.
        for n, (what, write) in enumerate((("not all", lambda head: ran(all=False, head=head)), ("another head", lambda head: ran(head=self.LATER)),
                                           ("unreadable", lambda head: (self.main / "cones.ran.json").write_text("{")), ("none", lambda head: (self.main / "cones.ran.json").unlink(missing_ok=True))), 3):
            with self.subTest(what):
                head = str(n) * 40
                write(head)
                self.assertTrue(self.said(facts.keep, head, of=self.main).endswith("; no cones"))
                self.assertFalse((self.kept / os.readlink(self.kept / "now") / facts.CONES).exists())
                (into / facts.CONES).write_text("{}")
                for name in facts.KEPT_DBS:
                    shutil.rmtree(into / name)
                self.assertTrue(self.said(facts.take, into=into).endswith("; no cones"))
                self.assertFalse((into / facts.CONES).exists())

    def test_a_green_prs_check_offers_its_database_and_cones_and_main_of_that_tree_takes_the_newest_in_place_of_a_fill(self):
        tree, other = "a" * 40, "b" * 40
        cones = {"a.one": "c1", "b.two": "c2"}
        pr = self.at / "pr/build/db"
        self.made(pr, "of a PR")
        (pr / "cones.ran.json").write_text(json.dumps({"all": True, "head": "9" * 40, "tree": tree, "cones": cones}))
        now = time.time()
        self.assertRegex(self.said(facts.offer, tree, of=pr, now=now - 60), r"^offered: check build test-1 test-2 test-3 for main of tree aaaaaaaaa, 0\.0 GB; the cones of 2 tests$")
        # What is kept is untouched until main takes it.
        self.assertFalse((self.kept / "now").exists())
        self.assertEqual(self.said(facts.adopt, self.HEAD, other, now=now), "nothing taken: no green check of a PR offered tree bbbbbbbbb")
        self.assertEqual(self.said(facts.adopt, self.HEAD, tree, key=self.KEY.replace("9.9.9", "9.9.10"), now=now), "nothing taken: no green check of a PR offered tree aaaaaaaaa")
        self.assertRegex(self.said(facts.adopt, self.HEAD, tree, now=now), r"^kept: the green check of a PR of tree aaaaaaaaa, offered .* ago, for 111111111; the cones of 2 tests$")
        said, into = self.taken()
        self.assertEqual(said, "from main's database of 111111111, kept 0 h ago: check build test-1 test-2 test-3; the cones of 2 tests")
        self.assertEqual({one.name: (one / "k2/verdicts").read_text() for one in into.iterdir() if one.is_dir()}, {name: f"{name} of a PR" for name in facts.KEPT_DBS})
        self.assertEqual(json.loads((into / facts.CONES).read_text()), {"head": self.HEAD, "cones": cones})
        # Taken, it is gone from the offers: a second adopt takes nothing, and the one before stays kept.
        self.assertEqual(self.said(facts.adopt, self.LATER, tree, now=now), "nothing taken: no green check of a PR offered tree aaaaaaaaa")
        # Cones of another tree don't come along; nor do those of a check that didn't run all.
        for n, ran in enumerate(({"all": True, "tree": other, "cones": cones}, {"all": False, "tree": tree, "cones": cones}), 1):
            (pr / "cones.ran.json").write_text(json.dumps(ran))
            self.assertTrue(self.said(facts.offer, tree, of=pr, now=now + n).endswith("; no cones"))
            self.assertTrue(self.said(facts.adopt, self.LATER, tree, now=now + n).endswith("for 222222222; no cones"))
        # One that ran no test offers main's cones, which `take` left beside its copy, and only then; without those, none.
        (pr / "cones.ran.json").unlink()
        (pr / facts.CONES).write_text(json.dumps({"head": self.HEAD, "cones": cones}))
        self.assertTrue(self.said(facts.offer, tree, of=pr, now=now + 3).endswith("; no cones"))
        self.assertTrue(self.said(facts.offer, tree, of=pr, now=now + 4, untested=True).endswith("; the cones of 2 tests"))
        self.assertTrue(self.said(facts.adopt, self.LATER, tree, now=now + 4).endswith("for 222222222; the cones of 2 tests"))
        (pr / facts.CONES).unlink()
        self.assertTrue(self.said(facts.offer, tree, of=pr, now=now + 5, untested=True).endswith("; no cones"))

    def test_main_takes_an_offer_of_the_tree_of_a_commit_behind_it_as_of_that_commit_and_never_one_behind_what_is_kept(self):
        pr, now = self.at / "pr/build/db", time.time()
        # main's commits, newest first, each with its tree: a merge on top of the one that a PR's check offered, and one more.
        line = [("3" * 40, "c" * 40), (self.LATER, "b" * 40), (self.HEAD, "a" * 40), ("0" * 40, "9" * 40)]
        def offered(tree, cones, at):
            self.made(pr, f"of tree {tree[0]}")
            (pr / "cones.ran.json").write_text(json.dumps({"all": True, "tree": tree, "cones": cones}))
            self.said(facts.offer, tree, of=pr, now=at)
        offered("a" * 40, {"a.one": "c1"}, now - 60)
        # Of exactly main's tree only, as slow.yml's fill asks, it takes nothing.
        self.assertEqual(self.said(facts.adopt, *line[0], now=now), "nothing taken: no green check of a PR offered tree ccccccccc")
        # Behind main, it is kept as of that commit: the checks compare with it, and slow.yml sees what changed since.
        self.assertRegex(self.said(facts.adopt, *line[0], line=line, now=now), r"^kept: the green check of a PR of tree aaaaaaaaa, offered .* ago, for 111111111, 2 commits behind 333333333 on main; the cones of 1 tests$")
        said, into = self.taken()
        self.assertEqual((said, json.loads((into / facts.CONES).read_text())["head"]), ("from main's database of 111111111, kept 0 h ago: check build test-1 test-2 test-3; the cones of 1 tests", self.HEAD))
        # Of two, the one nearest to main's head; of the same tree, the newest.
        offered("9" * 40, {"z.one": "c9"}, now - 50)
        offered("b" * 40, {"b.one": "c2"}, now - 40)
        offered("b" * 40, {"b.one": "c3"}, now - 30)
        self.assertRegex(self.said(facts.adopt, *line[0], line=line, now=now), r"for 222222222, 1 commit behind 333333333 on main; the cones of 1 tests$")
        _, into = self.taken()
        self.assertEqual(json.loads((into / facts.CONES).read_text()), {"head": self.LATER, "cones": {"b.one": "c3"}})
        # Never one of what is kept, nor behind it: the older of 222222222 and that of 000000000 stay offered, and nothing is taken.
        offered("9" * 40, {"z.one": "c9"}, now - 25)
        self.assertEqual(self.said(facts.adopt, *line[0], line=line, now=now), "nothing taken: no green check of a PR offered tree ccccccccc, nor that of a commit behind it on main newer than what is kept")
        self.assertEqual(sorted(one.name[0] for one in (self.kept / "offered").iterdir()), ["9", "b"])
        # Of main's head itself it is taken, also when that is what is kept, as before.
        offered("c" * 40, {"c.one": "c4"}, now - 20)
        self.assertRegex(self.said(facts.adopt, *line[0], line=line, now=now), r"for 333333333; the cones of 1 tests$")
        offered("c" * 40, {"c.one": "c5"}, now - 10)
        self.assertRegex(self.said(facts.adopt, *line[0], line=line, now=now), r"for 333333333; the cones of 1 tests$")
        _, into = self.taken()
        self.assertEqual(json.loads((into / facts.CONES).read_text())["cones"], {"c.one": "c5"})
        # A line that isn't of HEAD and TREE is refused.
        self.assertTrue(facts.adopt(*line[0], at=self.kept, key=self.KEY, line=line[1:])[0].startswith("nothing to take for"))
        # The command: --behind asks git for main's commits; without it, exactly this tree.
        got = []
        with mock.patch.object(facts, "main_line", lambda head: [(head, "c" * 40), ("x", "y")]), mock.patch.object(facts, "adopt", lambda *args, **how: got.append((args, how)) or []):
            facts.kept("adopt", "3" * 40, "c" * 40, "--behind")
            facts.kept("adopt", "3" * 40, "c" * 40)
        self.assertEqual(got, [(("3" * 40, "c" * 40), {"line": [("3" * 40, "c" * 40), ("x", "y")]}), (("3" * 40, "c" * 40), {})])

    def test_mains_line_is_its_first_parents_newest_first_with_their_trees(self):
        repo = self.at / "repo"
        git = lambda *args: subprocess.run(["git", "-C", repo, "-c", "user.name=Mara", "-c", "user.email=mara@example.invalid", "-c", "commit.gpgsign=false", *args], check=True, capture_output=True, text=True).stdout.strip()
        repo.mkdir()
        git("init", "-q", "-b", "main")
        git("commit", "-q", "--allow-empty", "-m", "one")
        git("checkout", "-q", "-b", "pr")
        (repo / "a").write_text("a")
        git("add", "a")
        git("commit", "-q", "-m", "of a PR")
        git("checkout", "-q", "main")
        git("merge", "-q", "--no-ff", "-m", "merge", "pr")
        with mock.patch.object(facts, "ROOT", repo):
            line = facts.main_line("HEAD")
            self.assertEqual(len(facts.main_line("HEAD", most=1)), 1)
        self.assertEqual(line, [(git("rev-parse", one), git("rev-parse", f"{one}^{{tree}}")) for one in ("HEAD", "HEAD^1")])

    def test_the_newest_offers_stay_none_older_than_a_day_and_main_takes_the_newest(self):
        pr, tree = self.at / "pr/build/db", "c" * 40
        now = time.time()
        # The Bloods of the checks lie beside what is kept: keeping, taking an offer and throwing away leave them (space.sh may give them up).
        (self.kept / "bloods/blood-1/bin").mkdir(parents=True)
        (self.kept / "bloods/blood-1.done").write_text("")
        for n in range(facts.OFFERS + 2):
            self.made(pr, f"offer {n}")
            self.said(facts.offer, tree, of=pr, now=now + n)
        self.assertEqual(len([one for one in (self.kept / "offered").iterdir() if one.is_dir()]), facts.OFFERS)
        self.said(facts.adopt, self.HEAD, tree, now=now + 10)
        _, into = self.taken()
        self.assertEqual((into / "check/k2/verdicts").read_text(), f"check offer {facts.OFFERS + 1}")
        # One older than a day is neither taken nor kept.
        self.said(facts.offer, "f" * 40, of=pr, now=now - 2 * 86400)
        self.assertEqual(self.said(facts.adopt, self.LATER, "f" * 40, now=now), "nothing taken: no green check of a PR offered tree fffffffff")
        # An offer whose line began from nothing too long ago isn't taken: main's fill from nothing is due.
        (pr / "began").write_text(f"{int(now) - 21 * 3600}\n")
        self.said(facts.offer, "9" * 40, of=pr, now=now)
        self.assertRegex(self.said(facts.adopt, self.LATER, "9" * 40, now=now), r"^nothing taken: its line began from nothing .* ago, and a fill from nothing is due \(once in 20 hours\)$")
        (pr / "began").write_text(f"{int(now) - 19 * 3600}\n")
        self.said(facts.offer, "9" * 40, of=pr, now=now + 1)
        self.assertTrue(self.said(facts.adopt, self.LATER, "9" * 40, now=now + 1).startswith("kept: "))
        self.assertEqual(int((self.kept / os.readlink(self.kept / "now") / "fresh").read_text()), int(now) - 19 * 3600)
        # The next offer leaves the newest, not the one of two days ago.
        self.said(facts.offer, "d" * 40, of=pr, now=now + 5)
        self.assertEqual(sorted(one.name[:12] for one in (self.kept / "offered").iterdir() if one.is_dir()), ["c" * 12, "d" * 12])
        # Nothing to offer, or too little room: nothing is offered, and no check fails for it.
        self.assertTrue(facts.offer("e" * 40, at=self.kept, of=self.at / "none", key=self.KEY, now=now)[0].startswith("nothing offered"))
        self.assertTrue(self.said(facts.offer, "e" * 40, of=pr, free_gb=10**6, now=now).startswith("not offered: "))
        # Thrown away, what is kept takes the offers with it.
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(facts.drop(at=self.kept), [])
        self.assertFalse((self.kept / "offered").exists())
        self.assertEqual(sorted(one.name for one in (self.kept / "bloods").iterdir()), ["blood-1", "blood-1.done"])

    def test_cones_listed_apart_are_kept_beside_what_is_kept_only_while_it_is_of_their_head(self):
        cones = {"a.one": "c1"}
        self.made(self.main, "of main")
        self.said(facts.keep, self.HEAD, of=self.main)
        lister = self.at / "lister/build/db"
        lister.mkdir(parents=True)
        self.assertEqual(facts.store_cones(self.HEAD, at=self.kept, of=lister), [f"no cones of 111111111 to keep: grouped.py --cones left none"])
        (lister / "cones.ran.json").write_text(json.dumps({"all": True, "head": self.HEAD, "cones": cones}))
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(facts.store_cones(self.HEAD, at=self.kept, of=lister), [])
        self.assertEqual(out.getvalue(), "kept: the cones of 1 tests of 111111111, beside its database\n")
        self.assertTrue(self.taken()[0].endswith("; the cones of 1 tests"))
        # Main kept a later database meanwhile: they aren't put beside it.
        self.made(self.main, "later")
        self.said(facts.keep, self.LATER, of=self.main)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(facts.store_cones(self.HEAD, at=self.kept, of=lister), [])
        self.assertEqual(out.getvalue(), "cones not kept: what is kept is no longer of 111111111\n")
        self.assertTrue(self.taken()[0].endswith("; no cones"))

    def test_one_of_another_blood_or_macos_or_one_that_isnt_whole_is_not_taken(self):
        self.made(self.main, "of main")
        self.said(facts.keep, self.HEAD, of=self.main)
        self.assertEqual(self.taken(key=self.KEY.replace("9.9.9", "9.9.10"))[0], "from nothing: what is kept is of another Blood or macOS")
        (self.kept / os.readlink(self.kept / "now") / "whole").unlink()
        said, into = self.taken()
        self.assertEqual((said, list(into.iterdir())), ("from nothing: what is kept isn't whole", [into / "began"]))

    def test_a_later_keep_takes_the_place_of_the_one_before_and_one_is_kept(self):
        self.made(self.main, "of main")
        self.said(facts.keep, self.HEAD, of=self.main)
        # Half of one that was killed, a day ago and now: the older goes.
        for name, age in ("new.old", 2 * 86400), ("new.now", 0):
            (self.kept / name / "db/check").mkdir(parents=True)
            os.utime(self.kept / name, (time.time() - age, time.time() - age))
        self.made(self.main, "later")
        self.assertIn(" of 222222222,", self.said(facts.keep, self.LATER, of=self.main))
        self.assertEqual(sorted(one.name for one in self.kept.iterdir()), sorted(["lock", "now", f"kept.{self.LATER[:12]}.{os.getpid()}", "new.now"]))
        said, into = self.taken()
        self.assertTrue(said.startswith("from main's database of 222222222,"), said)
        self.assertEqual((into / "test-3/k2/verdicts").read_text(), "test-3 later")

    def test_too_big_or_with_too_little_free_beside_it_nothing_is_kept_and_the_one_before_stays(self):
        self.made(self.main, "of main")
        self.said(facts.keep, self.HEAD, of=self.main)
        self.made(self.main, "later")
        for how in {"most_gb": 0}, {"free_gb": 10**9}:
            with self.subTest(how=how):
                self.assertRegex(self.said(facts.keep, self.LATER, of=self.main, **how), r"^not kept: it is \d+\.\d GB, and \d+ GB at most may be kept, with \d+ GB free beside it; \d+ GB are free$")
                self.assertTrue(self.taken()[0].startswith("from main's database of 111111111,"))
        # Nor of what isn't a commit, or without databases.
        for head, of in ("main", self.main), (self.LATER, self.at / "none"):
            self.assertEqual(facts.keep(head, at=self.kept, of=of, key=self.KEY)[0].split(":")[0], f"nothing to keep of {head!r}")

    def test_a_keep_waits_for_a_copy_that_is_being_made(self):
        self.made(self.main, "of main")
        self.said(facts.keep, self.HEAD, of=self.main)
        holds = subprocess.Popen([sys.executable, "-c", "import fcntl, os, sys, time; f = os.open(sys.argv[1], os.O_RDWR); fcntl.lockf(f, fcntl.LOCK_SH); print(1, flush=True); time.sleep(2)", str(self.kept / "lock")],
                                 stdout=subprocess.PIPE, text=True)
        self.addCleanup(holds.wait)
        self.addCleanup(holds.kill)
        self.assertEqual(holds.stdout.readline(), "1\n")
        holds.stdout.close()
        started = time.monotonic()
        self.made(self.main, "later")
        self.said(facts.keep, self.LATER, of=self.main)
        self.assertGreater(time.monotonic() - started, 1)

    def test_check_sh_keeps_only_with_keep_when_all_passed_and_all_is_committed(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index("# Only what passed whole"):script.index('echo "$(scripts/facts.py ticks) $SECONDS"')]
        self.assertIn('case "${1:-}" in --all | --release | --sanitizers | --slow) ;; *) took="$(scripts/facts.py kept take "$@")"; echo "      database: $took" ;; esac', script)
        # dirty: what isn't committed, in blood/ or a tracked file beside it.
        for args, failed, dirty, took, wants in (("--keep", 0, "", "from main's database", "      kept it"), ("--keep", 1, "", "from main's database", "      not kept: the check failed"),
                                                 ("--keep", 0, "blood/new", "", "      not kept: what is checked out isn't committed"),
                                                 ("--keep", 0, "tracked", "", "      not kept: what is checked out isn't committed"), ("--release", 0, "", "", ""),
                                                 # Red from nothing: what is kept goes, and green from nothing it is kept as ever.
                                                 ("--keep", 1, "", "from nothing: once in 20 hours", "      not kept: the check from nothing failed; thrown away"),
                                                 ("--keep", 0, "", "from nothing: once in 20 hours", "      kept it")):
            with self.subTest(args=args, failed=failed, dirty=dirty, took=took), tempfile.TemporaryDirectory() as folder:
                git = lambda *more: subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@example.com", *more], cwd=folder, check=True)
                stub = pathlib.Path(folder, "blood/scripts/facts.py")
                stub.parent.mkdir(parents=True)
                stub.write_text('#!/bin/bash\n[ "$1 $2" != "kept drop" ] || { echo "thrown away"; exit; }\n[ "$1 $2" = "kept keep" ] && [ ${#3} = 40 ] && echo "kept it"\n')
                stub.chmod(0o755)
                pathlib.Path(folder, "tracked").write_text("a")
                git("init", "-q")
                git("add", "-A")
                git("commit", "-q", "-m", "a")
                if dirty:
                    pathlib.Path(folder, dirty).write_text("b")
                done = subprocess.run(["/bin/bash", "-c", f"set -- {args}; failed={failed} took={shlex.quote(took)}\n{part}echo end $failed"], cwd=pathlib.Path(folder, "blood"), capture_output=True, text=True)
                self.assertEqual((done.stdout, done.stderr), (f"{wants}\n" * bool(wants) + f"end {failed}\n", ""))


    def test_check_sh_offers_only_for_a_prs_check_that_passed_of_what_is_committed_and_cones_runs_nothing_else(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        part = script[script.index("# A PR's check that passed as a whole"):script.index('echo "$(scripts/facts.py ticks) $SECONDS"')]
        # dirty: what isn't committed, in blood/ or beside it; untracked beside it is what the build Mac's checkouts keep, and counts for nothing.
        # reach: a check of only what PRs taken out of its bundle reach (ci-bundle.sh) didn't pass as a whole.
        for args, failed, dirty, wants, reach in (("--base origin/main", 0, "", "      offered it", ""), ("--base origin/main", 1, "", "", ""), ("--base origin/main", 0, "blood/new", "", ""),
                                                  ("--base origin/main", 0, "beside/new", "      offered it", ""), ("--base origin/main", 0, "tracked", "", ""),
                                                  ("--keep", 0, "", "", ""), ("", 0, "", "", ""), ("--base origin/main", 0, "", "", "abc"),
                                                  ("--base origin/main untested", 0, "", "      offered it --untested", "")):
            with self.subTest(args=args, failed=failed, dirty=dirty, reach=reach), tempfile.TemporaryDirectory() as folder:
                git = lambda *more: subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@example.com", *more], cwd=folder, check=True)
                stub = pathlib.Path(folder, "blood/scripts/facts.py")
                stub.parent.mkdir(parents=True)
                stub.write_text('#!/bin/bash\n[ "$1 $2" = "kept offer" ] && [ ${#3} = 40 ] && [ "$3" = "$(git rev-parse \'HEAD^{tree}\')" ] && echo "offered it${4:+ $4}"\n')
                stub.chmod(0o755)
                pathlib.Path(folder, "tracked").write_text("a")
                git("init", "-q")
                git("add", "-A")
                git("commit", "-q", "-m", "a")
                if dirty:
                    (pathlib.Path(folder) / dirty).parent.mkdir(exist_ok=True)
                    (pathlib.Path(folder) / dirty).write_text("b")
                # "untested": a check whose test step didn't run, which offers main's cones (--untested).
                tested, args = ("false", args.removesuffix(" untested")) if args.endswith(" untested") else ("true", args)
                done = subprocess.run(["/bin/bash", "-c", f"set -- {args}; failed={failed} CLAWBAN_CHECK_REACH={reach}; runs() {{ {tested}; }}\n{part}echo end $failed"], cwd=pathlib.Path(folder, "blood"), capture_output=True, text=True)
                self.assertEqual((done.stdout, done.stderr), (f"{wants}\n" * bool(wants) + f"end {failed}\n", ""))
        # --cones lists and keeps the cones of what is kept, and stops before anything is chosen to run; the test step shows what grouped.py said of them.
        cones = script[script.index('if [ "${1:-}" = --cones ]; then'):script.index('chosen="$(scripts/facts.py chosen "$@")"')]
        self.assertIn('scripts/facts.py beside scripts/grouped.py --cones', cones)
        self.assertIn('scripts/facts.py kept cones "$(git rev-parse HEAD)"', cones)
        self.assertIn("exit $code\nfi", cones)
        self.assertEqual(script.count("grep -E '^(group |left out: |all that is reached runs: |cones: )' \"$logs/$name.log\""), 2)

    def test_once_a_day_keep_begins_from_nothing_and_a_line_that_did_is_kept_as_one_that_began_then(self):
        self.made(self.main, "of main")
        began = int(time.time())
        (self.main / "began").write_text(f"{began}\n")
        self.said(facts.keep, self.HEAD, of=self.main)
        fresh = (self.kept / os.readlink(self.kept / "now") / "fresh").read_text()
        self.assertEqual(int(fresh), began)
        # A PR's check and --keep within the hours begin from the copy, and say when its line began.
        said, into = self.taken()
        self.assertTrue(said.startswith("from main's database of 111111111,"), said)
        self.assertEqual((into / "began").read_text(), fresh)
        self.assertTrue(self.said(facts.take, into=self.at / "keep1", fresh_hours=20).startswith("from main's database"))
        # A later --keep from that copy carries on its line.
        self.said(facts.keep, self.LATER, of=into)
        later = self.kept / os.readlink(self.kept / "now")
        self.assertEqual((later / "fresh").read_text(), fresh)
        # 21 hours later, --keep begins from nothing, and a PR's check doesn't.
        old = int(time.time()) - 21 * 3600
        (later / "fresh").write_text(f"{old}\n")
        before = int(time.time())
        said = self.said(facts.take, into=self.at / "keep2", fresh_hours=20)
        after = time.time()
        self.assertEqual((said, sorted(one.name for one in (self.at / "keep2").iterdir())), ("from nothing: once in 20 hours main's check begins from nothing, and what is kept began so 21 h 0 min ago", ["began"]))
        self.assertTrue(self.taken()[0].startswith("from main's database"))
        # What is kept without when its line began counts as old.
        (later / "fresh").unlink()
        self.assertTrue(self.said(facts.take, into=self.at / "keep3", fresh_hours=20).startswith("from nothing: once in 20 hours"))
        # Green from nothing, the line begins again then.
        self.made(self.at / "keep2", "fresh")
        self.said(facts.keep, "3" * 40, of=self.at / "keep2")
        again = int((self.kept / os.readlink(self.kept / "now") / "fresh").read_text())
        self.assertTrue(before <= again <= after, (before, again, after))  # When that take was, however long this Mac took since.

    def test_drop_takes_away_what_is_kept_but_the_lock_and_checks_begin_from_nothing(self):
        self.made(self.main, "of main")
        self.said(facts.keep, self.HEAD, of=self.main)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(facts.drop(at=self.kept), [])
        self.assertEqual((out.getvalue(), [one.name for one in self.kept.iterdir()]), ("thrown away: what was kept\n", ["lock"]))
        self.assertEqual(self.taken()[0], "from nothing: nothing is kept")
        with contextlib.redirect_stdout(io.StringIO()) as out:
            facts.drop(at=self.at / "none")
        self.assertEqual(out.getvalue(), "nothing was kept\n")

    def test_only_keep_asks_for_a_line_that_began_from_nothing_within_the_hours(self):
        for args, hours in ((), None), (("--base", "origin/main"), None), (("--keep",), facts.FRESH_HOURS):
            with self.subTest(args=args), mock.patch.object(facts, "take", return_value=[]) as took:
                self.assertEqual(facts.kept("take", *args), [])
            took.assert_called_once_with(fresh_hours=hours)

    def test_the_key_has_blood_macos_clang_the_sdk_and_the_processor_and_where_one_cant_be_told_a_check_begins_from_nothing(self):
        world = ["blood 9.9.9", "99A1", "clang 1", "26.5"]
        with mock.patch.object(facts, "world", lambda: world):
            key = facts.kept_key()
            self.assertEqual(key, f"kept 2\nblood 9.9.9\n99A1\nclang 1\n26.5\n{os.uname().machine}\n")
            for n in range(4):
                with self.subTest(n=n), mock.patch.object(facts, "world", lambda n=n: [*world[:n], "another", *world[n + 1:]]):
                    self.assertNotEqual(facts.kept_key(), key)
        with mock.patch.object(facts, "world", side_effect=ValueError("can't be told: clang (clang ended with 1)")), contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(facts.kept("take"), [])
        self.assertEqual(out.getvalue(), "from nothing: can't be told: clang (clang ended with 1)\n")

    def test_where_room_is_short_space_sh_gives_up_what_is_kept_but_the_lock_and_only_then(self):
        home, bin = self.at / "home", self.at / "bin"
        kept = home / "Library/Caches/clawban-blood-kept"
        bin.mkdir()
        (bin / "df").write_text('#!/bin/bash\n[ -e "$HOME/Library/Caches/clawban-blood-kept/now" ] && free=1048576 || free=20971520\n'
                                'printf "Filesystem 1024-blocks Used Available Capacity Mounted on\\n/dev/disk1 9 9 %s 9%% /\\n" "$free"\n')
        (bin / "df").chmod(0o755)
        run = lambda gb: subprocess.run([facts.ROOT / "scripts/pack/space.sh", str(gb), "this check"], env={**os.environ, "HOME": str(home), "PATH": f"{bin}:{os.environ['PATH']}"}, capture_output=True, text=True)
        for name in "now", "kept.1", "lock", "box", "offered", "offered.lock":
            (kept / name).mkdir(parents=True, exist_ok=True) if not name.endswith("lock") else (kept / name).write_text("")
        # One that can't be written, as Blood leaves some of its packages.
        (kept / "toolchain/pkgs-1/one").mkdir(parents=True)
        (kept / "toolchain/pkgs-1/one/a").write_text("")
        for one in kept / "toolchain/pkgs-1/one/a", kept / "toolchain/pkgs-1/one", kept / "toolchain/pkgs-1":
            one.chmod(0o555)
        self.addCleanup(lambda: subprocess.run(["chmod", "-R", "u+w", self.at]))
        # Two Bloods of the checks: one that a check runs with, which holds it shared as ci-bundle.sh does, and one that no run holds.
        for name in "blood-1", "blood-2":
            (kept / "bloods" / name / "bin").mkdir(parents=True)
            (kept / "bloods" / f"{name}.done").write_text("")
            (kept / "bloods" / f"{name}.using").write_text("")
        holds = subprocess.Popen([sys.executable, "-c", "import fcntl, os, sys; held = os.open(sys.argv[1], os.O_RDWR); fcntl.flock(held, fcntl.LOCK_SH); print('held', flush=True); sys.stdin.read()",
                                  kept / "bloods/blood-1.using"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.addCleanup(holds.wait)
        self.addCleanup(holds.stdin.close)
        self.assertEqual(holds.stdout.readline(), "held\n")
        bloods = lambda: sorted(one.name for one in (kept / "bloods").iterdir())
        done = run(1)
        self.assertEqual((done.returncode, done.stdout, sorted(one.name for one in kept.iterdir())), (0, "1 GB are free, and this check needs 1 GB\n", ["bloods", "box", "kept.1", "lock", "now", "offered", "offered.lock", "toolchain"]))
        self.assertEqual(len(bloods()), 6)
        done = run(12)
        self.assertEqual((done.returncode, done.stdout, sorted(one.name for one in kept.iterdir())),
                         (0, "gave up what main's check kept for PRs, as only 1 GB were free\n20 GB are free, and this check needs 12 GB\n", ["bloods", "lock", "offered.lock"]))
        # The one a check runs with stays; the other goes, but for its lock.
        self.assertEqual(bloods(), ["blood-1", "blood-1.done", "blood-1.using", "blood-2.using"])
        done = run(30)
        self.assertEqual((done.returncode, done.stdout.split(",")[0], sorted(one.name for one in kept.iterdir())), (1, "::error::Only 20 GB are free on this Mac", ["bloods", "lock", "offered.lock"]))


class Toolchain(unittest.TestCase):
    """pack/toolchain.sh with a made-up archive of a made-up Blood, and stand-ins for curl and for what Blood fetches, in a folder of their own."""
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.at = pathlib.Path(folder.name)
        made = self.at / "made"
        made.mkdir()
        (made / "blood").write_text('#!/bin/bash\npkgs="$HOME/.cache/blood/v1/pkgs"\ncase "$1" in --version) echo "blood 9.9.9 (made up)" ;;\n'
                                    'pkg) echo "fetch $(ls "$pkgs" 2>/dev/null | tr "\\n" " ")" >>"$CALLS"; [ ! -e "$pkgs/bad" ] || exit 1; mkdir -p "$pkgs/one"; [ -e "$pkgs/one/a" ] || { echo a >"$pkgs/one/a"; chmod a-w "$pkgs/one/a"; } ;; esac\n')
        (made / "blood").chmod(0o755)
        subprocess.run(["tar", "-czf", self.at / "it.tar.gz", "-C", made, "blood"], check=True)
        sum = hashlib.sha256((self.at / "it.tar.gz").read_bytes()).hexdigest()
        script = re.sub(r"(?m)^version=\S+ sum=\S+$", f"version=9.9.9 sum={sum}", (facts.ROOT / "pack/toolchain.sh").read_text())
        self.assertIn(f"sum={sum}", script)
        program(self.at / "repo/blood/pack/toolchain.sh", script)
        (self.at / "repo/blood/scripts").mkdir(parents=True)
        (self.at / "repo/blood/scripts/check.sh").write_text('WANTED="blood 9.9.9 "\n')
        (self.at / "repo/blood/package.lock").write_text("one\n")
        program(self.at / "bin/curl", f'#!/bin/bash\necho curl >>"$CALLS"\nwhile [ "$1" != -o ]; do shift; done\ncp "{self.at / "it.tar.gz"}" "$2"\n')
        self.kept, self.n = self.at / "kept", 0

    def fetch(self):
        self.n += 1
        (self.at / "calls").write_text("")
        env = {**os.environ, "PATH": f"{self.at / 'bin'}:{os.environ['PATH']}", "CALLS": str(self.at / "calls"), "CLAWBAN_TOOLCHAIN_KEPT": str(self.kept), "HOME": str(self.at)}
        done = subprocess.run([self.at / "repo/blood/pack/toolchain.sh", self.at / f"blood-{self.n}"], env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.at / f"blood-{self.n}/home/.cache/blood/v1/pkgs/one/a").read_text(), "a\n")
        return done.stdout.strip(), (self.at / "calls").read_text().splitlines()

    def test_the_archive_and_the_packages_of_an_earlier_fetch_are_taken_when_they_do(self):
        self.assertEqual(self.fetch(), ("Blood 9.9.9 and its packages", ["curl", "fetch "]))
        self.assertEqual(self.fetch(), ("Blood 9.9.9 and its packages, with the archive and the packages of an earlier fetch", ["fetch one "]))
        # What isn't the archive is fetched again, and kept in its place.
        archive = self.kept / "blood-9.9.9-macos-arm64.tar.gz"
        archive.write_bytes(archive.read_bytes()[:-9])
        self.assertEqual(self.fetch(), ("Blood 9.9.9 and its packages, with the packages of an earlier fetch", ["curl", "fetch one "]))
        self.assertEqual(self.fetch()[1], ["fetch one "])
        # Packages that Blood refuses: all of them again, and the copy of this package.lock stays the one that was good.
        kept = next(self.kept.glob("pkgs-9.9.9-*"))
        kept.chmod(0o755)
        (kept / "bad").write_text("")
        self.assertEqual(self.fetch(), ("Blood 9.9.9 and its packages, with the archive of an earlier fetch", ["fetch bad one ", "fetch "]))
        # Another package.lock gets a copy of its own, from the newest one, and old ones go.
        (kept / "bad").unlink()
        (self.at / "repo/blood/package.lock").write_text("two\n")
        self.assertEqual(self.fetch()[1], ["fetch one "])
        self.assertEqual(len(list(self.kept.glob("pkgs-9.9.9-*"))), 2)
        old = time.time() - 8 * 86400
        os.utime(kept, (old, old))
        self.assertEqual(self.fetch()[1], ["fetch one "])
        self.assertEqual(sorted(one.name for one in self.kept.iterdir() if one != archive), [one.name for one in self.kept.glob("pkgs-9.9.9-*") if one != kept])


class Locks(unittest.TestCase):
    """Real processes and locks, in a folder of their own."""
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.locks = pathlib.Path(folder.name)

    def start(self, call, *command, first="pass", places=None, more=None):
        """`places` is what CLAWBAN_CHECK_PLACES says, `more` other settings. What this Mac says there is never passed on."""
        env = {name: value for name, value in os.environ.items() if not name.startswith("CLAWBAN_CHECK_")} | ({} if places is None else {"CLAWBAN_CHECK_PLACES": places}) | (more or {})
        code = first + f"; import facts, pathlib, sys; locks = pathlib.Path(sys.argv[1]); command = sys.argv[2:]; print(*facts.{call})"
        process = subprocess.Popen([sys.executable, "-B", "-c", code, str(self.locks), *command], cwd=pathlib.Path(__file__).parent, env=env, stdout=subprocess.PIPE, text=True)
        self.addCleanup(process.stdout.close)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        return process

    def owner(self, call, **how):
        """Has its lock, and a child that outlives it."""
        process = self.start(call, "/bin/bash", "-c", "sleep 30 >/dev/null & echo $!; wait", **how)
        child = int(process.stdout.readline())

        def end():
            with contextlib.suppress(ProcessLookupError):
                os.kill(child, signal.SIGKILL)
        self.addCleanup(end)
        process.child = end
        return process

    def waits(self, process):
        time.sleep(1.5)
        self.assertIsNone(process.poll())


class Placed(Locks):
    def check(self, *command, many=1, minutes=1, **how):
        return self.start(f"placed(*command, locks=locks, many={many}, minutes={minutes})", *(command or ("/bin/echo", "in")), **how)

    def holder(self, many=1, **how):
        return self.owner(f"placed(*command, locks=locks, many={many})", **how)

    def test_as_many_run_as_there_are_places_and_the_next_waits_and_says_for_whom(self):
        for many in 1, 3:
            with self.subTest(many=many):
                holders = [self.holder(many) for _ in range(many)]
                last = self.check(many=many)
                said = last.stdout.readline()
                self.assertIn(f"wait  up to 1 minutes for one of the {many} places for a Blood check, taken by process ", said)
                for one in holders:
                    self.assertIn(f"process {one.pid} in ", said)
                self.waits(last)
                # Whichever ends first, its place is the next one's.
                holders[-1].terminate()
                self.assertEqual(last.stdout.read().splitlines()[-1], "in")
                for one in holders:
                    one.kill()
                    one.wait()

    def test_a_release_that_waits_goes_before_the_checks_that_wait_with_it(self):
        holder = self.holder()
        other = self.check(minutes=0.5)
        self.assertIn("taken by process", other.stdout.readline())
        release = self.check("/bin/bash", "-c", "echo release; sleep 2", minutes=0.5, more={"CLAWBAN_CHECK_FIRST": "1"})
        time.sleep(1)
        self.assertIn("and a release waits, which goes first", other.stdout.readline())
        holder.terminate()
        self.assertIn("release\n", iter(release.stdout.readline, ""))
        self.assertIsNone(other.poll())
        self.assertEqual(other.communicate(timeout=60)[0].splitlines()[-1], "in")

    def test_the_daily_sanitizers_give_way_to_a_check_that_waits_and_are_told_so(self):
        told = self.locks / "told"
        sanitizers = self.check("/bin/bash", "-c", "trap 'kill $!; echo ended; exit 143' TERM; echo running; sleep 30 >/dev/null & wait", minutes=0.5, more={"CLAWBAN_CHECK_GIVES_WAY": str(told)})
        self.assertEqual(sanitizers.stdout.readline(), "running\n")
        self.assertEqual(self.check(minutes=0.5).communicate(timeout=60)[0].splitlines()[-1], "in")
        self.assertEqual((sanitizers.communicate(timeout=60)[0], sanitizers.returncode), ("ended\n", 143))
        self.assertRegex(told.read_text(), r"^gave way to process \d+ in ")
        # One that gives way takes nobody's place.
        holder = self.holder()
        self.assertIn("FAIL  busy", self.check(minutes=0.02, more={"CLAWBAN_CHECK_GIVES_WAY": str(told) + "2"}).communicate(timeout=60)[0])
        self.assertIsNone(holder.poll())

    def test_a_check_from_before_there_were_places_takes_the_first(self):
        old = "import fcntl, os, sys, time; f = os.open(sys.argv[1], os.O_RDWR | os.O_CREAT); fcntl.lockf(f, fcntl.LOCK_EX); print('has it', flush=True); time.sleep(30)"
        old = subprocess.Popen([sys.executable, "-c", old, str(self.locks / "check.lock")], stdout=subprocess.PIPE, text=True)
        self.addCleanup(old.stdout.close)
        self.addCleanup(old.wait)
        self.addCleanup(old.kill)
        self.assertEqual(old.stdout.readline(), "has it\n")
        self.holder(2)
        self.waits(self.check(many=2))

    def test_a_lock_that_is_opened_as_file_9_is_kept_as_well(self):
        self.holder(first="import os; [os.dup2(0, n) for n in range(3, 9)]")
        second = self.check()
        self.assertIn("for a Blood check, taken by process", second.stdout.readline())
        self.waits(second)

    def test_the_place_of_a_killed_check_is_free_though_its_child_lives(self):
        first = self.holder()
        first.kill()
        first.wait()
        self.assertEqual(self.check().stdout.readline(), "in\n")

    def test_waiting_ends(self):
        self.holder()
        self.assertIn("FAIL  busy: waited 0.01 minutes for one of the 1 places for a Blood check, taken by process", self.check(minutes=0.01).communicate(timeout=60)[0])

    def test_what_it_starts_can_do_without_the_lock_and_it_keeps_it(self):
        first = self.check("/bin/bash", "-c", "[ -e /dev/fd/9 ] && bash -c '[ -e /dev/fd/9 ] || echo closed' 9>&-; read -r _ < <(sleep 5)")
        self.assertEqual(first.stdout.readline(), "closed\n")
        self.assertIn("FAIL  busy", self.check(minutes=0.01).communicate(timeout=60)[0])

    def test_it_runs_under_nice(self):
        nice = self.check("/bin/bash", "-c", "ps -o nice= -p $$").stdout.readline()
        self.assertEqual(int(nice), max(os.nice(0), 5))
        # Already niced to 5 or higher: never stacks toward 19/20.
        stacked = self.start("placed(*command, locks=locks, many=1, minutes=1)", "/bin/bash", "-c", "ps -o nice= -p $$", first="import os; os.nice(max(0, 10 - os.nice(0)))").stdout.readline()
        self.assertEqual(int(stacked), max(os.nice(0), 10))

    def test_there_are_two_places_at_least_and_what_is_short_decides(self):
        roomy = facts.MEMORY_FOR_OTHERS + 99 * facts.MEMORY_EACH
        self.assertEqual([facts.places(4, 8), facts.places(99 * facts.CORES_EACH, 8), facts.places(4, roomy)], [2, 2, 2])
        self.assertEqual([facts.places(5 * facts.CORES_EACH, roomy), facts.places(5 * facts.CORES_EACH - 1, roomy)], [5, 4])
        self.assertEqual(facts.places(99 * facts.CORES_EACH, facts.MEMORY_FOR_OTHERS + 3 * facts.MEMORY_EACH), 3)
        self.assertGreaterEqual(facts.places(), 2)

    def test_a_mac_can_say_how_many_places_it_has(self):
        said = self.locks / "places"
        self.assertEqual(facts.places_for(self.locks, {}), facts.places())
        said.write_text("12\n")
        self.assertEqual(facts.places_for(self.locks, {}), 12)
        said.write_text(" 1 \nfor a while\n")
        self.assertEqual(facts.places_for(self.locks, {}), 1)
        self.assertEqual(facts.places_for(self.locks, {"CLAWBAN_CHECK_PLACES": " 7 "}), 7)
        with mock.patch.dict(os.environ, CLAWBAN_CHECK_PLACES="5"):
            self.assertEqual(facts.places_for(self.locks), 5)

    def test_what_is_no_number_of_places_is_passed_over(self):
        said = self.locks / "places"
        for wrong in "", " \n", "0", "-3", "2.5", "many":
            with self.subTest(wrong=wrong):
                said.write_text("4")
                self.assertEqual(facts.places_for(self.locks, {"CLAWBAN_CHECK_PLACES": wrong}), 4)
                said.write_text(wrong)
                self.assertEqual(facts.places_for(self.locks, {"CLAWBAN_CHECK_PLACES": wrong}), facts.places())
        said.write_bytes(b"\xff\xfe")
        self.assertEqual(facts.places_for(self.locks, {}), facts.places())
        said.unlink()
        said.mkdir()
        self.assertEqual(facts.places_for(self.locks, {}), facts.places())

    def test_checks_go_by_what_the_mac_says(self):
        (self.locks / "places").write_text("4\n")
        for _ in range(4):
            self.holder(None)
        self.assertIn("for one of the 4 places for a Blood check", self.check(many=None, minutes=0.01).communicate(timeout=60)[0])
        self.assertEqual(self.check(many=None, places="5").stdout.readline(), "in\n")


REAL_WORLD = proofs.world


class Proofs(unittest.TestCase):
    """What a green check leaves for the release check, in a made-up repo with a folder of proofs of its own."""
    CHOSEN = "note x\nrun check\nrun lint\nrun build\nrun publishing\nrun pack\nrun recover\nleft test: why"
    ALL = {*proofs.WHOLE, *proofs.READS}

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.at = pathlib.Path(folder.name).resolve()
        self.repo = self.at / "repo"
        package = lambda name, *deps: f'Package {{ name: "{name}", deps: [{", ".join(f"""Dep {{ name: "{one}" }}""" for one in deps)}] }}\n'
        self.write({"blood/workspace.blood": 'toolchain: "1", members: ["mac", "files", "recover", "recover/beside", "scripts/recover/trial"]\n', "blood/package.lock": "", ".gitignore": "build/\n", "blood/.gitignore": "/build/\n",
                    "blood/mac/package.blood": package("mac", "files"), "blood/mac/main.blood": "", "blood/files/package.blood": package("files"), "blood/files/folder.blood": "",
                    "blood/recover/package.blood": package("recover", "files"), "blood/recover/guard.blood": "", "blood/recover/beside/package.blood": package("recover.beside", "recover"),
                    "blood/scripts/recover/trial/package.blood": package("recover.trial", "recover"), "blood/scripts/recover/check.sh": "", "blood/scripts/pack/check.sh": "", "blood/pack/pack.sh": "", "blood/data/engine.blood": "",
                    "blood/scripts/check.sh": "", "blood/scripts/facts.py": "", "blood/scripts/proofs.py": "", "blood/scripts/other.py": "", ".github/workflows/ci.yml": "", "scripts/ci.sh": "", "docs/a.md": ""})
        self.git("init", "-q", "-b", "main")
        self.commit({})
        self.world = ["blood 1", "macOS 1", "clang 1", "SDK 1"]
        for one in (mock.patch.object(facts, "ROOT", self.repo / "blood"), mock.patch.object(proofs, "AT", self.at / "proofs"), mock.patch.object(proofs, "world", lambda: self.world),
                    mock.patch.dict(os.environ, {"CLAWBAN_PROOFS": "1", "GITHUB_RUN_ID": "77"})):
            one.start()
            self.addCleanup(one.stop)

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@example.com", "-c", "commit.gpgsign=false", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, files):
        for name, text in files.items():
            at = self.repo / name
            at.parent.mkdir(parents=True, exist_ok=True)
            at.write_text(text)

    def commit(self, files):
        self.write(files)
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "Change")

    def keep(self, *steps):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            proofs.keep(proofs.keys(), *(steps or self.ALL))
        return out.getvalue()

    def left(self):
        """What a release's check leaves out here as proven."""
        lines = proofs.less(self.CHOSEN, proofs.keys()).splitlines()
        left = {line[5:].partition(":")[0]: line for line in lines if line.startswith("left ") and line != "left test: why"}
        # The rest stands as it was, and a step is either run or left.
        self.assertEqual([line for line in lines if not line.startswith("left ") or line == "left test: why"], [line for line in self.CHOSEN.splitlines() if line[4:] not in left])
        return left

    def test_what_was_green_on_this_very_tree_is_left_and_the_log_says_why(self):
        self.assertEqual(self.left(), {})
        said = self.keep()
        tree = self.git("rev-parse", "HEAD^{tree}")
        self.assertIn(f"proven for tree {tree[:10]}: ", said)
        # Another commit with the same tree, as a merge of what was checked makes one.
        self.commit({})
        left = self.left()
        self.assertEqual(set(left), self.ALL)
        for step, line in left.items():
            self.assertRegex(line, rf"^left {step}: it was green on this very tree {tree[:10]}, \d+ s ago, in run 77$")

    def test_only_the_steps_that_were_right_are_proven(self):
        self.keep("check", "guard", "test", "nonsense")
        self.assertEqual(set(self.left()), {"check", "guard"})
        proofs.drop(proofs.keys(), "check", "test")
        self.assertEqual(set(self.left()), {"guard"})

    def test_on_another_tree_only_what_reads_nothing_that_changed_is_left(self):
        self.keep()
        small = {"publishing", "pack", "recover"}
        for name, left in {
            "docs/a.md": small, "blood/mac/main.blood": {"publishing", "pack"},
            "scripts/ci.sh": {"pack", "recover"}, ".github/workflows/ci.yml": {"pack", "recover"}, "blood/scripts/other.py": {"pack"}, ".gitignore": {"pack", "recover"},
            "blood/scripts/pack/check.sh": set(), "blood/pack/pack.sh": set(), "blood/data/engine.blood": {"publishing"}, "blood/recover/guard.blood": {"publishing", "pack"}, "blood/scripts/recover/check.sh": {"pack"},
            # A new file: the plan tests ask which there are.
            "blood/mac/new.blood": {"pack"}, "blood/mac/package.blood": {"pack"}, "blood/workspace.blood": {"pack"},
            # How the steps are run: everything.
            **{one: set() for one in proofs.HOW},
        }.items():
            with self.subTest(name=name):
                before = self.git("rev-parse", "HEAD")
                text = (self.repo / name).read_text() if (self.repo / name).exists() else ""
                self.commit({name: text + "// changed\n"})
                found = self.left()
                self.assertEqual(set(found), left)
                self.assertTrue(all("nothing that it reads changed since it was green on tree " in line for line in found.values()))
                self.git("reset", "-q", "--hard", before)
        self.assertEqual(set(self.left()), self.ALL)

    def test_a_file_that_is_gone_or_runs_differently_is_a_change_too(self):
        self.keep()
        before = self.git("rev-parse", "HEAD")
        (self.repo / "blood/scripts/pack/check.sh").chmod(0o755)
        self.commit({})
        self.assertEqual(self.left(), {})
        self.git("reset", "-q", "--hard", before)
        self.git("rm", "-q", "scripts/ci.sh")
        self.commit({"scripts/new.sh": ""})
        self.assertEqual(set(self.left()), {"pack", "recover"})
        # A place that a step reads and that isn't there: nothing can be told.
        self.git("rm", "-q", "-r", "blood/pack")
        self.commit({})
        with self.assertRaisesRegex(ValueError, "blood/pack, which isn't there"):
            proofs.keys()

    def test_another_blood_macos_or_clang_proves_nothing(self):
        self.keep()
        for n in range(4):
            with self.subTest(n=n), mock.patch.object(self, "world", [*self.world[:n], "another", *self.world[n + 1:]]):
                self.assertEqual(self.left(), {})
        self.assertEqual(set(self.left()), self.ALL)

    def told(self, **stubs):
        """The real world() with these programs as stand-ins, NAME=BASH, before the Mac's own."""
        for name, text in stubs.items():
            self.write({f"../stubs/{name}": f"#!/bin/bash\n{text}\n"})
            (self.at / "stubs" / name).chmod(0o755)
        with mock.patch.dict(os.environ, {"PATH": f"{self.at / 'stubs'}:{os.environ['PATH']}"}):
            return REAL_WORLD()

    def test_the_sdk_is_the_one_that_clang_names_and_what_cant_be_told_is_named_without_a_path(self):
        version = "[ $1 != --version ] || echo clang 1"
        good = {"blood": "echo blood 1", "sw_vers": "echo 26A1", "xcrun": "exit 1",
                "clang": """if [ $1 = --version ]; then echo clang 1; echo /a/path; else echo ' "-target-sdk-version=26.5" "-isysroot" "/a/path"' >&2; fi"""}
        # xcrun fails without --sdk on the build Mac, and isn't asked when clang tells.
        self.assertEqual(self.told(**good), ["blood 1", "26A1", "clang 1", "26.5"])
        self.assertEqual(self.told(**{**good, "clang": version, "xcrun": '[ "$*" = "--sdk macosx --show-sdk-version" ] && echo 27.0'}), ["blood 1", "26A1", "clang 1", "27.0"])
        for stubs, says in (({"clang": version}, "SDK (xcrun ended with 1)"), ({"clang": version, "xcrun": ":"}, "SDK (it says nothing)"),
                            ({"clang": "echo /a/path >&2; exit 3"}, "clang (clang ended with 3), SDK (clang ended with 3)"),
                            ({"blood": "exit 2"}, "Blood (blood ended with 2)"), ({"sw_vers": ":"}, "macOS (it says nothing)")):
            with self.subTest(says=says), self.assertRaises(ValueError) as error:
                self.told(**{**good, **stubs})
            self.assertEqual(str(error.exception), f"can't be told: {says}")

    def test_on_this_mac_all_four_can_be_told(self):
        # Where this fails, no check leaves a proof, and every release runs everything. Only Blood is a stand-in.
        self.assertRegex("|".join(self.told(blood="echo blood 1")), r"^blood 1\|\w+\|.*clang.*\|[0-9]+(\.[0-9]+)*$")

    def test_a_missing_damaged_old_or_foreign_proof_counts_for_nothing(self):
        mine = proofs.keys()
        at = proofs.AT / f"check-{mine['keys']['check']}"
        now = int(time.time())
        self.keep()
        right = at.read_text()
        good = lambda: json.loads(right)
        def says(text):
            return lambda: at.write_text(text if isinstance(text, str) else json.dumps(text(good())))
        for what, does in {
            "missing": lambda: at.unlink(), "empty": says(""), "cut off": lambda: at.write_text(at.read_text()[:-9]), "no text": lambda: at.write_bytes(b"\xff\xfe"), "a list": says("[]"), "a number": says("7"),
            "of another step": says(lambda one: {**one, "step": "lint"}), "of another key": says(lambda one: {**one, "key": "0" * 64}), "no tree": says(lambda one: {**one, "tree": "x"}), "a tree of no text": says(lambda one: {**one, "tree": 7}),
            "more in it": says(lambda one: {**one, "more": 1}), "less in it": says(lambda one: {k: v for k, v in one.items() if k != "at"}), "a run that is no number": says(lambda one: {**one, "run": "::error::x"}),
            "too old": says(lambda one: {**one, "at": now - proofs.DAYS * 86400 - 5}), "from tomorrow": says(lambda one: {**one, "at": now + 86400}), "a time of no number": says(lambda one: {**one, "at": True}),
            "others may write it": lambda: at.chmod(0o666), "a folder": lambda: (at.unlink(), at.mkdir()), "a link": lambda: (at.rename(self.at / "elsewhere"), at.symlink_to(self.at / "elsewhere")),
        }.items():
            with self.subTest(what=what):
                at.write_text(right)
                at.chmod(0o600)
                self.assertIsNotNone(proofs.proof("check", mine["keys"]["check"]))
                does()
                self.assertIsNone(proofs.proof("check", mine["keys"]["check"]))
                if at.is_dir() and not at.is_symlink():
                    at.rmdir()
                elif at.is_symlink():
                    at.unlink()
        # The others still count.
        self.assertEqual(set(self.left()), self.ALL - {"check"})
        self.keep()
        proofs.AT.chmod(0o777)
        self.assertEqual(self.left(), {})
        with self.assertRaisesRegex(ValueError, "isn't this user's alone"):
            self.keep()

    def test_what_is_not_committed_has_no_proof_and_neither_has_what_changed_meanwhile(self):
        self.keep("check")
        mine = proofs.keys()
        for name in "docs/a.md", "blood/new.blood", "scripts/new.sh", ".github/new.yml":
            with self.subTest(name=name):
                self.write({name: "new"})
                with self.assertRaisesRegex(ValueError, "not all that is here is committed"):
                    proofs.keys()
                with self.assertRaises(ValueError):
                    proofs.keep(mine, "lint")
                self.git("reset", "-q", "--hard")
                self.git("clean", "-fdq")
        # What git ignores, and what lies where nothing reads.
        self.write({"blood/build/x": "", "left.txt": ""})
        self.assertEqual(set(self.left()), {"check"})
        self.commit({"docs/a.md": "other"})
        with self.assertRaisesRegex(ValueError, "changed during the check"):
            proofs.keep(mine, "lint")

    def test_old_proofs_go_and_nothing_else_in_there(self):
        self.keep("check")
        old, other, fresh = proofs.AT / f"lint-{'0' * 64}", proofs.AT / "notes", proofs.AT / f"lint-{'1' * 64}"
        for one in old, other, fresh:
            one.write_text("")
        for one in old, other:
            os.utime(one, (1, 1))
        self.keep("guard")
        self.assertEqual((old.exists(), other.exists(), fresh.exists()), (False, True, True))

    def test_without_the_switch_or_with_an_error_there_are_none(self):
        self.keep()
        with contextlib.redirect_stdout(io.StringIO()) as out, contextlib.redirect_stderr(io.StringIO()) as err:
            for switch in "", "0", "yes":
                with mock.patch.dict(os.environ, {"CLAWBAN_PROOFS": switch}):
                    self.assertEqual([proofs.main(one, "{}") for one in ("keys", "left", "light", "keep", "drop")], [1] * 5)
            self.assertEqual((out.getvalue(), err.getvalue()), ("", ""))
            with mock.patch.object(proofs, "world", side_effect=OSError("no clang")):
                self.assertEqual((proofs.main("keys"), proofs.main("light", "--release")), (1, 1))
            self.assertEqual(proofs.main("keep", "not JSON", "check"), 1)
        self.assertEqual(out.getvalue(), "")
        self.assertIn("note  no proofs: OSError: no clang", err.getvalue())

    def test_the_real_steps_that_a_release_runs_are_all_known_and_what_they_read_is_there(self):
        # What a release's check runs, and nothing that it leaves to others.
        self.assertEqual(self.ALL, {"deps", "map", "guard", "check", "lint", "build", *facts.FOR_A_RELEASE})
        root = pathlib.Path(proofs.__file__).resolve().parents[2]
        for one in (*proofs.HOW, *(place for places in proofs.READS.values() for place in places)):
            self.assertTrue((root / one).exists(), one)

    def real(self, *args, **more):
        """The real check.sh, facts.py and proofs.py in the made-up repo. Blood and the steps are stand-ins that note that they ran. Gives its code, its output and the steps."""
        calls = self.at / "calls"
        calls.write_text("")
        path = f"{self.at / 'bin'}:{os.environ['PATH']}"
        env = {**{k: v for k, v in os.environ.items() if not k.startswith(("CLAWBAN_", "GITHUB_"))}, "HOME": str(self.at / "home"), "PATH": path, "CALLS": str(calls), "CLAWBAN_PROOFS": "1", "CLAWBAN_CHECK_PLACES": "1", "GITHUB_RUN_ID": "78", **more}
        done = subprocess.run([self.repo / "blood/scripts/check.sh", *args], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=120)
        return done.returncode, done.stdout, set(calls.read_text().split())

    def test_the_real_check_leaves_proofs_when_it_is_green_and_a_release_goes_by_them(self):
        scripts = pathlib.Path(proofs.__file__).resolve().parent
        note = lambda name, more="": f'#!/bin/bash\n[[ " $FAIL " != *" {name} "* ]] || exit 1\necho {name} >>"$CALLS"\n{more}'
        # What needs the real repo or takes long says nothing here.
        quick = "deps = test_map = pace = others = lambda *_: []\ndef lint():\n    sys.stdin.read()\n    return []\ndef build(*args):\n    open(os.environ['CALLS'], 'a').write(''.join(f'build-{one}\\n' for one in args))\n    return []\n"
        real = (scripts / "facts.py").read_text().replace('\nif __name__ == "__main__":', f'\n{quick}\nif __name__ == "__main__":')
        wanted = re.search(r'(?m)^WANTED="(.*)"$', (scripts / "check.sh").read_text())[1]
        steps = {**{f"blood/scripts/{one}": note("guard") for one in ("grouped_tests.py", "facts_tests.py", "workshop/facts_tests.py")}, "blood/scripts/grouped.py": note("test"),
                 **{f"blood/scripts/pack/{one}": note("publishing") for one in ("workflow_tests.rb", "signing_tests.rb", "plan_tests.sh", "tools_tests.sh", "publish_tests.sh")},
                 "blood/scripts/pack/check.sh": note("pack"), "blood/scripts/recover/check.sh": note("recover"), "blood/pack/sparkle.sh": "#!/bin/bash\n",
                 "blood/scripts/check.sh": (scripts / "check.sh").read_text(), "blood/scripts/facts.py": real, "blood/scripts/proofs.py": (scripts / "proofs.py").read_text(), "blood/scripts/not-on-27.txt": ""}
        # `mac` is built in a release's check, and its change runs `build` in a PR's.
        self.write({**steps, "../bin/blood": f'#!/bin/bash\n[ "$1" != --version ] || {{ echo "{wanted}(made up)"; exit; }}\nverb=""; for a in "$@"; do case "$a" in check|lint) verb="$a" ;; esac; done\n[[ " $FAIL " != *" $verb "* ]] || exit 1\necho "blood-$verb" >>"$CALLS"\n',
                    "../bin/top": "#!/bin/bash\necho 'CPU usage: 1% user, 1% sys, 98% idle'\n"})
        for one in (*steps, "../bin/blood", "../bin/top"):
            (self.repo / one).chmod(0o755)
        (self.at / "home").mkdir()
        self.commit({})
        base = self.git("rev-parse", "HEAD")
        self.commit({"blood/mac/main.blood": "new\n"})
        everything = {"guard", "blood-check", "blood-lint", "build-build", "build-recover", "publishing", "pack", "recover"}
        proven = {"guard", "blood-check", "blood-lint", "build-build"}
        small = "no place needed"
        # A red check of a PR proves nothing, not even its steps that were right.
        code, said, ran = self.real("--base", base, FAIL="check")
        self.assertEqual((code, "FAIL  check" in said, "proven for tree" in said), (1, True, False), said)
        folder = self.at / "home/Library/Caches/clawban-blood-trials/proofs"
        self.assertFalse(folder.exists())
        # A PR that changes no script runs only those of guard's tests that read the tree: that proves no guard.
        code, said, ran = self.real("--base", base, FAIL="")
        self.assertEqual((code, "ok    tree: " in said, "ok    guard: " in said), (0, True, False), said)
        self.assertRegex(said, r"proven for tree [0-9a-f]{10}: deps map check lint build\n")
        # With a script that changed, all of guard.
        self.commit({"blood/scripts/notes.txt": "new\n"})
        code, said, ran = self.real("--base", base, FAIL="")
        self.assertEqual((code, ran), (0, proven | {"test"} if "test" in ran else proven), said)
        self.assertRegex(said, r"proven for tree [0-9a-f]{10}: deps map guard check lint build\n")
        # The merge has that tree. The release runs only what the PR's check left to it, without waiting for the place that somebody has.
        self.git("commit", "-q", "--allow-empty", "-m", "Merge")
        code, said, ran = self.real("--release", FAIL="", CLAWBAN_PROOFS="")
        self.assertEqual((code, ran, small in said), (0, everything, False), said)
        code, said, ran = self.real("--release", FAIL="pack")
        self.assertEqual((code, ran, small in said), (1, everything - proven - {"pack"}, True), said)
        code, said, ran = self.real("--release", FAIL="")
        self.assertEqual((code, ran, small in said), (0, everything - proven, True), said)
        for step in "deps", "map", "guard", "check", "lint", "build":
            self.assertRegex(said, rf"(?m)^left {step}: it was green on this very tree [0-9a-f]{{10}}, .* ago, in run 78$")
        # Run again, there is nothing left to do.
        self.assertEqual(self.real("--release", FAIL="")[::2], (0, set()))
        # A docs-only merge is another tree, so all but the three runs, and has to have a place.
        self.commit({"docs/a.md": "new"})
        code, said, ran = self.real("--release", FAIL="")
        self.assertEqual((code, ran, small in said), (0, proven, False), said)
        self.assertIn("left recover: nothing that it reads changed since it was green on tree ", said)
        # A damaged proof, and changed scripts of the steps.
        for one in folder.glob("guard-*"):
            one.write_text("{")
        self.assertEqual(self.real("--release", FAIL="")[::2], (0, {"guard"}))
        self.commit({"blood/scripts/check.sh": steps["blood/scripts/check.sh"] + "# changed\n"})
        code, said, ran = self.real("--release", FAIL="")
        self.assertEqual((code, ran, small in said), (0, everything, False), said)


class Quiet(Locks):
    BESIDE, QUIET = "beside(*command, locks=locks)", "quiet({}, *command, locks=locks)"

    def test_steps_of_several_checks_go_beside_each_other(self):
        self.owner(self.BESIDE)
        self.assertEqual(self.start(self.BESIDE, "/bin/echo", "in").stdout.readline(), "in\n")

    def test_a_second_run_waits_for_what_is_going_and_the_next_step_waits_for_it(self):
        going = self.owner(self.BESIDE)
        again = self.start(self.QUIET.format(60), "/bin/bash", "-c", "echo in; sleep 2")
        self.waits(again)
        late = self.start(self.BESIDE, "/bin/echo", "in")
        self.waits(late)
        self.assertIsNone(again.poll())
        going.child()
        self.assertEqual(again.stdout.readline(), "in\n")
        self.assertIsNone(late.poll())
        self.assertEqual((late.stdout.readline(), again.wait(60)), ("in\n", 0))

    def test_two_second_runs_go_one_after_the_other(self):
        first = self.owner(self.QUIET.format(60))
        second = self.start(self.QUIET.format(60), "/bin/echo", "in")
        self.waits(second)
        first.child()
        self.assertEqual(second.stdout.readline(), "in\n")

    def test_waiting_ends_and_then_nothing_waits_for_it(self):
        going = self.owner(self.BESIDE)
        self.assertEqual(self.start(self.QUIET.format(0), "/bin/echo", "in").communicate(timeout=60)[0], "FAIL  not repeated in time: another Blood check still builds or tests\n")
        self.assertEqual(self.start(self.BESIDE, "/bin/echo", "in").stdout.readline(), "in\n")
        # One that is killed leaves nothing locked, though its child lives.
        going.kill()
        going.wait()
        self.assertEqual(self.start(self.QUIET.format(5), "/bin/echo", "in").stdout.readline(), "in\n")

    def test_what_they_run_has_no_lock_and_its_end_is_theirs(self):
        for call in self.BESIDE, self.QUIET.format(5):
            for ends, code in (("exit 75", 75), ("exit 0", 0), ("kill -9 $$", 137)):
                with self.subTest(call=call, ends=ends):
                    one = self.start(call, "/bin/bash", "-c", "for n in 3 4 5 6 7 8 9; do [ ! -e /dev/fd/$n ] || echo $n; done; " + ends)
                    self.assertEqual((one.communicate(timeout=60)[0], one.returncode), ("", code))

    def test_a_step_that_is_a_function_gets_what_it_needs_and_ends_as_it_did(self):
        line = next(line for line in (facts.ROOT / "scripts/check.sh").read_text().splitlines() if line.startswith("beside() "))
        with tempfile.TemporaryDirectory() as folder:
            program(pathlib.Path(folder, "scripts/facts.py"), '#!/bin/bash\n[ "$1" = beside ] && shift && exec "$@"\n')
            # Also `timed`, for its parts' times: publishing has them.
            done = subprocess.run(["/bin/bash", "-c", f'logs=there; shows() {{ echo "$1 $logs"; }}; timed() {{ echo "timed $1"; }}; hands() {{ shows it; timed part; return 75; }}\n{line}\nbeside hands'],
                                  cwd=folder, capture_output=True, text=True)
        self.assertEqual((done.returncode, done.stdout, done.stderr), (75, "it there\ntimed part\n", ""))

    def test_every_step_that_keeps_the_mac_busy_stands_behind_it(self):
        script = (facts.ROOT / "scripts/check.sh").read_text()
        for step in "hands beside hands", "publishing beside publishing", "box scripts/facts.py beside scripts/drive/box_tests.sh", "pack scripts/facts.py beside scripts/pack/check.sh", '$name scripts/facts.py beside "scripts/$name/check.sh" --built':
            self.assertIn(f"some {step}", script)
        ours = [line for line in script.splitlines() if re.search(r"\bblood --db|scripts/(grouped|facts)\.py (\$|tests|build|--again)", line) and not line.startswith("#")]
        self.assertEqual(len(ours), 6)
        self.assertEqual([line for line in ours if not re.search(r"facts\.py beside (blood --db|scripts/)|quiet scripts/grouped\.py --again", line)], [])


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
                            ("ui.Style { overlay: true, blocks_input: false }", False), ("kit.sheet(mut v, key)", False),
                            ("pub fn a() {\n    kit.sheet(mut v, key)\n}\npriv fn b() {\n    ui.Style { overlay: true, blocks_input: true }\n}\n", True),
                            ("pub fn a() {\n    kit.sheet(mut v, key)\n}\n@inline\npriv fn b() {\n    ui.Style { overlay: true, blocks_input: true }\n}\n", True),
                            ("pub fn a() {\n    ui.Style { overlay: true, blocks_input: true }\n    kit.sheet(mut v, key)\n}\npriv fn b() {\n    ui.Style { overlay: true, blocks_input: false }\n}\n", False)):
            with self.subTest(text=text):
                self.assertEqual(facts.unseen_sheet(text), found)

    def test_a_script_in_a_page_that_counts_as_a_press_is_found(self):
        ours = (facts.ROOT / "shell/native/page.m").read_text()
        after = "    [page callAsyncJavaScript:MEASURE arguments:@{} inFrame:nil];"
        for text, found in ((ours, False), ("shell_page_run(page, world, MEASURE, @[], nil);", False), (after, True), (ours + after, True),
                            (after + ours, True), ("[page evaluateJavaScript:js completionHandler:nil];", True), ("[page _evaluateJavaScript:js];", True)):
            with self.subTest(text=text[-60:]):
                self.assertEqual(facts.runs_as_press(text), found)

    def test_reserved_slot_ranges_match_and_stay_disjoint(self):
        good = {
            "kit/composer/view.blood": "pub const DROPS: u32 = 0x4000_0000\n",
            "kit/moving.blood": "pub const MOVING_SLOTS: u32 = 0x8000_0000\n",
            "shell/native/shell.h": "enum : uint32_t { DROP_SLOTS = 0x40000000, MOVING_SLOTS = 0x80000000 };\n",
        }
        self.assertEqual(facts.slot_ranges(good), [])
        self.assertIn("overlaps", " ".join(facts.slot_ranges({**good, "kit/composer/view.blood": "pub const DROPS: u32 = 0x8000_0000\n", "shell/native/shell.h": "enum : uint32_t { DROP_SLOTS = 0x80000000, MOVING_SLOTS = 0x80000000 };\n"})))
        self.assertIn("DROP_SLOTS", " ".join(facts.slot_ranges({**good, "kit/composer/view.blood": "pub const DROPS: u32 = 0x2000_0000\n"})))

    def test_file_system_representation_is_banned_in_native_code(self):
        for text, found in (
            ("const char *p = path.fileSystemRepresentation;", True),
            ("const char *p = [url fileSystemRepresentation];", True),
            ("// path.fileSystemRepresentation throws", False),
            ("/* url.fileSystemRepresentation */", False),
            ("[url getFileSystemRepresentation:buf maxLength:sizeof buf];", False),
        ):
            with self.subTest(text=text):
                self.assertEqual(facts.unsafe_fs_rep(text), found)

    def test_motion_enum_and_tone_count_match_shell_header(self):
        real = {f: (facts.ROOT / f).read_text() for f in ("kit/moving.blood", "kit/theme/tones.blood", "shell/native/shell.h")}
        self.assertEqual(facts.motion_abi(real), [])
        # Shifted variant ordinal in Motion is caught.
        shifted = {**real, "kit/moving.blood": real["kit/moving.blood"].replace("    Claw\n", "    Claw\n    Extra\n")}
        self.assertTrue(any("WAVE_LISTENS" in err for err in facts.motion_abi(shifted)), facts.motion_abi(shifted))
        # Tone count > 256 is caught.
        too_many = {**real, "kit/theme/tones.blood": "pub enum Tone {\n" + "\n".join(f"    T{i}" for i in range(257)) + "\n}\n"}
        self.assertTrue(any("257 Tone variants" in err for err in facts.motion_abi(too_many)), facts.motion_abi(too_many))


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
                with mock.patch.object(facts, "PROGRAMS", {"both": ("up:one", "low:two"), "first": ("up:one",)}):
                    self.assertEqual([len(facts.build(*args)) for args in (["--built", "both"], ["--built", "first"], ["first", "both"], ["--built", "both"])], [1, 0, 0, 0])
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
    def found(self, *names, severity="advice", accepted=()):
        """What it says when lint has a finding in each of these, with one package in the top folder, one below it and one under scripts/."""
        findings = [{"def_name": name, "rule": "sleep_in_test", "message": "it sleeps", "severity": severity} for name in names]
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            (root / "AGENTS.md").write_text("| `web` | none | yes |\n| `sites.web` | none | yes |\n| `webtest` | `web` | yes |\n")
            for place, name in (("web", "web"), ("sites/web", "sites.web"), ("scripts/web", "webtest")):
                (root / place).mkdir(parents=True)
                (root / place / "package.blood").write_text(f'Package {{ name: "{name}" }}')
            with mock.patch.object(facts, "ROOT", root), mock.patch.object(facts, "ACCEPTED", dict.fromkeys(accepted, "why")), mock.patch("sys.stdin", io.StringIO(json.dumps({"findings": findings}))):
                return facts.lint()

    def test_our_packages_are_named_wherever_they_lie_and_blood_s_are_not(self):
        for name in ("web.ask", "sites.web.ask", "webtest.a test: with a. dot"):
            with self.subTest(name=name):
                self.assertEqual(self.found("ui.row", name), [f"{name}: sleep_in_test: it sleeps"])
        self.assertEqual(self.found("ui.row", "website.page", "sites.other.ask"), [])

    def test_a_warning_is_named_even_when_it_is_none_of_ours(self):
        self.assertEqual(self.found("ui.row", severity="warning"), ["ui.row: sleep_in_test: it sleeps"])

    def test_an_accepted_finding_is_left_out_by_its_full_name_and_rule_and_named_once_it_is_gone(self):
        ask, other = ("web.ask", "sleep_in_test"), ("web.ask", "another_rule")
        self.assertEqual(self.found("web.ask", accepted=[ask]), [])
        self.assertEqual(self.found("web.ask", "web.asks", accepted=[ask]), ["web.asks: sleep_in_test: it sleeps"])
        self.assertEqual(len(self.found("web.ask", accepted=[other])), 2)
        self.assertIn("web.ask", self.found("ui.row", accepted=[ask])[0])
        # Lint fails for a warning, and an accepted finding of ours doesn't hide which.
        self.assertEqual(self.found("web.ask", "ui.row", severity="warning", accepted=[ask]), ["ui.row: sleep_in_test: it sleeps"])

    def test_no_findings_at_all_is_not_a_pass(self):
        for said in ["{}", '{"findings": [], "errors": 1}']:
            with mock.patch("sys.stdin", io.StringIO(said)):
                self.assertEqual(facts.lint(), ["blood lint gave no findings; see check"])


class Cones(unittest.TestCase):
    """When a PR's check runs all the tests that it reaches, and not only those whose cone isn't main's: in a made-up repository."""

    def test_only_blood_code_and_docs_let_a_check_go_by_cones_and_anything_else_runs_all(self):
        with tempfile.TemporaryDirectory() as folder:
            top = pathlib.Path(folder)
            git = lambda *args: subprocess.run(["git", *args], cwd=top, check=True, capture_output=True, text=True)
            git("init", "-q", "-b", "main")
            files = {"blood/workspace.blood": 'Workspace { toolchain: "0.0.30" members: ["a", "b"] }\n', "blood/a/package.blood": 'Package { name: "a" }\n', "blood/a/a.blood": "namespace a\n",
                     "blood/a/a_tests.blood": "namespace a\n", "blood/a/native/x.m": "int x;\n", "blood/b/package.blood": 'Package { name: "b" }\n', "blood/b/native/y.m": "int y;\n",
                     "blood/ios/app/PageView.h": "// h\n", "blood/pack/toolchain.sh": "#!/bin/bash\n", "blood/pack/info.sh": "#!/bin/bash\n",
                     "blood/package.lock": "Lock {}\n", "blood/scripts/s.py": "", "project.yml": "", ".clawban/workshop.json": "{}\n",
                     "docs/d.md": "", "README.md": "", "blood/docs/notes.md": "", "blood/AGENTS.md": "", "blood/PLAN.md": "", "blood/tables/generated/t.md": ""}
            for f, text in files.items():
                (top / f).parent.mkdir(parents=True, exist_ok=True)
                (top / f).write_text(text)
            git("add", "-A")
            git("-c", "user.name=a", "-c", "user.email=a@example.com", "commit", "-qm", "base")
            git("branch", "base")
            have = {"a": ("a", True, [], []), "b": ("b", True, [], []), "worlds": ("worlds", False, [], []), "store": ("store", False, [], [])}
            with mock.patch.object(facts, "ROOT", top / "blood"):
                for f, scope, says in (
                    ("blood/a/a.blood", None, ""), ("blood/a/a_tests.blood", None, ""), ("docs/d.md", None, ""), ("README.md", None, ""),
                    ("blood/ios/app/PageView.h", None, ""), ("blood/ios/app/PageView.h", ("a",), ""),
                    ("blood/scripts/s.py", None, ""), ("project.yml", None, ""), ("new.txt", None, ""), ("scripts/new.sh", None, ""),
                    ("blood/a/package.blood", None, "a/package.blood changed"), ("blood/a/package.blood", ("a",), "a/package.blood changed"),
                    ("blood/b/package.blood", ("a",), ""), ("blood/b/native/y.m", ("a",), ""),
                    ("blood/workspace.blood", ("a",), "workspace.blood changed"), ("blood/package.lock", ("a",), "package.lock changed"),
                    ("blood/pack/toolchain.sh", ("a",), "pack/toolchain.sh changed"),
                    ("blood/a/native/x.m", None, "a/native/x.m changed, which isn't Blood code: a test may build it, link it or read it"),
                    ("blood/a/new.h", None, "a/new.h changed, which isn't Blood code: a test may build it, link it or read it"),
                    ("blood/pack/info.sh", ("store",), "pack/info.sh changed, which isn't Blood code: a test may build it, link it or read it"),
                    ("blood/pack/info.sh", ("a",), ""),
                    (".clawban/workshop.json", ("worlds",), ".clawban/workshop.json changed, outside blood/: a test may read it"),
                    (".clawban/workshop.json", ("a",), ""),
                    # blood/docs, AGENTS.md and PLAN.md are text (TEXT); another .md in blood/ may be read by a test, as tables.make's test reads tables/generated.
                    ("blood/docs/notes.md", None, ""), ("blood/docs/new.png", None, ""), ("blood/AGENTS.md", None, ""), ("blood/PLAN.md", None, ""),
                    ("blood/tables/generated/t.md", None, "tables/generated/t.md changed, which isn't Blood code: a test may build it, link it or read it"),
                ):
                    with self.subTest(f=f, scope=scope):
                        before = (top / f).read_text() if (top / f).exists() else None
                        (top / f).parent.mkdir(exist_ok=True)
                        (top / f).write_text((before or "") + ("// more\n" if f.endswith(".blood") and "workspace" not in f else " " if "workspace" in f else "more\n"))
                        self.assertEqual(facts.whole_why("base", have, scope=scope), says)
                        (top / f).write_text(before) if before is not None else (top / f).unlink()
                self.assertEqual(facts.whole_why("no-such-base", have), "what changed can't be told")

    def test_check_sh_goes_by_cones_only_in_a_check_that_began_from_mains_database_and_main_keeps_them(self):
        text = (facts.ROOT / "scripts/check.sh").read_text()
        by = "\n".join(line for line in text.splitlines() if line.startswith(("by=", "[ \"${1:-}\" != --base ]", "if [ \"${1:-}\" = --keep ]; then by=")))
        for args, took, wants in (("--base main", "from main's database of 111111111, kept 1 h ago: check", "cone main"), ("", "from main's database of 1", "cone origin/main"),
                                  ("--base main", "from nothing: nothing is kept", " main"), ("--keep", "from main's database of 1", "keep origin/main"), ("--keep", "from nothing: x", "keep origin/main"),
                                  ("--release", "", " origin/main"), ("--all", "", " origin/main")):
            with self.subTest(args=args, took=took):
                said = subprocess.run(["bash", "-uc", f'set -- {args}; took={shlex.quote(took)}\n{by}\necho "$by $base"'], capture_output=True, text=True, check=True).stdout.strip()
                self.assertEqual(said, wants.strip() if wants.startswith(" ") else wants)
        self.assertIn('CLAWBAN_TESTS_BY="${by:-}" CLAWBAN_TESTS_BASE="${base:-origin/main}"', text)
        # What grouped.py says of the cones stands in the log beside the groups, also when the tests passed.
        shown = [line.strip() for line in text.splitlines() if "grep -E '^(group " in line]
        self.assertEqual(len(shown), 2)
        with tempfile.TemporaryDirectory() as folder:
            (pathlib.Path(folder) / "test.log").write_text("left out: 3 tests, as each\nFAIL  a.one\ngroup test-1: 2 test files\nall that is reached runs: why\n4 tests\n")
            for line in shown:
                said = subprocess.run(["bash", "-c", f"logs={shlex.quote(folder)} name=test\n{line}"], capture_output=True, text=True, check=True).stdout
                self.assertEqual(said, "      left out: 3 tests, as each\n      group test-1: 2 test files\n      all that is reached runs: why\n")


# How many processes the tests run in, side by side, when this file is run with no arguments: most of their time they wait for the programs that
# they start, so one after the other they took 100 s with half a core.
PARTS = 6


def worst(codes):
    """What several runs of these tests end with together, as if they were one: 1 when anything was wrong, 75 when nothing was wrong but a time limit."""
    return next((one for one in codes if one not in (0, 75)), 75 if 75 in codes else 0)


def parts(many=PARTS):
    """Every test of this file, with CLAWBAN_GUARD as load_tests reads it, in MANY processes side by side, each every MANY-th one, and what they
    said, part after part, as unittest says it. Its code is worst() of theirs."""
    runs = [subprocess.Popen([sys.executable, __file__], env={**os.environ, "CLAWBAN_FACTS_PART": f"{n}/{many}"}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            for n in range(many)]
    codes, told = [], set()
    for one in runs:
        said, _ = one.communicate()
        # What load_tests says of all of them, each part says: once is enough.
        for line in said.splitlines(keepends=True):
            if line.startswith("tree: "):
                if line in told:
                    continue
                told.add(line)
            sys.stderr.write(line)
        codes.append(one.returncode)
    return worst(codes)


def share(tests, which):
    """Of TESTS, in the same order in each part, the part N/MANY of parts(): every MANY-th one, from the N-th."""
    n, many = map(int, which.split("/"))
    return tests[n::many]


def part(which):
    """The part N/MANY of parts(), run."""
    every = lambda suite: [one for kid in suite for one in (every(kid) if isinstance(kid, unittest.TestSuite) else [kid])]
    tests = every(unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__]))
    return code(unittest.TextTestRunner().run(unittest.TestSuite(share(tests, which))))


if __name__ == "__main__":
    if os.environ.get("CLAWBAN_FACTS_PART"):
        sys.exit(part(os.environ["CLAWBAN_FACTS_PART"]))
    if len(sys.argv) == 1 and PARTS > 1:
        sys.exit(parts())
    sys.exit(code(unittest.main(exit=False).result))
