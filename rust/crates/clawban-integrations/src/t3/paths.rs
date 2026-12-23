//! Where T3 Code keeps its files.

use std::path::{Path, PathBuf};

/// T3's home folder and the files in it that Clawban reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct T3Paths {
    home: PathBuf,
}

impl T3Paths {
    /// T3's files under `t3_home`.
    pub fn new(t3_home: impl Into<PathBuf>) -> Self {
        Self {
            home: t3_home.into(),
        }
    }

    /// T3's files where it keeps them for the user whose home folder is `user_home`: `~/.t3`.
    pub fn of_user(user_home: &Path) -> Self {
        Self::new(user_home.join(".t3"))
    }

    /// The `t3` command.
    pub fn launcher(&self) -> PathBuf {
        self.home.join("bin/t3")
    }

    /// The state database.
    pub fn database(&self) -> PathBuf {
        self.home.join("userdata/statev2.sqlite")
    }

    /// Which port the running server listens on.
    pub fn server_runtime(&self) -> PathBuf {
        self.home.join("userdata/server-runtime.json")
    }

    /// The user's T3 settings.
    pub fn settings(&self) -> PathBuf {
        self.home.join("userdata/settings.json")
    }

    /// Images and pages in threads.
    pub fn attachments(&self) -> PathBuf {
        self.home.join("userdata/attachments")
    }

    /// What each provider offers.
    pub fn caches(&self) -> PathBuf {
        self.home.join("caches")
    }
}
