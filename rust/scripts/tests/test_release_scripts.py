"""The Rune release scripts: what they refuse, and what the plans say. `gh` is a fake that logs every call."""
import base64
import json
import os
import re
import shutil
import time
import unittest
from xml.etree import ElementTree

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
                     "rust/apps/mac/rune.toml", "rust/scripts/ed25519.swift", "rust/scripts/ed25519.sh",
                     "rust/scripts/bundle-mac.sh", "rust/scripts/signing-identity.py", "rust/scripts/update-lab.sh",
                     "scripts/install.sh"]:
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

    def tool(self, name, text):
        """A fake command, found before the real one."""
        (self.gh / name).write_text(text)
        (self.gh / name).chmod(0o755)

    def certificates(self, *listed):
        """Fakes `security` and `openssl` with these identities: (SHA-1, name, team, expiry in days). Listing an expired one is
        more than the real `security find-identity -v` does."""
        identities, pems = [], {}
        for index, (sha1, name, team, days) in enumerate(listed, 1):
            identities.append(f'  {index}) {sha1} "{name}"')
            expiry = time.strftime("%b %e %H:%M:%S %Y GMT", time.gmtime(time.time() + days * 86400))
            pems[sha1] = (f"sha1 Fingerprint={':'.join(re.findall('..', sha1))}\nnotAfter={expiry}\nsubject=\n"
                          f"    commonName                = {name}\n    organizationalUnitName    = {team}\n")
        (self.gh / "identities").write_text("\n".join([*identities, f"     {len(identities)} valid identities found", ""]))
        (self.gh / "certificates").write_text(json.dumps(pems))
        fake = "#!/usr/bin/python3 -I\nimport json, os, sys\nfolder = os.path.dirname(os.path.abspath(__file__))\n"
        self.tool("security", fake + """
if sys.argv[1:] == ["find-identity", "-v", "-p", "codesigning"]:
    print(open(folder + "/identities").read(), end="")
elif sys.argv[1:4] == ["find-certificate", "-a", "-c"] and sys.argv[5:] == ["-p"]:
    for sha1 in json.load(open(folder + "/certificates")):
        print(f"-----BEGIN CERTIFICATE-----\\n{sha1}\\n-----END CERTIFICATE-----")
else:
    sys.exit(f"unexpected security {sys.argv[1:]}")
""")
        self.tool("openssl", fake + """
print(json.load(open(folder + "/certificates"))[sys.stdin.read().splitlines()[1]], end="")
""")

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
        return run(self.repo / "rust/scripts/ed25519.sh", "public", key, env=self.env).stdout.strip()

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
        done = self.refuses("isn't the key in project.yml's SUPublicEDKey")
        self.assertRegex(done.stdout, r"signed with: release key SHA256:[0-9a-f]{64}\n")
        other = self.key()
        done = self.refuses(f"{other} isn't the key in", CLAWBAN_MANIFEST_KEY_FILE=str(other))
        self.assertIn("signed with: lab key", done.stdout)

    def test_a_lab_key_in_the_default_place_is_refused(self):
        key = self.default_key()
        self.refuses("refusing to publish with a lab key")
        # Not even when it is the Sparkle key.
        self.sparkle_trusts(self.public(key))
        self.refuses("refusing to publish with a lab key")

    def test_a_key_that_cannot_sign_manifests_stops_a_real_run_and_a_dry_run_before_the_build(self):
        key = self.default_key(form=96)
        self.trust(self.public(key))
        for args in ([], ["--dry-run"]):
            done = self.script("rune/publish-update.sh", *args)
            self.assertEqual(done.returncode, 1)
            self.assertEqual(done.stderr.count("error:"), 1, done.stderr)
            self.assertIn(f"{key} is in Sparkle's older 96-byte form", done.stderr)
            self.assertNotIn(key.read_text().strip(), done.stdout + done.stderr)
            self.assertNotIn("Building", done.stdout)
            self.assertFalse((self.repo / "rust/target").exists(), "nothing was built")
        key.write_text("not a key\n")
        self.refuses("isn't base64")
        self.default_key(form=31)
        self.refuses("isn't an Ed25519 key")

    def test_with_the_right_key_every_other_guard_still_holds(self):
        key = self.default_key()
        public = self.public(key)
        self.trust(public)
        self.refuses("isn't the key in project.yml's SUPublicEDKey")
        self.sparkle_trusts(public)

        rune = self.repo / "rust/apps/mac/rune.toml"
        shipped = rune.read_text()
        rune.write_text(shipped.replace('id = "com.sidpremkumar.clawban"', 'id = "com.example.other"'))
        self.refuses("has the bundle id com.example.other")
        rune.write_text(shipped)

        project = (ROOT / "project.yml").read_text()
        identity = re.search(r'CODE_SIGN_IDENTITY: "(Apple Development: .*)"', project)[1]
        team = re.search(r"DEVELOPMENT_TEAM: (\S+)", project)[1]
        self.certificates()
        self.refuses(f'no signing identity "{identity}" of team {team}')
        self.certificates(("A" * 40, identity, "OTHERTEAM1", 100))
        self.refuses(f'no signing identity "{identity}" of team {team}')
        # Two with the name don't stop it: one is chosen.
        self.certificates(("A" * 40, identity, team, 100), ("B" * 40, identity, team, 200))
        self.tool("gh", "#!/bin/sh\nexit 1\n")
        done = self.refuses("gh isn't logged in")
        self.assertIn("SHA-1 BBBBBBBBBBBB…", done.stderr)
        (self.gh / "gh").write_text(FAKE_GH)
        self.refuses("there are uncommitted changes")

        self.git("init", "-q", "--bare", self.dir / "origin.git")
        self.git("remote", "add", "origin", self.dir / "origin.git")
        self.git("push", "-q", "origin", "main")
        self.save("The release key")
        self.refuses("HEAD isn't on origin/main")
        # The last guard before the build.
        version = self.git("rev-list", "--count", "HEAD")
        self.git("push", "-q", "origin", "main", f"main:refs/tags/v0.1.{version}")
        self.refuses(f"tag v0.1.{version} already exists")

    def test_a_real_run_with_a_lab_key_refuses_to_start(self):
        done = self.script("rune/publish-update.sh", CLAWBAN_MANIFEST_KEY_FILE=str(self.key()))
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertIn("signed with: lab key", done.stdout)
        self.assertIn("refusing to publish with a lab key", done.stderr)
        self.assertEqual(self.calls(), [])
        self.assertFalse((self.repo / "rust/target").exists(), "nothing was built")

    def test_a_real_run_without_any_key_refuses_to_start(self):
        done = self.script("rune/publish-update.sh")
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
        self.assertIn("no Sparkle key", done.stderr)
        self.assertEqual(self.calls(), [])

    def test_a_dry_run_says_which_key_and_certificate_sign_before_it_builds(self):
        identity, team = "Apple Development: Someone (ABC)", "TEAMAAAAAA"
        project = self.repo / "project.yml"
        text = re.sub(r"(CODE_SIGN_IDENTITY: ).*", lambda m: f'{m[1]}"{identity}"', project.read_text())
        project.write_text(re.sub(r"(DEVELOPMENT_TEAM: ).*", lambda m: m[1] + team, text))
        self.certificates(("A" * 40, identity, team, 200), ("B" * 40, identity, team, 100))
        key = self.default_key()
        public = self.public(key)
        self.trust(public)
        self.sparkle_trusts(public)
        other = self.script("rune/publish-update.sh", "--dry-run", CLAWBAN_SPARKLE_KEY_FILE=str(self.key()))
        self.assertIn("isn't the key in project.yml's SUPublicEDKey", other.stderr)
        self.assertNotIn("Building", other.stdout)
        # The build itself is a fake that says how it was asked to sign, and fails.
        shutil.copy(self.repo / "rust/scripts/bundle-mac.sh", self.repo / "rust/scripts/real.sh")
        (self.repo / "rust/scripts/bundle-mac.sh").write_text(
            '#!/bin/sh\n[ $# = 0 ] || exec "$(dirname "$0")/real.sh" "$@"\necho "asked for $APPLE_SIGN_IDENTITY"\nexit 1\n')
        for args in ([], ["--out", str(self.dir / "out")]):
            done = self.script("rune/publish-update.sh", "--dry-run", *args)
            self.assertEqual(done.returncode, 1)
            before = done.stdout[:done.stdout.index("==> Building")]
            self.assertRegex(before, r"manifests will be signed with: release key SHA256:[0-9a-f]{64}, public key " + re.escape(public))
            self.assertIn(f"app will be signed with: {identity}, SHA-1 {'A' * 40}\n", before)
            self.assertIn(f"asked for {'A' * 40}\n", done.stderr)
            self.assertNotIn(key.read_text().strip(), done.stdout + done.stderr)
            self.assertEqual(self.calls(), [])

    def test_only_a_build_made_to_ship_has_the_installed_apps_identity(self):
        shipped = "com.sidpremkumar.clawban clawban\n"
        lab = "com.sidpremkumar.clawban.runelab clawban-runelab\n"
        for switch, identity in [({}, lab), ({"CLAWBAN_SHIPPED": ""}, lab), ({"CLAWBAN_SHIPPED": "0"}, lab),
                                 ({"CLAWBAN_SHIPPED": "1"}, shipped)]:
            done = run(ROOT / "rust/scripts/bundle-mac.sh", "--identity", env={**self.env, **switch})
            self.assertEqual(done.stdout, identity, switch)


    def test_the_appcast_offers_the_build_to_apple_silicon_only(self):
        (self.dir / "notes.html").write_text("<ul><li>A &amp; b</li></ul>")
        feed = self.dir / "appcast.xml"
        feed.write_text(run(ROOT / "scripts/rune/appcast.sh", "0.1.9", "202612200300", "https://example.com/a.zip",
                            'sparkle:edSignature="abc" length="1"', self.dir / "notes.html").stdout)
        run("xmllint", "--noout", feed)
        item = ElementTree.parse(feed).find("channel/item")
        sparkle = "{http://www.andymatuschak.org/xml-namespaces/sparkle}"
        self.assertEqual([found.text for found in item.findall(f"{sparkle}hardwareRequirements")], ["arm64"])
        self.assertEqual(item.findtext(f"{sparkle}minimumSystemVersion"), "15.0")


