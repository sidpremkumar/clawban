//! Which folders are worktrees of a repo. Paths are compared a folder at a time, so `/dev/app` never covers
//! `/dev/app-old`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// `path` with its links followed, or as it is when there's nothing there. A `~` at its start is `home`.
pub(crate) fn canonical_or(path: &str, home: &Path) -> PathBuf {
    let path = expanded(path, home);
    path.canonicalize().unwrap_or(path)
}

pub(super) fn expanded(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

/// `<repo><suffix>`, next to the repo.
fn beside(repo: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(repo.file_name().unwrap_or_default());
    name.push(suffix);
    repo.with_file_name(name)
}

/// Where Clove puts a repo's clones.
pub(super) fn clove_folder(repo: &Path) -> PathBuf {
    beside(repo, ".clove")
}

/// The repo whose clones are in `folder`.
pub(super) fn repo_of_clove_folder(folder: &Path) -> Option<PathBuf> {
    let name = folder.file_name()?.to_str()?.strip_suffix(".clove")?;
    (!name.is_empty()).then(|| folder.with_file_name(name))
}

/// Where a new git worktree goes.
pub(super) fn for_new(repo: &Path, branch: &str) -> PathBuf {
    beside(repo, ".worktrees").join(branch.replace('/', "-"))
}

/// Whether a canonical `path` is inside one of the folders `repo` keeps its worktrees in.
pub(super) fn is_managed(path: &Path, repo: &Path) -> bool {
    [
        clove_folder(repo),
        beside(repo, ".worktrees"),
        repo.join(".claude/worktrees"),
    ]
    .iter()
    .map(|folder| folder.canonicalize().unwrap_or_else(|_| folder.clone()))
    .any(|folder| is_inside(path, &folder))
}

/// Whether `path` is below `folder`, and not `folder` itself.
pub(super) fn is_inside(path: &Path, folder: &Path) -> bool {
    path != folder && path.starts_with(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_repos_own_folders_count() {
        let repo = Path::new("/none/dev/app");
        for managed in [
            "/none/dev/app.clove/x",
            "/none/dev/app.worktrees/feat-x/deep",
            "/none/dev/app/.claude/worktrees/x",
        ] {
            assert!(is_managed(Path::new(managed), repo), "{managed}");
        }
        for other in [
            "/none/dev/app",
            "/none/dev/app/src",
            "/none/dev/app.clove",
            "/none/dev/app.clove-old/x",
            "/none/dev/other.clove/x",
        ] {
            assert!(!is_managed(Path::new(other), repo), "{other}");
        }
        assert_eq!(
            for_new(repo, "clawban/a/b"),
            Path::new("/none/dev/app.worktrees/clawban-a-b")
        );
        assert_eq!(
            repo_of_clove_folder(Path::new("/dev/app.clove")),
            Some("/dev/app".into())
        );
        assert_eq!(repo_of_clove_folder(Path::new("/dev/.clove")), None);
    }

    #[test]
    fn a_tilde_is_home() {
        let home = Path::new("/home/sam");
        assert_eq!(expanded("~/a", home), Path::new("/home/sam/a"));
        assert_eq!(expanded("~", home), home);
        assert_eq!(expanded("~sam/a", home), Path::new("~sam/a"));
    }
}
