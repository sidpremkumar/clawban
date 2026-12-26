#!/usr/bin/env python3
"""The rule of facts.py for vendored code. The files are made up."""
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import facts  # noqa: E402


class Vendored(unittest.TestCase):
    def test_each_has_its_license_and_the_commit_it_was_taken_from(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            at = root / "third_party/v"
            at.mkdir(parents=True)
            files = ["workshop/c.blood", "third_party/README.md", "third_party/v/lib.c"]
            unpinned = "third_party/v: UPSTREAM.md must exist and name a pinned 40-hex commit SHA"
            with mock.patch.multiple(facts, ROOT=root, files=lambda: files):
                self.assertEqual(facts.vendored(), ["third_party/v: missing LICENSE", unpinned])
                (at / "LICENSE").write_text("MIT\n")
                (at / "UPSTREAM.md").write_text("unpinned\n")
                self.assertEqual(facts.vendored(), [unpinned])
                (at / "UPSTREAM.md").write_text("Pinned: " + "a" * 40 + "\n")
                self.assertEqual(facts.vendored(), [])


if __name__ == "__main__":
    unittest.main()