# What `rune bundle` leaves for bundle-mac.sh, as far as the script looks at it.
FAKE_RUNE = """#!/usr/bin/python3 -I
import pathlib, plistlib, shutil, sys
option = lambda name: sys.argv[sys.argv.index(name) + 1]
contents = pathlib.Path(option("--out-dir"), "Clawban.app/Contents")
for folder in ("MacOS", "Resources"):
    (contents / folder).mkdir(parents=True)
shutil.copy(option("--bin-path"), contents / "MacOS/clawban")
(contents / "Resources/AppIcon.icns").write_text("icon")
(contents / "Info.plist").write_bytes(plistlib.dumps({
    "CFBundleExecutable": "clawban", "CFBundleIconFile": "AppIcon", "CFBundleShortVersionString": option("--version"),
    "CFBundleVersion": option("--build-version"), "CFBundleURLTypes": [{"CFBundleURLSchemes": ["x"]}]}))
"""


class Bundling(Scripts):
    PROGRAMS = {"clawban": "clawban", "clawban-mcp": "clawban-mcp-bridge", "clawban-mcp-bridge": "clawban-mcp-bridge",
                "clawban-rex-hook": "clawban-rex-hook"}

    def setUp(self):
        super().setUp()
        self.rust = self.repo / "rust"
        shutil.copy(ROOT / "rust/Cargo.toml", self.rust / "Cargo.toml")
        rev = re.search(r'^rune = .*rev = "([0-9a-f]+)"', (self.rust / "Cargo.toml").read_text(), re.M)[1]
        rune = self.rust / f"target/rune-tools/{rev}/bin/rune"
        rune.parent.mkdir(parents=True)
        rune.write_text(FAKE_RUNE)
        rune.chmod(0o755)
        self.tool("cargo", """#!/bin/sh
case "$*" in *--release*) profile=release ;; *) profile=debug ;; esac
folder=${CARGO_TARGET_DIR:-target}/$profile
mkdir -p "$folder"
for name in clawban clawban-mcp-bridge clawban-rex-hook; do echo "$name, $profile, just built" >"$folder/$name"; done
""")
        self.tool("codesign", """#!/bin/sh
case "$1" in -dv) echo "Identifier=com.sidpremkumar.clawban.runelab" >&2 ;; esac
""")

    def bundles(self, profile, *args, **env):
        """Whatever folder cargo builds in, the bundle is in target/bundle and has what was just built."""
        shutil.rmtree(self.rust / "target/bundle", ignore_errors=True)
        for old in ("debug", "release"):
            (self.rust / "target" / old).mkdir(exist_ok=True)
            for name in set(self.PROGRAMS.values()):
                (self.rust / "target" / old / name).write_text("left from an earlier build")
        done = run(self.rust / "scripts/bundle-mac.sh", *args, env={**self.env, **env}, check=False)
        self.assertEqual(done.returncode, 0, done.stderr)
        programs = self.rust / "target/bundle/Clawban.app/Contents/MacOS"
        self.assertEqual({path.name: path.read_text() for path in programs.iterdir()},
                         {name: f"{built}, {profile}, just built\n" for name, built in self.PROGRAMS.items()})

    def test_the_programs_come_from_where_cargo_built_them(self):
        for env in ({}, {"CARGO_TARGET_DIR": str(self.dir / "else where")}, {"CARGO_TARGET_DIR": "target/other"}):
            with self.subTest(env):
                self.bundles("debug", "--debug", **env)
                self.bundles("release", **env)


