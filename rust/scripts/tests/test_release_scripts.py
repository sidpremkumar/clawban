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
        self.save("Scripts")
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

    def save(self, message):
        self.git("add", ".")
        self.git("commit", "-q", "-m", message)

    def key(self, name="manifest.key", form=32):
        """A throwaway key file, of as many bytes as `form`: a seed, or Sparkle's older 96."""
        path = self.dir / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(base64.b64encode(os.urandom(form)).decode() + "\n")
        return path

    def default_key(self, form=32):
        """The same, where the build Mac has the Sparkle key. This home is the test's own."""
        return self.key("home/.clawban-release/sparkle-ed25519.key", form)

    def public(self, key):
        return run("swift", self.repo / "rust/scripts/ed25519.swift", "public", key, env=self.env).stdout.strip()

    def trust(self, public):
        """Makes `public` the release key of the throwaway repo."""
        (self.repo / "scripts/rune/manifest-key.pub").write_text(f"# A comment\n{public}\n")

    def sparkle_trusts(self, public):
        project = self.repo / "project.yml"
        project.write_text(re.sub(r"(SUPublicEDKey: ).*", lambda m: m[1] + public, project.read_text()))


class Publishing(Scripts):
    def refuses(self, why, **env):
        """A real run stops with `why`, before it has built or uploaded anything."""
        done = self.script("rune/publish-update.sh", **env)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn(why, done.stderr)
        self.assertNotIn("Building", done.stdout)
        self.assertFalse((self.repo / "rust/target").exists(), "nothing was built")
        self.assertFalse([call for call in self.calls() if call.startswith("release")])
        return done

    def test_the_manifests_are_signed_with_the_sparkle_key(self):
        project = re.search(r"^ *SUPublicEDKey: (\S+)$", (ROOT / "project.yml").read_text(), re.M)[1]
        lines = (ROOT / "scripts/rune/manifest-key.pub").read_text().splitlines()
        self.assertEqual([line for line in lines if not line.startswith("#")], [project])
        # Withdrawing a release is a list of commands, which has to find the key where the script does.
        default = "{CLAWBAN_MANIFEST_KEY_FILE:-$HOME/.clawban-release/sparkle-ed25519.key}"
        for file in ["scripts/rune/publish-update.sh", "rust/docs/releasing-rune.md"]:
            self.assertIn(default, (ROOT / file).read_text(), file)

    def test_the_default_key_is_the_sparkle_key_and_the_override_wins(self):
        self.trust(self.public(self.default_key()))
        done = self.refuses("CLAWBAN_RUNE_RELEASE isn't 1")
        self.assertRegex(done.stdout, r"signed with: release key SHA256:[0-9a-f]{64}\n")
        other = self.key()
        done = self.refuses(f"{other} isn't the key in", CLAWBAN_MANIFEST_KEY_FILE=str(other), CLAWBAN_RUNE_RELEASE="1")
        self.assertIn("signed with: lab key", done.stdout)

    def test_a_lab_key_in_the_default_place_is_refused(self):
        key = self.default_key()
        self.refuses("refusing to publish with a lab key", CLAWBAN_RUNE_RELEASE="1")
        # Not even when it is the Sparkle key.
        self.sparkle_trusts(self.public(key))
        self.refuses("refusing to publish with a lab key", CLAWBAN_RUNE_RELEASE="1")

    def test_a_key_that_cannot_sign_manifests_stops_a_real_run_and_a_dry_run_before_the_build(self):
        key = self.default_key(form=96)
        self.trust(self.public(key))
        for args in ([], ["--dry-run"]):
            done = self.script("rune/publish-update.sh", *args, CLAWBAN_RUNE_RELEASE="1")
            self.assertEqual(done.returncode, 1)
            self.assertEqual(done.stderr.count("error:"), 1, done.stderr)
            self.assertIn(f"{key} is in Sparkle's older 96-byte form", done.stderr)
            self.assertNotIn(key.read_text().strip(), done.stdout + done.stderr)
            self.assertNotIn("Building", done.stdout)
            self.assertFalse((self.repo / "rust/target").exists(), "nothing was built")
        key.write_text("not a key\n")
        self.refuses("isn't base64", CLAWBAN_RUNE_RELEASE="1")
        self.default_key(form=31)
        self.refuses("isn't an Ed25519 key", CLAWBAN_RUNE_RELEASE="1")

    def test_with_the_right_key_every_other_guard_still_holds(self):
        def tool(name, text):
            (self.gh / name).write_text("#!/bin/sh\n" + text)
            (self.gh / name).chmod(0o755)

        on = {"CLAWBAN_RUNE_RELEASE": "1"}
        key = self.default_key()
        public = self.public(key)
        self.trust(public)
        self.refuses("CLAWBAN_RUNE_RELEASE isn't 1", CLAWBAN_RUNE_RELEASE="0")
        self.refuses("isn't the key in project.yml's SUPublicEDKey", **on)
        self.sparkle_trusts(public)

        rune = self.repo / "rust/apps/mac/rune.toml"
        shipped = rune.read_text()
        rune.write_text(shipped.replace('id = "com.sidpremkumar.clawban"', 'id = "com.example.other"'))
        self.refuses("has the bundle id com.example.other", **on)
        rune.write_text(shipped)

        tool("security", "exit 0\n")
        self.refuses("no signing identity", **on)
        identity = re.search(r'CODE_SIGN_IDENTITY: "(Apple Development: .*)"', (ROOT / "project.yml").read_text())[1]
        tool("security", f"echo '  1) 0123 \"{identity}\"'\n")
        tool("gh", "exit 1\n")
        self.refuses("gh isn't logged in", **on)
        (self.gh / "gh").write_text(FAKE_GH)
        self.refuses("there are uncommitted changes", **on)

        self.git("init", "-q", "--bare", self.dir / "origin.git")
        self.git("remote", "add", "origin", self.dir / "origin.git")
        self.git("push", "-q", "origin", "main")
        self.save("The release key")
        self.refuses("HEAD isn't on origin/main", **on)
        # The last guard before the build.
        version = self.git("rev-list", "--count", "HEAD")
        self.git("push", "-q", "origin", "main", f"main:refs/tags/v0.1.{version}")
        self.refuses(f"tag v0.1.{version} already exists", **on)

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
        self.trust(self.public(key))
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
