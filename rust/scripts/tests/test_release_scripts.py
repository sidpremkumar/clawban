"""The Rune release scripts: what they refuse, and what the plans say. `gh` is a fake that logs every call."""
import base64
import json
import os
import re
import shutil
import unittest

from support import ROOT, RepoTest, run

FAKE_GH = """#!/usr/bin/python3 -I
import json, os, shutil, subprocess, sys
folder, args = os.path.dirname(os.path.abspath(__file__)), sys.argv[1:]
with open(folder + "/calls", "a") as log:
    log.write(" ".join(args) + "\\n")
releases = folder + "/releases.json"
def jq(query, file):
    sys.exit(subprocess.run(["/usr/bin/jq", "-r", query, file]).returncode)
if args[0] == "api" and args[1].endswith("/releases/latest"):
    latest = [r for r in json.load(open(releases)) if not r["prerelease"]][0]
    json.dump(latest, open(folder + "/latest.json", "w"))
    jq(args[args.index("--jq") + 1], folder + "/latest.json")
elif args[0] == "api":
    jq(args[args.index("--jq") + 1], releases)
elif args[:2] == ["pr", "list"]:
    jq(args[args.index("--jq") + 1], folder + "/prs.json")
elif args[:2] == ["release", "view"]:
    jq('.[] | select(.tag_name == "%s").body' % args[2], releases)
elif args[:2] == ["release", "download"]:
    for name in ("appcast.xml", "stable.json"):
        shutil.copy(folder + "/" + name, args[args.index("--dir") + 1])
elif args[:2] != ["auth", "status"]:
    sys.exit("unexpected gh " + " ".join(args))
"""


class Scripts(RepoTest):
    """Runs a copy of the scripts inside the throwaway repo."""

    def setUp(self):
        super().setUp()
        for file in ["scripts/ci-release-plan.sh", "scripts/ci-promote-plan.sh", "scripts/ci-ios-plan.sh", "project.yml",
                     "rust/apps/mac/rune.toml", "rust/scripts/ed25519.swift", "rust/scripts/bundle-mac.sh"]:
            (self.repo / file).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / file, self.repo / file)
        shutil.copytree(ROOT / "scripts/rune", self.repo / "scripts/rune")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "Scripts")
        self.gh = self.dir / "gh-bin"
        self.gh.mkdir()
        (self.gh / "gh").write_text(FAKE_GH)
        (self.gh / "gh").chmod(0o755)
        self.releases([])
        self.pull_requests([])
        self.env["PATH"] = f"{self.gh}:{self.env['PATH']}"

    def releases(self, releases):
        (self.gh / "releases.json").write_text(json.dumps(releases))

    def pull_requests(self, prs):
        (self.gh / "prs.json").write_text(json.dumps(prs))

    def calls(self):
        log = self.gh / "calls"
        return log.read_text().splitlines() if log.exists() else []

    def script(self, name, *args, **env):
        return run(self.repo / "scripts" / name, *args, env={**self.env, **env}, check=False)

    def key(self):
        path = self.dir / "manifest.key"
        path.write_text(base64.b64encode(os.urandom(32)).decode() + "\n")
        return path


