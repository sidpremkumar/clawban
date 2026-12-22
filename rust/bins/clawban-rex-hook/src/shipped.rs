//! The shipped app's own copy of the hook knows its folder. The Swift app told agents' settings to run it with nothing but
//! `--provider`, and those settings stay as they are when an update puts this app in its place.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

const BUNDLE_ID: &str = "com.sidpremkumar.clawban";
/// The states' folder under the user's home, for this app and the Swift one.
const STATES: &str = "Library/Application Support/Clawban/rex-state";

/// The arguments to read before the ones given, since the last folder named counts.
pub fn arguments(exe: &Path, home: &Path) -> Option<[OsString; 2]> {
    Some(["--state-dir".into(), states(exe, home)?.into_os_string()])
}

/// Where to write unless told otherwise, when `exe` is in the shipped app. Any other build has no folder to fall back on.
fn states(exe: &Path, home: &Path) -> Option<PathBuf> {
    let macos = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
    let info = std::fs::read_to_string(macos.parent()?.join("Info.plist")).ok()?;
    (bundle_id(&info)? == BUNDLE_ID).then(|| home.join(STATES))
}

fn bundle_id(info: &str) -> Option<&str> {
    let (_, after) = info.split_once("<key>CFBundleIdentifier</key>")?;
    let value = after.trim_start().strip_prefix("<string>")?;
    Some(value.split_once("</string>")?.0)
}

#[cfg(test)]
mod tests {
    use clawban_rex_protocol::state::file_name;

    use super::*;
    use crate::args::Args;

    /// The app as it is after an update, in `folder`, and its hook.
    fn installed(folder: &Path, id: &str) -> PathBuf {
        let contents = folder.join("Clawban.app/Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        let info = format!(
            "<plist><dict>\n<key>CFBundleIdentifier</key>\n\t<string>{id}</string></dict></plist>"
        );
        std::fs::write(contents.join("Info.plist"), info).unwrap();
        contents.join("MacOS/clawban-rex-hook")
    }

    /// Settings the Swift app's installer wrote have no word about a folder.
    #[test]
    fn a_hook_the_swift_app_installed_still_reports() {
        const WRITTEN: &str = include_str!(
            "../../../crates/clawban-integrations/fixtures/rex/swift-written/claude-settings.json"
        );
        let settings: serde_json::Value = serde_json::from_str(WRITTEN).unwrap();
        let command = settings["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"].as_str();
        let (_, given) = command.unwrap().split_once("clawban-rex-hook' ").unwrap();

        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        let exe = installed(home, BUNDLE_ID);
        let own = arguments(&exe, home).into_iter().flatten();
        let args = Args::parse(own.chain(given.split(' ').map(Into::into)), Some(home));
        let (agent, block) = ("cb_0123456789abcdef0123456789abcdef", "block:1");
        let prompt = &br#"{"hook_event_name":"UserPromptSubmit"}"#[..];
        let pane = Some((agent.into(), block.into()));
        crate::hook::run(&args, pane, prompt, Vec::new(), || 1.0);
        let state = home.join(STATES).join(file_name(agent, block));
        assert!(state.is_file());

        // A folder that is named wins.
        let own = arguments(&exe, home).into_iter().flatten();
        let args = Args::parse(own.chain(["--state-dir=/s".into()]), Some(home));
        assert_eq!(args.state_folder, Some("/s".into()));
    }

    #[test]
    fn only_the_shipped_apps_hook_has_a_folder_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let home = Path::new("/Users/sam");
        let nowhere = folder.path().join("Clawban.app/Contents/MacOS/x");
        assert_eq!(states(&nowhere, home), None);
        for (id, is_shipped) in [
            (BUNDLE_ID, true),
            ("com.sidpremkumar.clawban.runelab", false),
            ("com.example.lab", false),
        ] {
            let exe = installed(folder.path(), id);
            let expected = is_shipped.then(|| home.join(STATES));
            assert_eq!(states(&exe, home), expected, "{id}");
            assert_eq!(states(Path::new("/tmp/clawban-rex-hook"), home), None);
        }
    }
}
