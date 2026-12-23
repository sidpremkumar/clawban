"""A throwaway git repo and a few helpers for the tests of the release scripts."""
import os
import pathlib
import subprocess
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[3]


def run(*args, env=None, check=True):
    done = subprocess.run([str(a) for a in args], text=True, capture_output=True, env=env, check=False)
    if check and done.returncode != 0:
        raise AssertionError(f"{args} failed ({done.returncode}): {done.stdout}{done.stderr}")
    return done


class RepoTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="clawban-scripts-")
        self.addCleanup(folder.cleanup)
        self.dir = pathlib.Path(folder.name).resolve()
        self.repo = self.dir / "repo"
        self.home = self.dir / "home"
        self.repo.mkdir()
        self.home.mkdir()
        # A home of its own: no real keys, keychain or git settings.
        self.env = {
            "HOME": str(self.home),
            "PATH": os.environ["PATH"],
            "TMPDIR": str(self.dir),
            "GIT_CONFIG_NOSYSTEM": "1",
            "DEVELOPER_DIR": run("/usr/bin/xcode-select", "-p").stdout.strip(),
        }
        if cache := os.environ.get("CLAWBAN_ED25519_CACHE"):
            self.env["CLAWBAN_ED25519_CACHE"] = cache
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "test@clawban.local")
        self.git("config", "user.name", "Clawban Test")

    def git(self, *args):
        return run("git", "-C", self.repo, *args, env=self.env).stdout.strip()

    def commit(self, message, *files):
        for file in files:
            path = self.repo / file
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("a") as out:
                out.write(f"{message}\n")
            self.git("add", file)
        self.git("commit", "-q", "-m", message)
        return self.git("rev-parse", "--short", "HEAD")
