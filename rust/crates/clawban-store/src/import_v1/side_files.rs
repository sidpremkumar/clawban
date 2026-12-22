//! The files beside `store.json` that boards refer to: canvas pages, icons, handoff digests and the outbox.

use std::fmt;
use std::path::Path;

use crate::atomic::{self, WriteError};
use crate::paths::DataRoot;

const FOLDERS: [&str; 3] = ["canvases", "icons", "digests"];
const OUTBOX: &str = "outbox.json";
/// Swift keeps no folders inside these; this only stops at something odd.
const MAX_DEPTH: usize = 4;

/// How many files came along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SideFiles {
    pub canvases: usize,
    pub icons: usize,
    pub digests: usize,
    pub outbox: usize,
    /// Links, and files that couldn't be read.
    pub skipped: usize,
}

impl fmt::Display for SideFiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Files beside it: {} canvases, {} icons, {} digests, {} outbox; {} skipped",
            self.canvases, self.icons, self.digests, self.outbox, self.skipped
        )
    }
}

/// Counts what [`copy`] would copy.
pub fn count(from: &Path) -> SideFiles {
    let mut nothing = |_: &Path, _: &Path| Ok(true);
    // Counting writes nothing, so it has nothing to fail at.
    visit(from, &mut nothing).unwrap_or_default()
}

/// Copies the files beside the Swift app's store into `root`.
pub fn copy(from: &Path, root: &DataRoot) -> Result<SideFiles, WriteError> {
    copy_to(from, root.path())
}

/// The same into any folder that is there.
pub(crate) fn copy_to(from: &Path, to: &Path) -> Result<SideFiles, WriteError> {
    visit(from, &mut |file, relative| {
        let target = to.join(relative);
        // Each folder on the way is checked, so a link in the new folder can't lead the copy somewhere else.
        let mut folder = to.to_owned();
        for part in relative.parent().into_iter().flat_map(Path::components) {
            folder.push(part);
            atomic::create_inner_dir(&folder)?;
        }
        let Ok(bytes) = std::fs::read(file) else {
            return Ok(false);
        };
        atomic::write(&target, &bytes)?;
        Ok(true)
    })
}

/// Handles one file, given its path and its path below the store's folder; `false` when it had to be skipped.
type Handle<'a> = &'a mut dyn FnMut(&Path, &Path) -> Result<bool, WriteError>;

fn visit(from: &Path, handle: Handle<'_>) -> Result<SideFiles, WriteError> {
    let mut skipped = 0;
    let mut in_folder = |name: &str| -> Result<usize, WriteError> {
        let mut copied = 0;
        walk(from, Path::new(name), 0, handle, &mut copied, &mut skipped)?;
        Ok(copied)
    };
    let [canvases, icons, digests] = FOLDERS;
    let (canvases, icons, digests) = (in_folder(canvases)?, in_folder(icons)?, in_folder(digests)?);
    let outbox = in_folder(OUTBOX)?;
    Ok(SideFiles {
        canvases,
        icons,
        digests,
        outbox,
        skipped,
    })
}

fn walk(
    from: &Path,
    relative: &Path,
    depth: usize,
    handle: Handle<'_>,
    copied: &mut usize,
    skipped: &mut usize,
) -> Result<(), WriteError> {
    let path = from.join(relative);
    let Ok(found) = path.symlink_metadata() else {
        return Ok(());
    };
    if found.is_file() {
        if handle(&path, relative)? {
            *copied += 1;
        } else {
            *skipped += 1;
        }
    } else if found.is_dir() && depth < MAX_DEPTH {
        let Ok(entries) = std::fs::read_dir(&path) else {
            *skipped += 1;
            return Ok(());
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            // Finder's own notes about a folder.
            if name != ".DS_Store" {
                walk(
                    from,
                    &relative.join(name),
                    depth + 1,
                    handle,
                    copied,
                    skipped,
                )?;
            }
        }
    } else {
        *skipped += 1;
    }
    Ok(())
}
