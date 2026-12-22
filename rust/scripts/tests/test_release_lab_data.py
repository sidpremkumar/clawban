"""The update lab's data folder: which one its app opens, and what counts as the boards having survived."""
import json
import plistlib
import re

from support import ROOT, RepoTest, run

SCRIPTS = ROOT / "rust/scripts"


class LabData(RepoTest):
    def setUp(self):
        super().setUp()
        self.data = self.dir / "data"
        self.lab("lab_data_seed", self.data)

    def lab(self, *args, check=True):
        return run("/bin/bash", "-c", '. "$0"; sleep() { :; }; "$@"', SCRIPTS / "lab-data.sh", *args, env=self.env, check=check)

    def refused(self, why, *args):
        done = self.lab("lab_data_check", self.data, *args, check=False)
        self.assertEqual(done.returncode, 1)
        self.assertIn(why, done.stderr)

    def change(self, edit):
        path = self.data / "workspace.json"
        boards = json.loads(path.read_text())
        edit(boards)
        path.write_text(json.dumps(boards))

    def test_boards_that_say_the_same_have_survived_however_they_are_written(self):
        (self.data / "mcp.json").write_text('{"pid": 42}')
        self.change(lambda boards: None)
        self.lab("lab_data_check", self.data, "42")
        self.lab("lab_data_check", self.data, "7", "42")
        self.lab("lab_data_check", self.data)

    def test_a_changed_missing_or_unreadable_board_has_not(self):
        self.change(lambda boards: boards["cards"][0].update(notes=""))
        self.refused("changed")
        self.lab("lab_data_seed", self.data)
        (self.data / "workspace.unreadable-20260101T000000Z.json").write_text("{}")
        self.refused("put the boards aside")
        self.lab("lab_data_seed", self.data)
        self.lab("lab_data_check", self.data)
        (self.data / "workspace.json").unlink()
        self.refused("changed")

    def test_an_app_that_opened_another_folder_is_noticed(self):
        self.refused("doesn't have the boards", "42")
        (self.data / "mcp.json").write_text('{"pid": 41}')
        self.refused("doesn't have the boards", "42")

    def test_the_app_is_told_its_folder_by_its_own_bundle(self):
        info = self.dir / "Clawban.app/Contents/Info.plist"
        info.parent.mkdir(parents=True)
        info.write_bytes(plistlib.dumps({"CFBundleName": "Clawban"}))
        self.lab("lab_data_use", self.data, self.dir / "Clawban.app")
        self.assertEqual(plistlib.loads(info.read_bytes())["LSEnvironment"], {"CLAWBAN_HOME": str(self.data)})

    def test_every_build_of_the_lab_gets_the_folder_before_it_is_signed_and_no_other_build_does(self):
        lab = (SCRIPTS / "update-lab.sh").read_text()
        self.assertIn("\nLAB=$PWD/target/update-lab\n", lab)
        self.assertIn("\nDATA=$LAB/data\n", lab)
        make_build = lab[lab.index("make_build() {"):lab.index("seal() {")]
        self.assertRegex(make_build, re.compile(r'lab_data_use "\$DATA" "\$app"\n.*seal "\$3" "\$app"', re.S))
        for script in [SCRIPTS / "bundle-mac.sh", *(ROOT / "scripts/rune").glob("*.sh")]:
            self.assertNotRegex(script.read_text(), "lab-data|LSEnvironment", script.name)
