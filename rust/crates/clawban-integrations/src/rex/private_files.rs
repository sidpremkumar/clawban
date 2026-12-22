//! Files only this user may read: written in one step and read without following a link someone planted.

use std::ffi::{OsStr, OsString};
use std::fs::{DirBuilder, File};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, Stat};
use rustix::io::Errno;

const FOLDER: Mode = Mode::RWXU;
const FILE: Mode = Mode::RUSR.union(Mode::WUSR);

/// Why a file wasn't read or written.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// A link, a folder, a pipe, somebody else's file, or one that is too large.
    #[error("Refused {}: it is a link or not an ordinary file of yours.", .0.display())]
    Unsafe(PathBuf),
    #[error("{}: {reason}", path.display())]
    Io { path: PathBuf, reason: String },
}

impl FileError {
    pub(crate) fn io(path: &Path, error: impl Into<io::Error>) -> Self {
        let error = error.into();
        match error.raw_os_error().map(Errno::from_raw_os_error) {
            Some(Errno::LOOP | Errno::NOTDIR) => Self::Unsafe(path.to_owned()),
            _ => Self::Io {
                path: path.to_owned(),
                reason: error.to_string(),
            },
        }
    }
}

/// Makes `folder` when it's missing and closes it to everyone else.
pub fn private_folder(folder: &Path) -> Result<OwnedFd, FileError> {
    let failed = |error: io::Error| FileError::io(folder, error);
    if !folder.exists() {
        DirBuilder::new()
            .recursive(true)
            .mode(FOLDER.bits().into())
            .create(folder)
            .map_err(failed)?;
    }
    let opened = open_folder(folder)?;
    rustix::fs::fchmod(&opened, FOLDER).map_err(|error| failed(error.into()))?;
    Ok(opened)
}

/// Opens a folder that isn't a link.
pub fn open_folder(folder: &Path) -> Result<OwnedFd, FileError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    // Without the slash a path may end in, which would follow a link after all.
    let path: PathBuf = folder.components().collect();
    rustix::fs::open(&path, flags, Mode::empty()).map_err(|error| FileError::io(folder, error))
}

/// Replaces the file at `path`, whole or not at all, in a folder closed to everyone else.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    let (folder, name) = split(path)?;
    replace(&private_folder(folder)?, name, bytes, path, File::sync_all)
}

/// Replaces the file at `path` in a shared folder such as `~/.claude`, whose own permissions stay as they are.
pub fn write_in_shared_folder(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    let (folder, name) = split(path)?;
    std::fs::create_dir_all(folder).map_err(|error| FileError::io(folder, error))?;
    replace(&open_folder(folder)?, name, bytes, path, File::sync_all)
}

/// Adds `line` to the end of the file at `path`. The file moves to `<name>.1` first when it would grow over `most`.
pub fn append(path: &Path, line: &[u8], most: u64) -> Result<(), FileError> {
    let (folder, name) = split(path)?;
    let failed = |error: Errno| FileError::io(path, error);
    let folder = private_folder(folder)?;
    if let Some(there) = regular(&folder, name, path)? {
        let size = u64::try_from(there.st_size).unwrap_or(0);
        if size + line.len() as u64 > most {
            let mut rotated = OsString::from(name);
            rotated.push(".1");
            rustix::fs::renameat(&folder, name, &folder, &rotated).map_err(failed)?;
        }
    }
    let flags =
        OFlags::WRONLY | OFlags::CREATE | OFlags::APPEND | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = rustix::fs::openat(&folder, name, flags, FILE).map_err(failed)?;
    rustix::fs::fchmod(&file, FILE).map_err(failed)?;
    File::from(file)
        .write_all(line)
        .map_err(|error| FileError::io(path, error))
}

/// The contents of an ordinary file of at most `most` bytes that belongs to this user. `None` when there is none.
pub fn read(path: &Path, most: u64) -> Result<Option<Vec<u8>>, FileError> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match rustix::fs::open(path, flags, Mode::empty()) {
        Ok(file) => file,
        Err(Errno::NOENT) => return Ok(None),
        Err(error) => return Err(FileError::io(path, error)),
    };
    read_open(file, path, most).map(|(bytes, _)| Some(bytes))
}

/// Reads an opened file after checking what it is.
pub fn read_open(file: OwnedFd, path: &Path, most: u64) -> Result<(Vec<u8>, Stat), FileError> {
    let stat = checked(&file, path)?;
    let mut bytes = Vec::new();
    File::from(file)
        .take(most.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| FileError::io(path, error))?;
    if bytes.len() as u64 > most {
        return Err(FileError::Unsafe(path.to_owned()));
    }
    Ok((bytes, stat))
}

/// That an opened file is an ordinary one of this user's.
pub fn checked(file: &OwnedFd, path: &Path) -> Result<Stat, FileError> {
    let stat = rustix::fs::fstat(file).map_err(|error| FileError::io(path, error))?;
    let is_ours = stat.st_uid == rustix::process::getuid().as_raw();
    if is_ours && FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile {
        Ok(stat)
    } else {
        Err(FileError::Unsafe(path.to_owned()))
    }
}

