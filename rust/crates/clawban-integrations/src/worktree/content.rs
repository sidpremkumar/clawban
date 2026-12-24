//! What `git status` says nothing about: operations under way, files git was told not to look at, submodules, and other
//! repositories inside.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::parse;
use super::safety::{Checks, Report};
use super::violation::{NAMED, Violation};

/// What git keeps in a worktree's own git folder while something is half done. A rebase can have the later ones too.
const UNDER_WAY: [(&str, &str); 7] = [
    ("rebase-merge", "A rebase"),
    ("rebase-apply", "A rebase"),
    ("MERGE_HEAD", "A merge"),
    ("CHERRY_PICK_HEAD", "A cherry-pick"),
    ("REVERT_HEAD", "A revert"),
    ("sequencer", "A cherry-pick or revert"),
    ("BISECT_LOG", "A bisect"),
];

impl Checks<'_> {
    pub(super) fn under_way(&self, report: &mut Report) {
        match self.what_is_under_way() {
            Ok(what) => report.violations.extend(what.map(Violation::UnderWay)),
            Err(why) => report.violations.push(Violation::UnderWayUnknown(why)),
        }
    }

    fn what_is_under_way(&self) -> Result<Option<&'static str>, String> {
        let args = ["rev-parse", "--path-format=absolute", "--git-dir"];
        let said = self.git_without_warning("git rev-parse", &args)?;
        let folder = Path::new(OsStr::from_bytes(said.strip_suffix(b"\n").unwrap_or(&said)));
        if !folder.is_absolute() || !folder.is_dir() {
            return Err("Its git folder wasn't found.".to_owned());
        }
        for (name, what) in UNDER_WAY {
            match fs::symlink_metadata(folder.join(name)) {
                Ok(_) => return Ok(Some(what)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{name}: {error}.")),
            }
        }
        Ok(None)
    }

    pub(super) fn content(&self, report: &mut Report) {
        let args = ["ls-files", "-v", "--stage", "-z"];
        let index = self.git_without_warning("git ls-files", &args);
        let index = index.and_then(|files| {
            let index = parse::index(&files);
            index.ok_or_else(|| "Unexpected output from git ls-files.".to_owned())
        });
        let index = index.unwrap_or_else(|why| {
            report.violations.push(Violation::ContentUnknown(why));
            parse::Index::default()
        });
        if !index.hidden.is_empty() {
            report.violations.push(Violation::Hidden {
                files: first_few(&index.hidden),
                count: index.hidden.len(),
            });
        }
        if !index.submodules.is_empty() {
            report.violations.push(Violation::Submodules {
                folders: first_few(&index.submodules),
                count: index.submodules.len(),
            });
        }
        match repositories_in(self.path) {
            Ok(mut nested) => {
                nested.retain(|folder| !index.submodules.contains(folder));
                if !nested.is_empty() {
                    report.violations.push(Violation::Nested {
                        folders: first_few(&nested),
                        count: nested.len(),
                    });
                }
            }
            Err(why) => report.violations.push(Violation::ContentUnknown(why)),
        }
    }
}

fn first_few(paths: &[PathBuf]) -> Vec<String> {
    let few = paths.iter().take(NAMED);
    few.map(|path| path.display().to_string()).collect()
}

/// The folders at any depth in `worktree`, ignored ones too, that have a `.git` of their own.
fn repositories_in(worktree: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut left = vec![PathBuf::new()];
    while let Some(relative) = left.pop() {
        let folders = match folders_in(&worktree.join(&relative)) {
            Ok(folders) => folders,
            Err(error) => return Err(format!("{}: {error}.", relative.display())),
        };
        let is_top = relative.as_os_str().is_empty();
        if folders.has_git && !is_top {
            found.push(relative);
            continue;
        }
        left.extend(folders.names.iter().map(|name| relative.join(name)));
    }
    found.sort();
    Ok(found)
}

struct Folders {
    /// Without `.git`, and without links to folders.
    names: Vec<std::ffi::OsString>,
    has_git: bool,
}

fn folders_in(folder: &Path) -> io::Result<Folders> {
    let mut found = Folders {
        names: Vec::new(),
        has_git: false,
    };
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name() == ".git" {
            found.has_git = true;
        } else if entry.file_type()?.is_dir() {
            found.names.push(entry.file_name());
        }
    }
    Ok(found)
}
