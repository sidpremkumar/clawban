//! What differs between a dev build and the shipped app: the port, the files, and whether the bridge may launch the app.

use std::path::{Path, PathBuf};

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
    #[error("a dev build can't keep its MCP files in the shipped Clawban's folder")]
    ShippedFolder,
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
    /// A dev build with its data in `root`.
    pub fn dev(root: impl Into<PathBuf>, bridge: impl Into<PathBuf>) -> Result<Self, ProfileError> {
        let root = root.into();
        // Where a link leads counts too.
        if is_shipped(&root) || root.canonicalize().is_ok_and(|real| is_shipped(&real)) {
            return Err(ProfileError::ShippedFolder);
        }
        Ok(Self {
            kind: Kind::Dev,
            port: DEV_PORT,
            root,
            bridge: bridge.into(),
            bundle: None,
        })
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

/// The shipped app's folder or anything in it, however the case is written: macOS ignores it.
fn is_shipped(path: &Path) -> bool {
    let names = path.components().map(|c| c.as_os_str().to_string_lossy());
    let names: Vec<String> = names.map(|name| name.to_lowercase()).collect();
    names
        .windows(2)
        .any(|two| two == ["application support", "clawban"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dev_build_stays_off_the_shipped_apps_port_and_folder() {
        let dev = McpProfile::dev("/tmp/clawban-test", "/tmp/bridge").unwrap();
        assert_eq!((dev.kind(), dev.port()), (Kind::Dev, 47822));
        assert_eq!(dev.config_file(), Path::new("/tmp/clawban-test/mcp.json"));
        assert_eq!(dev.on_port(47821), Err(ProfileError::ShippedPort));

        let home = tempfile::tempdir().unwrap();
        let shipped = home.path().join("Library/Application Support/Clawban");
        std::fs::create_dir_all(&shipped).unwrap();
        let link = home.path().join("link");
        std::os::unix::fs::symlink(&shipped, &link).unwrap();
        let odd_case = home.path().join("library/application support/CLAWBAN/x");
        for folder in [&shipped, &link, &odd_case] {
            let refused = McpProfile::dev(folder, "/tmp/bridge");
            assert_eq!(refused, Err(ProfileError::ShippedFolder), "{folder:?}");
        }
        let own = home
            .path()
            .join("Library/Application Support/Clawban-RuneDev");
        McpProfile::dev(own, "/tmp/bridge").unwrap();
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
