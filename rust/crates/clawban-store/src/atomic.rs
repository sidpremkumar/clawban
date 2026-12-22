//! Atomic file replacement: write beside the target, sync, rename. Every file is private to the user (0600), every
//! folder made here too (0700), and a link planted where a file goes is never followed.

use std::fs::{DirBuilder, File};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags};

const SUFFIX: &str = ".clawban-tmp";

/// A file couldn't be written. The file that was there before is as it was.
#[derive(Debug, thiserror::Error)]
#[error("can't write {}: {source}", name(path))]
pub struct WriteError {
    pub path: PathBuf,
    pub source: std::io::Error,
}

/// A file couldn't be read.
#[derive(Debug, thiserror::Error)]
#[error("can't read {}: {source}", name(path))]
pub struct ReadError {
    pub path: PathBuf,
    pub source: std::io::Error,
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// New content on disk beside its target, not yet in its place. Dropping it leaves the target alone.
#[derive(Debug)]
struct Staged {
    temp: PathBuf,
    target: PathBuf,
    done: bool,
}

/// Replaces `path` with `bytes`: whoever reads it, even after a crash, sees all of the old file or all of the new.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    stage(path, bytes)
        .and_then(Staged::commit)
        .map_err(|source| WriteError {
            path: path.to_owned(),
            source,
        })
}

fn stage(target: &Path, bytes: &[u8]) -> std::io::Result<Staged> {
    let file_name = target
        .file_name()
        .ok_or(ErrorKind::InvalidInput)?
        .to_string_lossy();
    let mut random = [0; 4];
    getrandom::fill(&mut random).map_err(|_| ErrorKind::Other)?;
    let random = u32::from_le_bytes(random);
    let temp = target.with_file_name(format!(".{file_name}.{random:08x}{SUFFIX}"));
    let flags = OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut file = File::from(rustix::fs::open(&temp, flags, Mode::RUSR | Mode::WUSR)?);
    let staged = Staged {
        temp,
        target: target.to_owned(),
        done: false,
    };
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(staged)
}

impl Staged {
    fn commit(mut self) -> std::io::Result<()> {
        std::fs::rename(&self.temp, &self.target)?;
        self.done = true;
        // The rename itself has to reach the disk too. The content is safe either way, so a file system that can't
        // sync a folder is no reason to report a failed save.
        if let Some(folder) = self.target.parent() {
            let _ = File::open(folder).and_then(|f| f.sync_all());
        }
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_file(&self.temp);
        }
    }
}

/// The file's content, or `None` when there is no file. A link is an error.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, ReadError> {
    let failed = |source| ReadError {
        path: path.to_owned(),
        source,
    };
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = match rustix::fs::open(path, flags, Mode::empty()) {
        Ok(file) => file,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(error) => return Err(failed(error.into())),
    };
    let mut bytes = Vec::new();
    File::from(file).read_to_end(&mut bytes).map_err(failed)?;
    Ok(Some(bytes))
}

/// Makes `path` and whatever is missing above it, private to the user.
pub fn create_private_dir(path: &Path) -> Result<(), WriteError> {
    let mut dirs = DirBuilder::new();
    dirs.recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|source| WriteError {
            path: path.to_owned(),
            source,
        })
}

/// Makes `path`, a folder inside the data folder, and takes away anyone else's access to it. A link is refused.
pub(crate) fn create_inner_dir(path: &Path) -> Result<(), WriteError> {
    let failed = |source| WriteError {
        path: path.to_owned(),
        source,
    };
    if path.is_symlink() {
        return Err(failed(ErrorKind::AlreadyExists.into()));
    }
    create_private_dir(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).map_err(failed)
}

/// Deletes what a crash between writing and renaming left in `folder`. Only for the holder of the folder's lock:
/// anyone else could delete a file that is just being written.
pub(crate) fn remove_leftovers(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') && name.ends_with(SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(dir).unwrap();
        entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_crash_before_the_rename_leaves_the_old_file_valid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.json");
        write(&path, b"old").unwrap();
        // The process dies here: nothing is dropped, nothing is cleaned up.
        std::mem::forget(stage(&path, b"new, and much longer").unwrap());
        assert_eq!(read(&path).unwrap().unwrap(), b"old");
        assert_eq!(names(dir.path()).len(), 2);

        remove_leftovers(dir.path());
        assert_eq!(names(dir.path()), ["workspace.json"]);
        write(&path, b"newer").unwrap();
        assert_eq!(read(&path).unwrap().unwrap(), b"newer");
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("taken");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("inside"), "x").unwrap();
        write(&folder, b"a file can't replace a full folder").unwrap_err();
        assert_eq!(names(dir.path()), ["taken"]);
    }

    #[test]
    fn a_panic_before_the_rename_leaves_the_old_file_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.json");
        write(&path, b"old").unwrap();
        let panicked = std::panic::catch_unwind(|| {
            let _staged = stage(&path, b"new").unwrap();
            panic!("halfway");
        });
        assert!(panicked.is_err());
        assert_eq!(read(&path).unwrap().unwrap(), b"old");
        assert_eq!(names(dir.path()), ["workspace.json"]);
    }

    #[test]
    fn files_are_private_and_links_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        std::fs::write(&outside, "untouched").unwrap();
        let path = dir.path().join("secrets.json");
        std::os::unix::fs::symlink(&outside, &path).unwrap();
        read(&path).unwrap_err();

        write(&path, b"{}").unwrap();
        assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
        let found = std::fs::symlink_metadata(&path).unwrap();
        assert!(found.is_file());
        assert_eq!(found.permissions().mode() & 0o777, 0o600);
        assert!(read(&dir.path().join("absent")).unwrap().is_none());
    }
}