class Publishing(Scripts):
    def test_a_real_run_with_a_lab_key_refuses_to_start(self):
        done = self.script("rune/publish-update.sh", CLAWBAN_MANIFEST_KEY_FILE=str(self.key()), CLAWBAN_RUNE_RELEASE="1")
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertIn("signed with: lab key", done.stdout)
        self.assertIn("refusing to publish with a lab key", done.stderr)
        self.assertEqual(self.calls(), [])
        self.assertFalse((self.repo / "rust/target").exists(), "nothing was built")

    def test_a_real_run_without_any_key_refuses_to_start(self):
        done = self.script("rune/publish-update.sh", CLAWBAN_RUNE_RELEASE="1")
        self.assertEqual(done.returncode, 1)
        self.assertIn("no manifest key", done.stderr)
        self.assertEqual(self.calls(), [])

    def test_the_release_key_is_named_by_its_fingerprint_and_the_other_guards_still_hold(self):
        key = self.key()
        public = run("swift", self.repo / "rust/scripts/ed25519.swift", "public", key, env=self.env).stdout
        with (self.repo / "scripts/rune/manifest-key.pub").open("a") as file:
            file.write(public)
        done = self.script("rune/publish-update.sh", CLAWBAN_MANIFEST_KEY_FILE=str(key))
        self.assertEqual(done.returncode, 1)
        self.assertRegex(done.stdout, r"signed with: release key SHA256:[0-9a-f]{64}\n")
        self.assertNotIn(key.read_text().strip(), done.stdout + done.stderr)
        self.assertIn("CLAWBAN_RUNE_RELEASE isn't 1", done.stderr)

        done = self.script("rune/publish-update.sh", CLAWBAN_MANIFEST_KEY_FILE=str(key), CLAWBAN_RUNE_RELEASE="1")
        self.assertEqual(done.returncode, 1)
        self.assertIn("no Sparkle key", done.stderr)
        self.assertEqual(self.calls(), [])

    def test_only_a_build_made_to_ship_has_the_installed_apps_identity(self):
        shipped = "com.sidpremkumar.clawban clawban\n"
        lab = "com.sidpremkumar.clawban.runelab clawban-runelab\n"
        for switch, identity in [({}, lab), ({"CLAWBAN_SHIPPED": ""}, lab), ({"CLAWBAN_SHIPPED": "0"}, lab),
                                 ({"CLAWBAN_SHIPPED": "1"}, shipped)]:
            done = run(ROOT / "rust/scripts/bundle-mac.sh", "--identity", env={**self.env, **switch})
            self.assertEqual(done.stdout, identity, switch)


class Workflows(unittest.TestCase):
    """What could publish, read from the workflows themselves."""

    def test_only_the_release_workflow_can_publish_the_mac_app_and_only_from_main(self):
        folder = ROOT / ".github/workflows"
        texts = {path.name: path.read_text() for path in folder.glob("*.yml")}
        self.assertEqual(set(texts), {"ci.yml", "ios.yml", "rune-release.yml"})
        for name, text in texts.items():
            commands = "\n".join(line for line in text.splitlines() if not line.strip().startswith("#"))
            self.assertNotRegex(commands, r"(?<!rune/)(publish-update|promote-release)\.sh", f"{name}: the Swift app's scripts")
            publishes = re.findall(r"scripts/rune/(?:publish-update|promote-release)\.sh(?! --dry-run)", commands)
            self.assertEqual(len(publishes), 2 if name == "rune-release.yml" else 0, name)
            # A fork's code never runs on the build Mac.
            if "pull_request:" in commands:
                self.assertIn("head.repo.full_name == github.repository", commands, name)
        self.assertNotIn("write", re.findall(r"contents: (\w+)", texts["ci.yml"]))
        release = texts["rune-release.yml"]
        self.assertNotIn("pull_request:", release)
        job = release[release.index("\n  release:"):release.index("\n  dry-run:")]
        self.assertIn("github.event_name == 'push' && github.ref == 'refs/heads/main' && vars.CLAWBAN_RUNE_RELEASE == '1'", job)
        self.assertEqual(release.count("contents: write"), 1)
        self.assertIn("contents: write", job)