class Installing(Scripts):
    def setUp(self):
        super().setUp()
        project = (ROOT / "project.yml").read_text()
        self.identity = re.search(r'CODE_SIGN_IDENTITY: "(Apple Development: .*)"', project)[1]
        self.team = re.search(r"DEVELOPMENT_TEAM: (\S+)", project)[1]
        # The build is a fake that says how it was asked to sign, and fails: the script must never get to where it quits the
        # running app and replaces the installed one. In case it does, those commands are fakes too.
        (self.repo / "rust/scripts/bundle-mac.sh").write_text(
            '#!/bin/sh\necho "shipped $CLAWBAN_SHIPPED, asked for ${APPLE_SIGN_IDENTITY-nothing}"\nexit 1\n')
        for name in ("pkill", "open"):
            self.tool(name, "#!/bin/sh\nexit 1\n")

    def install(self, *certificates):
        self.certificates(*certificates)
        done = self.script("install.sh")
        self.assertEqual(done.returncode, 1)
        self.assertFalse((self.home / "Applications").exists(), "it stops at the build")
        return done

    def test_of_two_certificates_with_the_name_one_signs_by_its_sha1(self):
        old, new = ("A" * 40, self.identity, self.team, 100), ("B" * 40, self.identity, self.team, 200)
        for listed, sha1 in [((old,), "A" * 40), ((old, new), "B" * 40), ((new, old), "B" * 40)]:
            done = self.install(*listed)
            self.assertEqual(done.stdout, f"shipped 1, asked for {sha1}\n", done.stderr)
            self.assertIn(f"SHA-1 {sha1[:12]}…", done.stderr)

    def test_without_the_identity_the_build_is_signed_ad_hoc(self):
        for listed in [(), (("A" * 40, "Apple Development: Someone (ABC)", self.team, 100),)]:
            done = self.install(*listed)
            self.assertEqual(done.stdout, "shipped 1, asked for nothing\n")
            self.assertEqual(done.stderr, "Note: Apple Development signing identity not found in Keychain; "
                                          "building with ad-hoc signing (-).\n")


