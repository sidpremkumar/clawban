//! Where Clawban's data folder is. Dev builds never touch the shipped app's folder (rust/AGENTS.md); the shipped app
//! itself takes over the one the Swift app left.

use std::path::{Component, Path, PathBuf};

use clawban_domain::time::Timestamp;

use crate::atomic::{self, WriteError};

/// The folder dev builds use, in `~/Library/Application Support`.
const DEV_FOLDER: &str = "Clawban-RuneDev";
const APP_SUPPORT: &str = "Application Support";
/// The Swift app's folder.
const SHIPPED_FOLDER: &str = "Clawban";

/// The data folder `$CLAWBAN_HOME` names, if it is set and not empty.
#[expect(clippy::disallowed_methods, reason = "the one reader of CLAWBAN_HOME")]
pub fn home_override() -> Option<PathBuf> {
    std::env::var_os("CLAWBAN_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Why a folder can't hold Clawban's data.
#[derive(Debug, thiserror::Error)]
pub enum RootError {
    #[error("the data folder has to be an absolute path without `..`")]
    NotAbsolute,
    #[error("the data folder is the shipped Clawban's own, which this build must not write to")]
    ShippedApp,
    #[error("can't look at the data folder: {0}")]
    Io(#[from] std::io::Error),
}

/// The folder everything is kept in. It can't be the shipped app's folder or anything inside it, so no write that
/// goes through a `DataRoot` lands there, except in the shipped app itself: see [`Self::of_the_shipped_app`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataRoot(PathBuf);

impl DataRoot {
    /// The folder at `path`, which doesn't have to exist yet.
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, RootError> {
        let path = path.into();
        if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
            return Err(RootError::NotAbsolute);
        }
        // Both spellings are checked: a link's own path, and where it leads.
        if is_shipped(&path) || is_shipped(&resolved(&path)?) {
            return Err(RootError::ShippedApp);
        }
        Ok(Self(path))
    }

    /// A dev build's folder: `overridden` (see [`home_override`]), else its own one under `user_home`.
    pub fn for_dev(overridden: Option<PathBuf>, user_home: &Path) -> Result<Self, RootError> {
        Self::new(
            overridden
                .unwrap_or_else(|| user_home.join("Library").join(APP_SUPPORT).join(DEV_FOLDER)),
        )
    }

    /// The shipped app's own folder. Only the build that is the shipped app may ask for it.
    pub fn of_the_shipped_app(user_home: &Path) -> Result<Self, RootError> {
        if !user_home.is_absolute() {
            return Err(RootError::NotAbsolute);
        }
        let support = user_home.join("Library").join(APP_SUPPORT);
        Ok(Self(support.join(SHIPPED_FOLDER)))
    }

    /// Makes the folder, private to the user, when it isn't there.
    pub fn create(&self) -> Result<(), WriteError> {
        atomic::create_private_dir(&self.0)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn workspace(&self) -> PathBuf {
        self.0.join("workspace.json")
    }

    /// The Swift app's boards. They are only read.
    pub fn swift_store(&self) -> PathBuf {
        self.0.join("store.json")
    }

    /// The token for T3's server, where the Swift app keeps it too.
    pub fn t3_token(&self) -> PathBuf {
        self.0.join("t3-token")
    }

    pub fn settings(&self) -> PathBuf {
        self.0.join("settings.json")
    }

    pub fn ui_state(&self) -> PathBuf {
        self.0.join("ui-state.json")
    }

    pub fn secrets(&self) -> PathBuf {
        self.0.join("secrets.json")
    }

    pub fn lock_file(&self) -> PathBuf {
        self.0.join("store.lock")
    }

    /// `<stem>-<time>.json`, or with a number after the time when that name is taken.
    pub(crate) fn dated(&self, stem: &str, now: Timestamp) -> PathBuf {
        self.dated_with(stem, now, ".json")
    }

    /// The same with another ending, or none for a folder.
    pub(crate) fn dated_with(&self, stem: &str, now: Timestamp, ending: &str) -> PathBuf {
        let time: String = now
            .to_string()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        let first = self.0.join(format!("{stem}-{time}{ending}"));
        if !first.exists() {
            return first;
        }
        (2..)
            .map(|n| self.0.join(format!("{stem}-{time}-{n}{ending}")))
            .find(|path| !path.exists())
            .unwrap_or(first)
    }
}

/// `path` with the links in the part of it that exists followed.
fn resolved(path: &Path) -> Result<PathBuf, std::io::Error> {
    for existing in path.ancestors() {
        match existing.canonicalize() {
            Ok(real) => {
                let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
                return Ok(real.join(rest));
            }
            // A link that leads nowhere: something could still be written through it.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !existing.is_symlink() => {}
            Err(e) => return Err(e),
        }
    }
    Ok(path.to_owned())
}

/// The shipped app's folder or anything in it, however the case is written: macOS ignores it.
fn is_shipped(path: &Path) -> bool {
    let names: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    names
        .windows(2)
        .any(|w| w[0] == APP_SUPPORT.to_lowercase() && w[1] == SHIPPED_FOLDER.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_apps_folder_is_refused_however_it_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let shipped = dir.path().join("Library/Application Support/Clawban");
        std::fs::create_dir_all(&shipped).unwrap();
        let link = dir.path().join("elsewhere");
        std::os::unix::fs::symlink(&shipped, &link).unwrap();
        let dangling = dir.path().join("dangling");
        std::os::unix::fs::symlink(shipped.join("later"), &dangling).unwrap();

        for refused in [
            shipped.clone(),
            shipped.join(""),
            shipped.join("canvases"),
            dir.path().join("Library/application support/CLAWBAN/new"),
            link.clone(),
            link.join("deeper/still"),
        ] {
            let error = DataRoot::new(&refused).unwrap_err();
            assert!(matches!(error, RootError::ShippedApp), "{refused:?}");
        }
        assert!(DataRoot::new(dangling).is_err());
        assert!(matches!(
            DataRoot::new(shipped.join("../Clawban")),
            Err(RootError::NotAbsolute)
        ));
        assert!(matches!(DataRoot::new("data"), Err(RootError::NotAbsolute)));
    }

    #[test]
    fn a_dev_build_has_its_own_folder_unless_told_otherwise() {
        let home = Path::new("/Users/example");
        let own = DataRoot::for_dev(None, home).unwrap();
        assert_eq!(
            own.path(),
            Path::new("/Users/example/Library/Application Support/Clawban-RuneDev")
        );
        let told = DataRoot::for_dev(Some("/tmp/claw".into()), home).unwrap();
        assert_eq!(told.path(), Path::new("/tmp/claw"));
        assert!(
            DataRoot::for_dev(Some(home.join("Library/Application Support/Clawban")), home)
                .is_err()
        );
    }
}
