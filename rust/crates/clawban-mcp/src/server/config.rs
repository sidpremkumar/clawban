//! `mcp.json`: how the bridge finds the running server. Only the user can read it, since it holds the token.

use std::path::Path;

use clawban_engine::for_mcp::private_files;
use serde::{Deserialize, Serialize};

use crate::profile::{Kind, McpProfile, SHIPPED_BUNDLE};

/// Far more than the file ever holds.
const MOST_BYTES: u64 = 64 * 1024;

/// What the file says. The Swift app writes it without a profile.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub bridge: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Kind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Config");
        out.field("pid", &self.pid).field("port", &self.port);
        out.field("profile", &self.profile).finish_non_exhaustive()
    }
}

/// Why the file wasn't written.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("Another Clawban is running; its MCP bridge stays in place.")]
    AnotherRuns,
    #[error("Couldn't write mcp.json: {0}")]
    File(String),
    #[error("Couldn't write mcp.json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Whether a build may take the file over from who wrote it. The shipped app always may. Another only when no shipped
/// app that still runs owns it, or every captain's tools would lead to a copy with other boards.
fn may_write(
    bundle: Option<&str>,
    own_pid: u32,
    owner: Option<(u32, Option<&str>)>,
    is_alive: impl Fn(u32) -> bool,
) -> bool {
    if bundle == Some(SHIPPED_BUNDLE) {
        return true;
    }
    let Some((pid, owner)) = owner else {
        return true;
    };
    // An older shipped app didn't write its bundle id.
    pid == own_pid || !is_alive(pid) || owner.is_some_and(|owner| owner != SHIPPED_BUNDLE)
}

fn is_alive(pid: u32) -> bool {
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw);
    // One that may not be signalled is there too.
    pid.is_some_and(|pid| rustix::process::test_kill_process(pid) != Err(rustix::io::Errno::SRCH))
}

fn read(file: &Path) -> Option<Config> {
    let bytes = private_files::read(file, MOST_BYTES).ok()??;
    serde_json::from_slice(&bytes).ok()
}

fn save(file: &Path, config: &Config) -> Result<(), ConfigError> {
    let bytes = serde_json::to_vec_pretty(config)?;
    private_files::write(file, &bytes).map_err(|why| ConfigError::File(why.to_string()))
}

fn is_ours(config: &Config) -> bool {
    config.pid == Some(std::process::id())
}

/// Says where the server is.
pub(super) fn write(profile: &McpProfile, port: u16, token: &str) -> Result<(), ConfigError> {
    let file = profile.config_file();
    let there = read(&file);
    // A dev build writes its profile, so it is never taken for an older shipped app.
    let owner = there.as_ref().and_then(|c| {
        let bundle = match c.profile {
            Some(Kind::Dev) => Some("dev"),
            _ => c.bundle.as_deref(),
        };
        Some((c.pid?, bundle))
    });
    if !may_write(
        profile.bundle.as_deref(),
        std::process::id(),
        owner,
        is_alive,
    ) {
        return Err(ConfigError::AnotherRuns);
    }
    let config = Config {
        bridge: profile.bridge.display().to_string(),
        bundle: profile.bundle.clone(),
        pid: Some(std::process::id()),
        port: Some(port),
        profile: Some(profile.kind()),
        token: Some(token.to_owned()),
    };
    save(&file, &config)
}