class SigningIdentity(Scripts):
    NAME, TEAM = "Apple Development: Someone (ABC)", "TEAMAAAAAA"
    OLD, NEW = "A" * 40, "B" * 40

    def find(self, *listed):
        self.certificates(*listed)
        return run(self.repo / "rust/scripts/signing-identity.py", "find", self.NAME, self.TEAM, env=self.env, check=False)

    def finds(self, sha1, *listed):
        done = self.find(*listed)
        self.assertEqual((done.returncode, done.stdout), (0, sha1 + "\n"), done.stderr)
        self.assertEqual(done.stderr.count("\n"), 1, "one line")
        self.assertRegex(done.stderr, rf'"{re.escape(self.NAME)}", SHA-1 {sha1[:12]}…, expires \w+ +\d+ [\d:]+ \d+ GMT')
        return done.stderr

    def finds_none(self, *listed):
        done = self.find(*listed)
        self.assertEqual((done.returncode, done.stdout), (1, ""))
        self.assertIn(f'no signing identity "{self.NAME}" of team {self.TEAM}', done.stderr)

    def test_one_match(self):
        self.assertNotIn("the last to expire", self.finds(self.OLD, (self.OLD, self.NAME, self.TEAM, 100)))

    def test_of_two_with_the_name_the_last_to_expire_signs_in_whatever_order(self):
        old, new = (self.OLD, self.NAME, self.TEAM, 100), (self.NEW, self.NAME, self.TEAM, 200)
        for listed in [(old, new), (new, old)]:
            self.assertIn("the last to expire of 2", self.finds(self.NEW, *listed))
        same_day = (self.OLD, self.NAME, self.TEAM, 200)
        self.assertEqual(self.find(new, same_day).stdout, self.find(same_day, new).stdout)

    def test_a_certificate_listed_twice_counts_once(self):
        one = (self.OLD, self.NAME, self.TEAM, 100)
        self.assertNotIn("the last to expire", self.finds(self.OLD, one, one))

    def test_another_team_another_name_and_an_expired_one_never_sign(self):
        one = (self.OLD, self.NAME, self.TEAM, 100)
        for other in [(self.NEW, self.NAME, "TEAMBBBBBB", 200), (self.NEW, self.NAME, self.TEAM, -1),
                      (self.NEW, self.NAME + " 2", self.TEAM, 200)]:
            self.finds(self.OLD, one, other)
            self.finds_none(other)

    def test_none(self):
        self.finds_none()

    def test_the_update_lab_finds_it_the_same_way(self):
        self.certificates((self.OLD, self.NAME, "TEAMBBBBBB", 100))
        done = run(self.repo / "rust/scripts/update-lab.sh", env={**self.env, "APPLE_SIGN_IDENTITY": self.NAME}, check=False)
        self.assertEqual(done.returncode, 1)
        self.assertIn(f'no signing identity "{self.NAME}" of team ', done.stderr)
        self.assertFalse((self.repo / "rust/target").exists(), "it stops before it does anything")

    def test_a_signed_app_has_to_be_one_that_installed_copies_accept(self):
        app = "com.example.app"
        own = (f'identifier "{app}" and anchor apple generic and certificate leaf[subject.CN] = "{self.NAME}" and '
               "certificate 1[field.1.2.840.113635.100.6.2.1] /* exists */")

        bundle = self.dir / "A.app"
        (bundle / "Contents/MacOS").mkdir(parents=True)
        (bundle / "Contents/MacOS/helper").touch()

        def check(name=self.NAME, team=self.TEAM, designated=own, refuse="nothing", helper=self.TEAM):
            self.tool("codesign", f"""#!/bin/sh
case "$*" in
  *--verbose=2*/helper) printf '%s\\n' 'Authority={self.NAME}' 'TeamIdentifier={helper}' ;;
  *--verbose=2*) printf '%s\\n' 'Authority={name}' 'Authority=Apple Root CA' 'TeamIdentifier={team}' ;;
  *-r-*) printf '%s\\n' 'designated => {designated}' ;;
  *--verify*'{refuse}'*) echo 'failed to satisfy' >&2; exit 3 ;;
esac
""")
            return run(self.repo / "rust/scripts/signing-identity.py", "check", bundle, app, self.NAME, self.TEAM, env=self.env, check=False)

        self.assertEqual(check().returncode, 0, check().stderr)
        for done, why in [(check(team="TEAMBBBBBB"), "signed by team TEAMBBBBBB"), (check(team="not set"), "signed by team not set"),
                          (check(helper="TEAMBBBBBB"), "helper is signed by team TEAMBBBBBB"),
                          (check(name="Someone else"), 'signed by "Someone else"'),
                          (check(refuse="subject.CN"), "Swift copies (Sparkle) would refuse"),
                          (check(refuse="subject.OU"), "Rune copies would refuse"),
                          (check(designated='cdhash H"00"'), "designated requirement has changed")]:
            self.assertEqual(done.returncode, 1)
            self.assertIn(why, done.stderr)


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
        self.assertIn("github.event_name == 'push' && github.ref == 'refs/heads/main'\n      && (needs", job)
        self.assertEqual(release.count("contents: write"), 1)
        self.assertIn("contents: write", job)
        self.assertIn("on:\n  push:\n    branches: [main]\n  workflow_dispatch:\n\n", release)
        self.assertNotIn("vars.", release, "no switch outside the repo")

    def test_a_dry_run_has_no_token_to_write_with_and_uploads_nothing(self):
        release = (ROOT / ".github/workflows/rune-release.yml").read_text()
        job = release[release.index("\n  dry-run:"):]
        self.assertIn("if: github.event_name == 'workflow_dispatch'\n", job)
        self.assertEqual(re.findall(r"permissions:\n((?: {6}.*\n)+)", job), ["      contents: read\n"])
        self.assertIn("scripts/rune/publish-update.sh --dry-run --out", job)
        for word in ["GH_TOKEN", "github.token", "secrets.", "upload-artifact", "promote-release"]:
            self.assertNotIn(word, job)

    def test_the_workflows_parse(self):
        for path in (ROOT / ".github/workflows").glob("*.yml"):
            run("/usr/bin/ruby", "-ryaml", "-e", "YAML.load_file(ARGV[0]).fetch('jobs')", path)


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
        self.assertIn("<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>", xml)
        self.assertEqual((self.dir / "out/release-body.md").read_text().splitlines()[-2:],
                         [f"Built from `{beta}`.", f"Promoted at `{beta}`."])

    def test_a_swift_build_is_not_promoted(self):
        self.published(["Clawban-0.1.9.zip", "appcast.xml"])
        done = self.script("rune/promote-release.sh", "--dry-run")
        self.assertEqual(done.returncode, 1)
        self.assertIn("it is a Swift build", done.stderr)

    def test_a_real_run_only_promotes_from_main(self):
        self.published(["Clawban-0.1.9.zip", "appcast.xml", "beta.json", "stable.json"])
        self.git("init", "-q", "--bare", self.dir / "origin.git")
        self.git("remote", "add", "origin", self.dir / "origin.git")
        self.git("push", "-q", "origin", "main")
        self.commit("Not on main", "rust/a.rs")
        done = self.script("rune/promote-release.sh")
        self.assertEqual(done.returncode, 1)
        self.assertIn("HEAD isn't on origin/main", done.stderr)
        self.assertEqual(self.calls(), ["auth status"])


