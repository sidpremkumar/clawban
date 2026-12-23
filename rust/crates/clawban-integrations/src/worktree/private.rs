//! Files git ignores that would be gone with a worktree: an `.env`, a local database.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

/// Folders a build or an install makes again.
const MADE_AGAIN: [&str; 9] = [
    "build",
    "target",
    "node_modules",
    ".build",
    "DerivedData",
    "dist",
    ".next",
    ".venv",
    "__pycache__",
];

/// Which of the `ignored` files and folders, as git lists them, hold something the `project` folder doesn't have at the
/// same place. Paths are relative to `worktree`. Git lists a folder as a whole only when nothing in it is tracked.
pub(super) fn only_here(worktree: &Path, project: &Path, ignored: &[PathBuf]) -> Vec<PathBuf> {
    let mut look = Look {
        worktree,
        project,
        found: Vec::new(),
    };
    for path in ignored {
        look.at(path);
    }
    look.found
}

struct Look<'a> {
    worktree: &'a Path,
    project: &'a Path,
    found: Vec<PathBuf>,
}

impl Look<'_> {
    fn at(&mut self, relative: &Path) {
        let path = self.worktree.join(relative);
        let kind = match fs::symlink_metadata(&path) {
            Ok(details) => details.file_type(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(_) => return self.found.push(relative.to_owned()),
        };
        let is_named = |names: &[&str]| {
            let name = relative.file_name();
            name.is_some_and(|name| names.iter().any(|other| name == *other))
        };
        if kind.is_dir() {
            if is_named(&MADE_AGAIN) {
                return;
            }
            match names_in(&path) {
                Ok(names) => names.iter().for_each(|name| self.at(&relative.join(name))),
                // What can't be looked at may be anything.
                Err(_) => self.found.push(relative.to_owned()),
            }
        } else if kind.is_symlink() {
            if !self.is_same_link(&path, relative) {
                self.found.push(relative.to_owned());
            }
        } else if kind.is_file() && !is_named(&[".DS_Store"]) && !self.is_same_file(&path, relative)
        {
            self.found.push(relative.to_owned());
        }
        // The rest, such as a socket, holds nothing. Git doesn't list those either.
    }

    /// The project's own file or folder at this place. `None` when it is a link back into the worktree.
    fn in_project(&self, relative: &Path) -> Option<PathBuf> {
        let path = self.project.join(relative).canonicalize().ok()?;
        (!path.starts_with(self.worktree)).then_some(path)
    }

    fn is_same_file(&self, path: &Path, relative: &Path) -> bool {
        let other = self.in_project(relative);
        other.is_some_and(|other| has_same_bytes(path, &other).unwrap_or(false))
    }

    /// Whether it leads to the project's own file, or the project has the same link.
    fn is_same_link(&self, path: &Path, relative: &Path) -> bool {
        let leads_there = || Some(path.canonicalize().ok()? == self.in_project(relative)?);
        let is_equal = || {
            let other = fs::read_link(self.project.join(relative)).ok()?;
            Some(fs::read_link(path).ok()? == other)
        };
        leads_there() == Some(true) || is_equal() == Some(true)
    }
}

fn names_in(folder: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    let names = fs::read_dir(folder)?.map(|entry| Ok(entry?.file_name()));
    let mut names = names.collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

fn has_same_bytes(one: &Path, other: &Path) -> io::Result<bool> {
    let (details, others) = (fs::metadata(one)?, fs::metadata(other)?);
    // Opening a pipe would wait for somebody to write to it.
    if !others.is_file() || details.len() != others.len() {
        return Ok(false);
    }
    let mut one = BufReader::with_capacity(64 * 1024, File::open(one)?);
    let mut other = BufReader::with_capacity(64 * 1024, File::open(other)?);
    loop {
        let (left, right) = (one.fill_buf()?, other.fill_buf()?);
        let count = left.len().min(right.len());
        if count == 0 {
            return Ok(left.len() == right.len());
        }
        if left[..count] != right[..count] {
            return Ok(false);
        }
        one.consume(count);
        other.consume(count);
    }
}
