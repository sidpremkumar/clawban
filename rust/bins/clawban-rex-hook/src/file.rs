//! Writing a file only this user can read, in one step, without following a link someone planted.

use std::ffi::OsStr;
use std::fs::DirBuilder;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use rustix::fs::{AtFlags, FileType, Mode, OFlags};
use rustix::io::Errno;

const PRIVATE_FOLDER: Mode = Mode::RWXU;
const PRIVATE_FILE: Mode = Mode::RUSR.union(Mode::WUSR);

/// Puts `bytes` in `folder/name`, whole or not at all. `unique` tells two writes by one process apart.
pub fn replace(folder: &Path, name: &str, bytes: &[u8], unique: u64) -> io::Result<()> {
    let folder = private_folder(folder)?;
    match rustix::fs::statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(there) if FileType::from_raw_mode(there.st_mode) != FileType::RegularFile => {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(error) => return Err(error.into()),
    }
    let temporary = format!(".{name}.{}.{unique:x}.tmp", std::process::id());
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = rustix::fs::openat(&folder, &temporary, flags, PRIVATE_FILE)?;
    let written = write_all(&file, bytes).and_then(|()| {
        // The process's umask doesn't get a say.
        rustix::fs::fchmod(&file, PRIVATE_FILE)?;
        Ok(rustix::fs::renameat(&folder, &temporary, &folder, name)?)
    });
    if written.is_err() {
        let _ = rustix::fs::unlinkat(&folder, &temporary, AtFlags::empty());
    }
    written
}

/// Opens `folder`, making it first when it's missing, and closes it to everyone else.
fn private_folder(folder: &Path) -> io::Result<OwnedFd> {
    if !folder.exists() {
        let mut builder = DirBuilder::new();
        builder.recursive(true).mode(PRIVATE_FOLDER.bits().into());
        builder.create(folder)?;
    }
    // With a slash at its end a link would be followed after all.
    let path = folder.as_os_str().as_bytes();
    let end = path.iter().rposition(|b| *b != b'/').map_or(1, |at| at + 1);
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let opened = rustix::fs::open(OsStr::from_bytes(&path[..end]), flags, Mode::empty())?;
    rustix::fs::fchmod(&opened, PRIVATE_FOLDER)?;
    Ok(opened)
}

fn write_all(file: &OwnedFd, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        match rustix::io::write(file, bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(written) => bytes = &bytes[written..],
            Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