/// Deletes the ordinary files in `folder` that `matches` picks by name and time of last change, in seconds since 1970.
/// Hidden files and links stay.
pub fn remove_matching(folder: &Path, matches: impl Fn(&str, i64) -> bool) {
    let Ok(opened) = open_folder(folder) else {
        return;
    };
    let Ok(entries) = Dir::read_from(&opened) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(|entry| Some(entry.ok()?.file_name().to_str().ok()?.to_owned()))
        .filter(|name| !name.starts_with('.'))
        .collect();
    for name in names {
        if let Ok(Some(stat)) = regular(&opened, name.as_ref(), folder)
            && matches(&name, stat.st_mtime)
        {
            let _ = rustix::fs::unlinkat(&opened, &name, AtFlags::empty());
        }
    }
}

fn split(path: &Path) -> Result<(&Path, &OsStr), FileError> {
    path.parent()
        .zip(path.file_name())
        .ok_or_else(|| FileError::Unsafe(path.to_owned()))
}

/// What is at `name`, which has to be an ordinary file if it's there.
fn regular(folder: &OwnedFd, name: &OsStr, path: &Path) -> Result<Option<Stat>, FileError> {
    match rustix::fs::statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => {
            Ok(Some(stat))
        }
        Ok(_) => Err(FileError::Unsafe(path.to_owned())),
        Err(Errno::NOENT) => Ok(None),
        Err(error) => Err(FileError::io(path, error)),
    }
}

/// Writes beside `name`, syncs, renames, then syncs the folder: whoever reads it, even after a crash, sees all of the old
/// file or all of the new. `sync` is `File::sync_all`, except in tests.
fn replace(
    folder: &OwnedFd,
    name: &OsStr,
    bytes: &[u8],
    path: &Path,
    sync: impl Fn(&File) -> io::Result<()>,
) -> Result<(), FileError> {
    regular(folder, name, path)?;
    let mut temporary = OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".{}.tmp", super::random_hex(8)));
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = rustix::fs::openat(folder, &temporary, flags, FILE)
        .map_err(|error| FileError::io(path, error))?;
    let written = rustix::fs::fchmod(&file, FILE)
        .map_err(io::Error::from)
        .and_then(|()| {
            let mut file = File::from(file);
            file.write_all(bytes)?;
            sync(&file)
        })
        .and_then(|()| Ok(rustix::fs::renameat(folder, &temporary, folder, name)?));
    if written.is_err() {
        let _ = rustix::fs::unlinkat(folder, &temporary, AtFlags::empty());
    }
    written.map_err(|error| FileError::io(path, error))?;
    // The rename itself has to reach the disk too. The content is safe either way, so a file system that can't sync a
    // folder is no reason to report a failed save.
    let _ = folder.try_clone().and_then(|f| sync(&File::from(f)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A folder with `settings.json` holding "old".
    fn settings() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "old").unwrap();
        (dir, path)
    }

    fn replace_syncing(
        path: &Path,
        sync: impl Fn(&File) -> io::Result<()>,
    ) -> Result<(), FileError> {
        let (folder, name) = split(path)?;
        replace(&open_folder(folder)?, name, b"newer", path, sync)
    }

    fn names(folder: &Path) -> Vec<OsString> {
        let entries = std::fs::read_dir(folder).unwrap();
        entries.map(|e| e.unwrap().file_name()).collect()
    }

    #[test]
    fn the_file_is_synced_before_the_rename_and_its_folder_after() {
        let (_dir, path) = settings();
        let synced = RefCell::new(Vec::new());
        replace_syncing(&path, |file| {
            let about = file.metadata()?;
            let size = about.is_file().then_some(about.len());
            let in_place = std::fs::read_to_string(&path)?;
            synced.borrow_mut().push((size, in_place));
            file.sync_all()
        })
        .unwrap();
        assert_eq!(
            synced.into_inner(),
            [(Some(5), "old".to_owned()), (None, "newer".to_owned())]
        );
    }

    #[test]
    fn a_file_that_cannot_be_synced_leaves_the_old_one_and_nothing_else() {
        let (dir, path) = settings();
        let refused = replace_syncing(&path, |_| Err(io::ErrorKind::StorageFull.into()));
        assert!(
            matches!(refused, Err(FileError::Io { path: at, .. }) if at == path),
            "the error names the file"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        assert_eq!(names(dir.path()), ["settings.json"]);
    }

    #[test]
    fn a_folder_that_cannot_be_synced_is_no_failed_save() {
        let (dir, path) = settings();
        replace_syncing(&path, |file| {
            if file.metadata()?.is_dir() {
                return Err(io::ErrorKind::Unsupported.into());
            }
            file.sync_all()
        })
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"newer");
        assert_eq!(names(dir.path()), ["settings.json"]);
    }
}
