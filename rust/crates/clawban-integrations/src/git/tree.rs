//! The files a repo tracks, for checking a mission plan's write scopes.

use clawban_domain::mission::validator::RepoFiles;

use super::{Git, GitError};

/// The files tracked at a repo's head, read once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoTree {
    files: Vec<String>,
}

impl RepoTree {
    /// Lists them now, so checking a plan later doesn't wait for git. A plan for a board without a repo uses
    /// [`NoRepo`](clawban_domain::mission::validator::NoRepo).
    pub fn read(git: &Git<'_>) -> Result<Self, GitError> {
        Ok(Self {
            files: git.tracked_files()?,
        })
    }
}

impl RepoFiles for RepoTree {
    fn tracked(&self) -> Option<Vec<String>> {
        Some(self.files.clone())
    }
}