class Plans(Scripts):
    def plan(self, *files, message="# Change"):
        """What the release plan says about one commit since the newest build. The message is also added to the files, and one
        of them is the plan itself: hence a comment."""
        built = self.git("rev-parse", "--short", "HEAD")
        self.releases([{"tag_name": "v0.1.1", "draft": False, "prerelease": True, "body": f"Built from `{built}` (build `1`)."}])
        self.commit(message, *files)
        done = self.script("ci-release-plan.sh", "-v")
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_only_what_the_app_is_built_from_counts(self):
        for file in ["rust/apps/mac/src/main.rs", "rust/crates/clawban-engine/src/lib.rs", "rust/Cargo.lock",
                     "rust/bins/clawban-rex-hook/src/main.rs", "rust/scripts/bundle-mac.sh", "rust/apps/mac/rune.toml",
                     "rust/crates/clawban-engine/src/crew/texts/captain.md"]:
            self.assertEqual(self.plan(file), "release", file)
        # All non-app paths in one commit: if any single path escapes NOT_APP, the plan returns "release" instead of "none".
        non_app = [
            "rust/docs/releasing-rune.md", "rust/goldens/a/b.png", "rust/crates/clawban-kit/tests/a.rs",
            "rust/crates/clawban-integrations/fixtures/linear/a.json", "rust/crates/clawban-engine/examples/a.rs",
            "rust/crates/clawban-store/src/testing.rs", "rust/apps/mac/src/shell/goldens.rs",
            "rust/apps/mac/src/screens/README.md",
            "rust/scripts/signing-identity.py", "rust/scripts/ed25519.sh",
            ".github/workflows/rune-release.yml", ".github/workflows/ci.yml",
            "scripts/rune/promote-release.sh", "scripts/ci-release-plan.sh", "scripts/ci-promote-plan.sh",
            "scripts/beta-notes.py", "scripts/testflight.sh", "Sources/ClawbanIOS/Assets.xcassets/Contents.json",
            "rust/crates/clawban-engine/src/board/tests.rs", "rust/crates/clawban-engine/src/board_tests.rs",
            "rust/apps/workbench/src/main.rs", "rust/apps/ios/src/lib.rs", "rust/scripts/tests/test_x.py",
            "rust/scripts/check.sh", "rust/scripts/sparkle-host/main.swift", "rust/AGENTS.md",
            "rust/scripts/lab-data.sh", "rust/scripts/render-tour-video.sh",
            "Sources/Clawban/App.swift", "project.yml", "docs/releasing.md", "scripts/rune/publish-update.sh",
        ]
        self.assertEqual(self.plan(*non_app), "none", non_app)
        self.assertEqual(self.plan("rust/docs/a.md", "rust/crates/a/src/lib.rs"), "release")
        self.assertEqual(self.plan("rust/crates/a/src/lib.rs", message="Later\n\n[skip release]"), "none")
        self.assertEqual(self.plan("rust/crates/a/src/lib.rs", message="Later\n\nRelease: none"), "none")

    def test_a_label_promotes_and_nothing_else_does(self):
        built = self.git("rev-parse", "--short", "HEAD")
        self.releases([{"tag_name": "v0.1.1", "draft": False, "prerelease": False, "body": f"Built from `{built}`."}])
        self.commit("Labelled", "rust/a.rs")
        self.assertEqual(self.script("ci-promote-plan.sh").stdout, "none\n")
        self.pull_requests([{"number": 1, "title": "T", "mergeCommit": {"oid": self.git("rev-parse", "HEAD")}}])
        self.assertEqual(self.script("ci-promote-plan.sh").stdout, "promote\n")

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

    def ios_plan(self, *files):
        """What the iPhone plan says about one commit since the last TestFlight build."""
        self.git("tag", "-f", "ios-build-1")
        self.commit("Change", *files)
        done = self.script("ci-ios-plan.sh", "-v")
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def test_only_what_the_iphone_app_is_built_from_uploads_to_testflight(self):
        for file in ["rust/apps/ios/src/lib.rs", "rust/crates/clawban-kit/src/lib.rs", "rust/crates/clawban-domain/src/lib.rs",
                     "rust/Cargo.toml", "rust/Cargo.lock", "rust/rust-toolchain.toml", "rust/scripts/build-ios-xcframework.sh",
                     "Sources/ClawbanIOS/Assets.xcassets/Contents.json", "project.yml"]:
            self.assertEqual(self.ios_plan(file), "testflight", file)
        non_ios = ["rust/crates/clawban-engine/src/lib.rs", "rust/crates/clawban-store/src/lib.rs", "rust/apps/mac/src/main.rs",
                   "rust/goldens/ios/home.png", "Sources/Clawban/App.swift", "docs/ios.md"]
        self.assertEqual(self.ios_plan(*non_ios), "none", non_ios)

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
