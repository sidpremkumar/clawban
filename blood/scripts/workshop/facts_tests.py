#!/usr/bin/env python3
"""The rules of facts.py for the budget of Workshop and for vendored code. The files are made up."""
import contextlib
import io
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import facts  # noqa: E402


class Lines(unittest.TestCase):
    def test_workshop_budget_is_isolated_from_port_cap_and_excludes_third_party(self):
        with tempfile.TemporaryDirectory() as folder:
            root, said = pathlib.Path(folder), io.StringIO()
            (root / "scripts").mkdir()
            (root / "scripts/budget.txt").write_text("4 20 5\n  a\nW 15 10\n  scripts/workshop\n  third_party\n  workshop\n")
            files = ["a/b.blood", "workshop/c.blood", "scripts/workshop/fixtures/server.py", "third_party/v/lib.c"]
            for name, count in zip(files, (10, 12, 8, 500)):
                p = root / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text("x\n" * count)
            (root / "third_party/v/LICENSE").write_text("MIT\n")
            (root / "third_party/v/UPSTREAM.md").write_text("Pinned: " + "a" * 40 + "\n")
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files, MOST=10), contextlib.redirect_stdout(said):
                self.assertEqual(facts.lines(), [])
            out = said.getvalue()
            self.assertIn("step W: product 12 of 15, 24 characters, tests 8 of 10", out)
            self.assertIn("without proofs/, which step 12 removes: product 10, 20 characters, tests 0", out)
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


if __name__ == "__main__":
    unittest.main()
