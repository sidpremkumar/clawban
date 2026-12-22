//! The lock that keeps two processes from writing one data folder.

use std::fs::File;
use std::io::{Read, Seek, Write};

use rustix::fs::{FlockOperation, Mode, OFlags};

use crate::atomic::{self, WriteError};
use crate::paths::DataRoot;

/// Why the data folder can't be used.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// `pid` is the other copy's process, when it left a note.
    #[error("another copy of Clawban is using this data folder")]
    Held { pid: Option<u32> },
    /// Refused rather than risking two writers.
    #[error("can't open the data folder's lock: {0}")]
    Unopenable(#[source] std::io::Error),
    #[error(transparent)]
    Folder(#[from] WriteError),
}

/// A data folder only this value may write to. Everything that writes boards needs one; the lock goes with it, and
/// with the process however that ends.
#[derive(Debug)]
pub struct LockedRoot {
    root: DataRoot,
    /// The lock lasts as long as this stays open.
    _file: File,
}

impl LockedRoot {
    /// Makes the folder when it's missing and locks it. Doesn't wait for another copy to finish.
    pub fn acquire(root: DataRoot) -> Result<Self, LockError> {
        root.create()?;
        let file = take(&root)?;
        atomic::remove_leftovers(root.path());
        Ok(Self { root, _file: file })
    }

    pub const fn root(&self) -> &DataRoot {
        &self.root
    }
}

fn take(root: &DataRoot) -> Result<File, LockError> {
    let flags = OFlags::CREATE | OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let file = rustix::fs::open(root.lock_file(), flags, Mode::RUSR | Mode::WUSR)
        .map_err(|e| LockError::Unopenable(e.into()))?;
    let mut file = File::from(file);
    match rustix::fs::flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => {}
        Err(rustix::io::Errno::WOULDBLOCK) => {
            let mut note = String::new();
            let read = file.read_to_string(&mut note);
            let pid = read.ok().and_then(|_| note.trim().parse().ok());
            return Err(LockError::Held { pid });
        }
        Err(e) => return Err(LockError::Unopenable(e.into())),
    }
    // Only a note for the other copy's message: the lock holds without it.
    let _ = file
        .set_len(0)
        .and_then(|()| file.rewind())
        .and_then(|()| write!(file, "{}", std::process::id()));
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(dir: &tempfile::TempDir) -> DataRoot {
        DataRoot::new(dir.path().join("data")).unwrap()
    }

    // SingleCopyLockTests
    #[test]
    fn the_first_copy_takes_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        assert!(LockedRoot::acquire(root(&dir)).is_ok());
    }

    #[test]
    fn another_holder_blocks_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        root.create().unwrap();
        // Another process's descriptor on the same file: flock conflicts across open file descriptions.
        let other = File::create(root.lock_file()).unwrap();
        rustix::fs::flock(&other, FlockOperation::NonBlockingLockExclusive).unwrap();
        let refused = LockedRoot::acquire(root.clone()).unwrap_err();
        assert!(matches!(refused, LockError::Held { pid: None }));

        drop(other);
        assert!(LockedRoot::acquire(root).is_ok());
    }

    #[test]
    fn within_a_process_only_the_holder_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let first = LockedRoot::acquire(root(&dir)).unwrap();
        let refused = LockedRoot::acquire(root(&dir)).unwrap_err();
        let me = std::process::id();
        assert!(matches!(refused, LockError::Held { pid: Some(pid) } if pid == me));
        // The one that was refused didn't take the lock with it.
        assert!(LockedRoot::acquire(root(&dir)).is_err());
        drop(first);
        assert!(LockedRoot::acquire(root(&dir)).is_ok());
    }

    #[test]
    fn an_unopenable_lock_refuses_rather_than_risks_two_writers() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        std::fs::create_dir_all(root.lock_file()).unwrap();
        let refused = LockedRoot::acquire(root).unwrap_err();
        assert!(matches!(refused, LockError::Unopenable(_)));
    }
}
