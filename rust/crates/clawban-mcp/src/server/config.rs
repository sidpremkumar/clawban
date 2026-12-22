//! `mcp.json`: how the bridge finds the running server. Only the user can read it, since it holds the token.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::profile::{Kind, McpProfile, SHIPPED_BUNDLE};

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
    Io(#[from] io::Error),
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
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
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
    replace(&file, &serde_json::to_vec_pretty(&config)?)?;
    Ok(())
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
        let left = serde_json::to_vec_pretty(&config).map_err(io::Error::from);
        if left.and_then(|bytes| replace(&file, &bytes)).is_ok() {
            return;
        }
    }
    // Without a server behind it, it only misleads.
    let _ = std::fs::remove_file(file);
}

/// Replaces `file` with `bytes`, whole or not at all, for only the user to read. A link there is refused.
fn replace(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    if file.is_symlink() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(|_| io::ErrorKind::Other)?;
    let next = folder.join(format!(".mcp.json.{:016x}.tmp", u64::from_le_bytes(random)));
    let written = write_new(&next, bytes).and_then(|()| std::fs::rename(&next, file));
    if written.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    written
}

fn write_new(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    let mut file: File = options
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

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

    #[test]
    fn the_file_and_a_new_folder_are_private() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("new/mcp.json");
        replace(&file, b"{}").unwrap();
        assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o600, 0o700));
        // Also over one that anybody could read.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        replace(&file, b"{1}").unwrap();
        assert_eq!(mode(&file), 0o600);
    }

    #[test]
    fn a_failed_write_leaves_the_old_file_whole() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        replace(&file, b"old").unwrap();
        let folder = std::fs::Permissions::from_mode;
        std::fs::set_permissions(dir.path(), folder(0o500)).unwrap();
        let failed = replace(&file, b"new").is_err();
        std::fs::set_permissions(dir.path(), folder(0o700)).unwrap();
        assert!(failed);
        assert_eq!(std::fs::read(&file).unwrap(), b"old");

        // The rename is what fails here: nothing half written stays.
        let taken = dir.path().join("taken");
        std::fs::create_dir_all(taken.join("full")).unwrap();
        replace(&taken, b"new").unwrap_err();
        let names = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(names, 2, "only the file and the folder");
    }

    #[test]
    fn a_link_is_not_written_through() {
        let dir = tempfile::tempdir().unwrap();
        let (outside, file) = (dir.path().join("outside"), dir.path().join("mcp.json"));
        std::fs::write(&outside, "untouched").unwrap();
        std::os::unix::fs::symlink(&outside, &file).unwrap();
        replace(&file, b"new").unwrap_err();
        assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
    }

    #[test]
    fn a_dev_build_removes_the_file_and_the_shipped_app_leaves_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        let dev = McpProfile::dev(dir.path().join("dev"), "/tmp/bridge").unwrap();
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
        let dev = McpProfile::dev(dir.path(), "/tmp/bridge").unwrap();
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