/// Takes the port and the token back, if they are still this server's. The shipped app leaves a file that says so, by
/// which the bridge knows it may launch it again.
pub(super) fn withdraw(profile: &McpProfile) {
    let file = profile.config_file();
    let Some(mut config) = read(&file).filter(is_ours) else {
        return;
    };
    if profile.kind() == Kind::Release {
        (config.pid, config.port, config.token) = (None, None, None);
        if save(&file, &config).is_ok() {
            return;
        }
    }
    // Without a server behind it, it only misleads.
    let _ = std::fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use clawban_engine::for_mcp::DataRoot;

    use super::*;

    const OTHER: Option<&str> = Some("com.sidpremkumar.clawban.demotest");
    const SHIPPED: Option<&str> = Some(SHIPPED_BUNDLE);

    fn mode(path: &Path) -> u32 {
        std::fs::symlink_metadata(path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    }

    #[test]
    fn the_shipped_app_always_takes_the_file() {
        for owner in [SHIPPED, OTHER, None] {
            assert!(may_write(SHIPPED, 1, Some((2, owner)), |_| true));
        }
    }

    #[test]
    fn another_build_leaves_the_file_to_a_running_shipped_app() {
        for owner in [SHIPPED, None] {
            assert!(!may_write(OTHER, 1, Some((2, owner)), |_| true));
            assert!(!may_write(None, 1, Some((2, owner)), |_| true));
        }
    }

    #[test]
    fn another_build_takes_the_file_when_nothing_running_holds_it() {
        assert!(may_write(OTHER, 1, None, |_| true));
        assert!(may_write(OTHER, 1, Some((2, SHIPPED)), |_| false));
        assert!(may_write(OTHER, 1, Some((1, SHIPPED)), |_| true));
        assert!(may_write(
            OTHER,
            1,
            Some((2, Some("com.example.other"))),
            |_| true
        ));
    }

    fn dev(folder: &Path) -> McpProfile {
        McpProfile::dev(&DataRoot::new(folder).unwrap(), "/tmp/bridge")
    }

    #[test]
    fn the_file_and_a_new_folder_are_private() {
        let dir = tempfile::tempdir().unwrap();
        let dev = dev(&dir.path().join("new"));
        let file = dev.config_file();
        write(&dev, 5, "sample").unwrap();
        assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o600, 0o700));
        // Also over one that anybody could read.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        write(&dev, 6, "sample").unwrap();
        assert_eq!(mode(&file), 0o600);
    }

    #[test]
    fn a_link_is_neither_read_nor_written_through() {
        let dir = tempfile::tempdir().unwrap();
        let dev = dev(&dir.path().join("dev"));
        write(&dev, 5, "sample").unwrap();
        let (file, outside) = (dev.config_file(), dir.path().join("outside.json"));
        std::fs::rename(&file, &outside).unwrap();
        let before = std::fs::read(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, &file).unwrap();

        assert!(read(&file).is_none());
        assert!(matches!(write(&dev, 6, "new"), Err(ConfigError::File(_))));
        withdraw(&dev);
        assert!(file.is_symlink());
        assert_eq!(std::fs::read(&outside).unwrap(), before);
        // Nor when it leads to nothing yet.
        std::fs::remove_file(&outside).unwrap();
        assert!(matches!(write(&dev, 6, "new"), Err(ConfigError::File(_))));
        assert!(!outside.exists());
    }

    #[test]
    fn a_dev_build_removes_the_file_and_the_shipped_app_leaves_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        let dev = dev(&dir.path().join("dev"));
        write(&dev, 5, "sample").unwrap();
        // A second dev copy with the same folder may take over: it is told apart from an older shipped app.
        write(&dev, 6, "sample").unwrap();
        assert_eq!(read(&dev.config_file()).unwrap().port, Some(6));
        withdraw(&dev);
        assert!(!dev.config_file().exists());

        let release = McpProfile::release(dir.path().join("release"), "/tmp/bridge");
        write(&release, 5, "sample").unwrap();
        withdraw(&release);
        let left = read(&release.config_file()).unwrap();
        assert_eq!(left.profile, Some(Kind::Release));
        assert!(left.port.is_none() && left.token.is_none() && left.pid.is_none());
    }

    #[test]
    fn somebody_elses_file_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let dev = dev(dir.path());
        // Process 1 always runs. Without a bundle id or a profile it is taken for an older shipped app.
        let theirs = r#"{"pid":1,"port":5,"token":"sample","bridge":"b"}"#;
        std::fs::write(dev.config_file(), theirs).unwrap();
        assert!(matches!(
            write(&dev, 6, "sample"),
            Err(ConfigError::AnotherRuns)
        ));
        withdraw(&dev);
        assert_eq!(std::fs::read_to_string(dev.config_file()).unwrap(), theirs);
    }
}