class Promoting(Scripts):
    def published(self, assets):
        released = self.commit("Released", "rust/a.rs")
        self.commit("Fix <this> & that", "rust/a.rs")
        beta = self.commit("Add more", "rust/a.rs")
        self.releases([
            {"tag_name": "v0.1.9", "draft": False, "prerelease": True, "assets": [{"name": name} for name in assets],
             "body": f"- Add more\n\nBuilt from `{beta}` (build `202612200300`)."},
            {"tag_name": "v0.1.7", "draft": False, "prerelease": False, "assets": [], "body": f"Built from `{released}`."},
        ])
        return beta

    def test_a_dry_run_rewrites_only_the_notes_and_uploads_nothing(self):
        beta = self.published(["Clawban-0.1.9.zip", "appcast.xml", "beta.json", "stable.json"])
        (self.dir / "notes.html").write_text("<ul><li>Add more</li></ul>")
        appcast = run(ROOT / "scripts/rune/appcast.sh", "0.1.9", "202612200300", "https://example.com/a.zip",
                      'sparkle:edSignature="abc" length="1"', self.dir / "notes.html").stdout
        (self.gh / "appcast.xml").write_text(appcast)
        manifest = {"schema": 1, "app": "clawban", "artifact": "mac", "channel": "stable", "sequence": 202612200300,
                    "release": {"version": "0.1.9", "notes": "- Add more", "targets": {
                        "darwin-aarch64": {"url": "https://example.com/a.zip", "size": 1, "sha256": "0" * 64, "signature": "s"}}}}
        (self.gh / "stable.json").write_text(json.dumps(manifest))
        done = self.script("rune/promote-release.sh", "--dry-run", "--out", str(self.dir / "out"))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("gh release edit v0.1.9", done.stdout)
        self.assertTrue(done.stdout.endswith("dry run: nothing uploaded\n"))
        self.assertFalse([call for call in self.calls() if call.startswith(("release upload", "release edit", "release create"))])

        promoted = json.loads((self.dir / "out/stable.json").read_text())
        self.assertEqual(promoted["release"].pop("notes"), "- Add more\n- Fix <this> & that")
        manifest["release"].pop("notes")
        self.assertEqual(promoted, manifest, "all that is signed stays as it was")
        xml = (self.dir / "out/appcast.xml").read_text()
        self.assertIn("<li>Fix &lt;this&gt; &amp; that</li>", xml)
        self.assertIn('sparkle:edSignature="abc"', xml)
        self.assertEqual((self.dir / "out/release-body.md").read_text().splitlines()[-2:],
                         [f"Built from `{beta}`.", f"Promoted at `{beta}`."])

    def test_a_swift_build_is_not_promoted(self):
        self.published(["Clawban-0.1.9.zip", "appcast.xml"])
        done = self.script("rune/promote-release.sh", "--dry-run")
        self.assertEqual(done.returncode, 1)
        self.assertIn("it is a Swift build", done.stderr)

    def test_a_real_run_needs_the_switch(self):
        done = self.script("rune/promote-release.sh")
        self.assertEqual(done.returncode, 1)
        self.assertIn("CLAWBAN_RUNE_RELEASE isn't 1", done.stderr)
        self.assertEqual(self.calls(), [])


