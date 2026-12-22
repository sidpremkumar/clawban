//! Noticing that T3 Code's theme may have changed, by looking at its files' names, sizes and times. Nothing is opened.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::Paths;

/// A file's size, and when it was last written.
type Seen = (u64, Option<SystemTime>);

/// Remembers how the files looked last time.
#[derive(Debug)]
pub struct Watch {
    paths: Paths,
    last: Option<BTreeMap<PathBuf, Seen>>,
}

impl Watch {
    pub const fn new(paths: Paths) -> Self {
        Self { paths, last: None }
    }

    /// Whether any file came, went or was written since the last call. The first call always says yes.
    pub fn has_changed(&mut self) -> bool {
        let now = look(&self.paths);
        let changed = self.last.as_ref() != Some(&now);
        self.last = Some(now);
        changed
    }
}

fn look(paths: &Paths) -> BTreeMap<PathBuf, Seen> {
    let mut seen = BTreeMap::new();
    let mut note = |path: &Path| {
        if let Ok(meta) = fs::metadata(path) {
            seen.insert(path.to_owned(), (meta.len(), meta.modified().ok()));
        }
    };
    note(&paths.settings);
    note(&paths.environment_id);
    for folder in paths.databases.iter().chain([&paths.themes]) {
        for file in fs::read_dir(folder).into_iter().flatten().flatten() {
            note(&file.path());
        }
    }
    seen
}
