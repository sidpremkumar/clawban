//! What differs between a dev build and the shipped app: the port, the files, and whether the bridge may launch the app.

use std::path::PathBuf;

use clawban_engine::for_mcp::DataRoot;
use serde::{Deserialize, Serialize};

/// The shipped app's bundle id.
pub const SHIPPED_BUNDLE: &str = "com.sidpremkumar.clawban";
const SHIPPED_PORT: u16 = 47821;
const DEV_PORT: u16 = 47822;

/// Which of the two it is, as `mcp.json` says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Beside the shipped app, and never in its way.
    Dev,
    /// The shipped app itself.
    Release,
}

/// Why a profile can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("a dev build can't use port {SHIPPED_PORT}, the shipped Clawban's")]
    ShippedPort,
}

/// How the server runs. Nothing else in the crate knows a port or a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpProfile {
    kind: Kind,
    port: u16,
    root: PathBuf,
    /// The stdio bridge that belongs to this build.
    pub bridge: PathBuf,
    /// This build's bundle id, if it has one.
    pub bundle: Option<String>,
}

impl McpProfile {
    /// A dev build with its data in `root`, which is never the shipped app's folder.
    pub fn dev(root: &DataRoot, bridge: impl Into<PathBuf>) -> Self {
        Self {
            kind: Kind::Dev,
            port: DEV_PORT,
            root: root.path().to_owned(),
            bridge: bridge.into(),
            bundle: None,
        }
    }

    /// The shipped app, with its data in `root`.
    pub fn release(root: impl Into<PathBuf>, bridge: impl Into<PathBuf>) -> Self {
        Self {
            kind: Kind::Release,
            port: SHIPPED_PORT,
            root: root.into(),
            bridge: bridge.into(),
            bundle: Some(SHIPPED_BUNDLE.to_owned()),
        }
    }

    /// The same on another port; 0 is any free one. For tests, which must not meet a running Clawban.
    pub fn on_port(mut self, port: u16) -> Result<Self, ProfileError> {
        if !self.may_use(port) {
            return Err(ProfileError::ShippedPort);
        }
        self.port = port;
        Ok(self)
    }

    /// The shipped app's port is its own, even when a dev build is given it by chance.
    pub const fn may_use(&self, port: u16) -> bool {
        matches!(self.kind, Kind::Release) || port != SHIPPED_PORT
    }

    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// The port to try first.
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Where the bridge finds the port and the token.
    pub fn config_file(&self) -> PathBuf {
        self.root.join("mcp.json")
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_dev_build_stays_off_the_shipped_apps_port_and_folder() {
        let root = DataRoot::new("/tmp/clawban-test").unwrap();
        let dev = McpProfile::dev(&root, "/tmp/bridge");
        assert_eq!((dev.kind(), dev.port()), (Kind::Dev, 47822));
        assert_eq!(dev.config_file(), Path::new("/tmp/clawban-test/mcp.json"));
        assert_eq!(dev.on_port(47821), Err(ProfileError::ShippedPort));

        // A profile can't be made without a root, and none leads there: not even by a link to a folder that isn't
        // there yet.
        let home = tempfile::tempdir().unwrap();
        let shipped = home.path().join("Library/Application Support/Clawban");
        std::fs::create_dir_all(&shipped).unwrap();
        let link = home.path().join("link");
        std::os::unix::fs::symlink(&shipped, &link).unwrap();
        let dangling = home.path().join("dangling");
        std::os::unix::fs::symlink(shipped.join("later"), &dangling).unwrap();
        let odd_case = home.path().join("library/application support/CLAWBAN/x");
        for folder in [shipped, link.join("later"), link, dangling, odd_case] {
            assert!(DataRoot::new(&folder).is_err(), "{folder:?}");
        }
    }

    #[test]
    fn the_shipped_app_keeps_its_port_and_files() {
        let root = Path::new("/tmp/home/Library/Application Support/Clawban");
        let release = McpProfile::release(root, "/tmp/bridge");
        assert_eq!((release.kind(), release.port()), (Kind::Release, 47821));
        assert_eq!(release.config_file(), root.join("mcp.json"));
        assert_eq!(release.bundle.as_deref(), Some(SHIPPED_BUNDLE));
    }
}
