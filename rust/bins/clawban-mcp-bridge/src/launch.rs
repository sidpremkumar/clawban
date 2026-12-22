//! Opens the installed app, as the Swift app's bridge does. Only a bridge inside that app can.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::app::{LaunchError, Launcher};

const BUNDLE_ID: &str = "com.sidpremkumar.clawban";

/// The installed app this bridge is a part of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    app: PathBuf,
}

impl Installed {
    /// The app around `exe`, when it is the shipped one.
    pub fn around(exe: &Path) -> Option<Self> {
        let macos = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
        let contents = macos.parent()?;
        let info = std::fs::read_to_string(contents.join("Info.plist")).ok()?;
        (bundle_id(&info)? == BUNDLE_ID).then_some(())?;
        Some(Self {
            app: contents.parent()?.to_owned(),
        })
    }
}

fn bundle_id(info: &str) -> Option<&str> {
    let (_, after) = info.split_once("<key>CFBundleIdentifier</key>")?;
    let value = after.trim_start().strip_prefix("<string>")?;
    Some(value.split_once("</string>")?.0)
}

/// Runs `/usr/bin/open` with these arguments, and says whether it worked.
pub trait Open {
    fn open(&self, args: &[OsString]) -> bool;
}

#[derive(Clone, Copy, Debug)]
pub struct MacOpen;

impl Open for MacOpen {
    #[expect(
        clippy::disallowed_methods,
        reason = "the bridge can't import clawban-integrations, and opens nothing but the app it is in"
    )]
    fn open(&self, args: &[OsString]) -> bool {
        let mut open = std::process::Command::new("/usr/bin/open");
        // stdout carries protocol messages only.
        let null = std::process::Stdio::null;
        open.args(args).stdin(null()).stdout(null()).stderr(null());
        open.status().is_ok_and(|status| status.success())
    }
}

/// Opens it behind the window the user works in.
pub struct OpenInstalled<O> {
    pub installed: Installed,
    pub with: O,
}

impl<O: Open> Launcher for OpenInstalled<O> {
    fn launch(&self) -> Result<(), LaunchError> {
        let by_id = ["-g".into(), "-b".into(), BUNDLE_ID.into()];
        let by_path = ["-g".into(), self.installed.app.clone().into_os_string()];
        let is_open = self.with.open(&by_id) || self.with.open(&by_path);
        is_open.then_some(()).ok_or(LaunchError)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Writes down what it was asked, and works the `works`-th time.
    struct Fake {
        asked: RefCell<Vec<Vec<OsString>>>,
        works: usize,
    }

    impl Open for Fake {
        fn open(&self, args: &[OsString]) -> bool {
            self.asked.borrow_mut().push(args.to_vec());
            self.asked.borrow().len() == self.works
        }
    }

    fn launch(works: usize) -> (Result<(), LaunchError>, Vec<String>) {
        let launcher = OpenInstalled {
            installed: Installed {
                app: "/Apps/Clawban.app".into(),
            },
            with: Fake {
                asked: RefCell::default(),
                works,
            },
        };
        let result = launcher.launch();
        let asked = launcher.with.asked.borrow();
        let line = |args: &Vec<OsString>| args.join(" ".as_ref()).to_string_lossy().into_owned();
        (result, asked.iter().map(line).collect())
    }

    #[test]
    fn it_is_opened_by_its_id_and_else_by_where_the_bridge_is() {
        let by_id = "-g -b com.sidpremkumar.clawban".to_owned();
        let by_path = "-g /Apps/Clawban.app".to_owned();
        assert_eq!(launch(1), (Ok(()), vec![by_id.clone()]));
        assert_eq!(launch(2), (Ok(()), vec![by_id.clone(), by_path.clone()]));
        assert_eq!(launch(0), (Err(LaunchError), vec![by_id, by_path]));
    }

    #[test]
    fn only_the_shipped_apps_bridge_may_open_it() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Clawban.app");
        let macos = app.join("Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        let exe = macos.join("clawban-mcp");
        assert_eq!(Installed::around(&exe), None);
        for (id, is_shipped) in [
            (BUNDLE_ID, true),
            ("com.sidpremkumar.clawban.runelab", false),
            ("com.example.lab", false),
        ] {
            let info = format!(
                "<plist><dict>\n<key>CFBundleIdentifier</key>\n\t<string>{id}</string></dict></plist>"
            );
            std::fs::write(app.join("Contents/Info.plist"), info).unwrap();
            let expected = is_shipped.then(|| Installed { app: app.clone() });
            assert_eq!(Installed::around(&exe), expected, "{id}");
        }
        assert_eq!(Installed::around(Path::new("/tmp/clawban-mcp")), None);
    }
}