class Plans(Scripts):
    def plan(self, *files, message="Change", switch=True):
        """What the release plan says about one commit since the newest build."""
        built = self.git("rev-parse", "--short", "HEAD")
        self.releases([{"tag_name": "v0.1.1", "draft": False, "prerelease": True, "body": f"Built from `{built}` (build `1`)."}])
        self.commit(message, *files)
        done = self.script("ci-release-plan.sh", "-v", **({"CLAWBAN_RUNE_RELEASE": "1"} if switch else {}))
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_with_the_switch_only_what_the_rune_app_is_built_from_counts(self):
        for file in ["rust/apps/mac/src/main.rs", "rust/crates/clawban-engine/src/lib.rs", "rust/Cargo.lock",
                     "rust/bins/clawban-rex-hook/src/main.rs", "rust/scripts/bundle-mac.sh", "rust/apps/mac/rune.toml"]:
            self.assertEqual(self.plan(file), "release", file)
        for file in ["rust/docs/releasing-rune.md", "rust/goldens/a/b.png", "rust/crates/clawban-kit/tests/a.rs",
                     "rust/crates/clawban-engine/src/board/tests.rs", "rust/crates/clawban-engine/src/board_tests.rs",
                     "rust/apps/workbench/src/main.rs", "rust/apps/ios/src/lib.rs", "rust/scripts/tests/test_x.py",
                     "rust/scripts/check.sh", "rust/scripts/sparkle-host/main.swift", "rust/AGENTS.md",
                     "rust/scripts/lab-data.sh", "rust/scripts/render-tour-video.sh",
                     "Sources/Clawban/App.swift", "project.yml", "docs/releasing.md", "scripts/rune/publish-update.sh"]:
            self.assertEqual(self.plan(file), "none", file)
        self.assertEqual(self.plan("rust/docs/a.md", "rust/crates/a/src/lib.rs"), "release")
        self.assertEqual(self.plan("rust/crates/a/src/lib.rs", message="Later\n\n[skip release]"), "none")

    def test_without_the_switch_the_swift_app_counts_as_before(self):
        for file, plan in [("Sources/Clawban/App.swift", "release"), ("project.yml", "release"), ("docs/a.md", "none"),
                           ("Tests/A.swift", "none"), ("Sources/ClawbanIOS/A.swift", "none"), ("rust/apps/ios/src/lib.rs", "none"),
                           ("rust/a.rs", "release")]:
            self.assertEqual(self.plan(file, switch=False), plan, file)

    def test_a_label_promotes_with_or_without_the_switch(self):
        built = self.git("rev-parse", "--short", "HEAD")
        self.releases([{"tag_name": "v0.1.1", "draft": False, "prerelease": False, "body": f"Built from `{built}`."}])
        self.commit("Labelled", "rust/a.rs")
        for env in ({}, {"CLAWBAN_RUNE_RELEASE": "1"}):
            self.pull_requests([])
            self.assertEqual(self.script("ci-promote-plan.sh", **env).stdout, "none\n")
            self.pull_requests([{"number": 1, "title": "T", "mergeCommit": {"oid": self.git("rev-parse", "HEAD")}}])
            self.assertEqual(self.script("ci-promote-plan.sh", **env).stdout, "promote\n")

    def test_a_label_waits_for_the_next_push_however_many_betas_came_since_the_release(self):
        released = self.git("rev-parse", "--short", "HEAD")
        betas = [{"tag_name": f"v0.1.{n}", "draft": False, "prerelease": True, "body": ""} for n in range(200, 100, -1)]
        self.releases([*betas, {"tag_name": "v0.1.1", "draft": False, "prerelease": False, "body": f"Built from `{released}`."}])
        self.commit("Labelled", "rust/a.rs")
        self.pull_requests([{"number": 1, "title": "T", "mergeCommit": {"oid": self.git("rev-parse", "HEAD")}}])
        self.commit("Its release failed, and this came after", "rust/a.rs")
        self.assertEqual(self.script("ci-promote-plan.sh").stdout, "promote\n")
        # GitHub lists 100 at most, so the release is asked for by name.
        self.assertIn("api repos/sidpremkumar/clawban/releases/latest", "\n".join(self.calls()))

    def ios_plan(self, file):
        """What the iPhone plan says about one commit since the last TestFlight build."""
        self.git("tag", "-f", "ios-build-1")
        self.commit("Change", file)
        done = self.script("ci-ios-plan.sh", "-v")
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_only_what_the_iphone_app_is_built_from_uploads_to_testflight(self):
        for file in ["rust/apps/ios/src/lib.rs", "rust/crates/clawban-kit/src/lib.rs", "rust/crates/clawban-domain/src/lib.rs",
                     "rust/Cargo.toml", "rust/Cargo.lock", "rust/rust-toolchain.toml", "rust/scripts/build-ios-xcframework.sh",
                     "Sources/ClawbanIOS/Assets.xcassets/Contents.json", "project.yml"]:
            self.assertEqual(self.ios_plan(file), "testflight", file)
        for file in ["rust/crates/clawban-engine/src/lib.rs", "rust/crates/clawban-store/src/lib.rs", "rust/apps/mac/src/main.rs",
                     "rust/goldens/ios/home.png", "Sources/Clawban/App.swift", "docs/ios.md"]:
            self.assertEqual(self.ios_plan(file), "none", file)

    def test_the_iphone_paths_name_every_crate_the_app_depends_on(self):
        tree = run("cargo", "tree", "--locked", "--manifest-path", ROOT / "rust/Cargo.toml", "-p", "clawban-ios",
                   "--target", "aarch64-apple-ios", "-e", "normal,build", "--prefix", "none").stdout
        needed = set(re.findall(rf"\({re.escape(str(ROOT))}/rust/crates/([^/)]+)\)", tree))
        self.assertIn("clawban-kit", needed)
        crates = {path.parent.name for path in ROOT.glob("rust/crates/*/Cargo.toml")}
        planned = {crate for crate in crates if self.ios_plan(f"rust/crates/{crate}/src/lib.rs") == "testflight"}
        self.assertEqual(planned, needed, "IOS_APP in scripts/ci-ios-plan.sh")
        text = (ROOT / ".github/workflows/ios.yml").read_text()
        self.assertEqual(set(re.findall(r"- 'rust/crates/(.*)/\*\*'", text)), needed)


if __name__ == "__main__":
    unittest.main()
