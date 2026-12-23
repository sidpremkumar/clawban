//! The git repos on this Mac that Rex boards can use.

use std::path::{Path, PathBuf};

use clawban_domain::board::workspace::RexWorkspace;
use serde::{Deserialize, Serialize};

/// A registered repo, known by its real path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRepo {
    pub path: String,
    pub title: String,
    pub default_branch: String,
    /// Clove manages its worktrees.
    #[serde(default)]
    pub uses_clove: bool,
}

/// A place to work in it, as a board or a card without wishes of its own has.
impl From<&LocalRepo> for RexWorkspace {
    fn from(repo: &LocalRepo) -> Self {
        Self {
            repo_title: repo.title.clone(),
            base_branch: repo.default_branch.clone(),
            use_clove: repo.uses_clove,
            ..Self::new(repo.path.clone())
        }
    }
}

/// Asks git about a folder.
pub trait RepoProbe {
    /// The top folder of the work tree `folder` is in, or `None` when it isn't in one.
    fn root(&self, folder: &Path) -> Option<PathBuf>;
    /// The repo's default branch, when it can tell.
    fn default_branch(&self, root: &Path) -> Option<String>;
}

/// The folder isn't in a git work tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Selected folder is not a git repository.")]
pub struct NotARepo;

/// The path with links followed, so a repo reached two ways is one repo.
fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

/// Adds the repo `folder` is in to `repos`, or brings its entry up to date. `with_clove` lists the repos Clove manages.
pub fn register(
    repos: &mut Vec<LocalRepo>,
    folder: &Path,
    with_clove: &[PathBuf],
    probe: &dyn RepoProbe,
) -> Result<LocalRepo, NotARepo> {
    let root = real(&probe.root(folder).ok_or(NotARepo)?);
    let repo = LocalRepo {
        path: root.to_string_lossy().into_owned(),
        title: root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy()
            .into_owned(),
        default_branch: probe
            .default_branch(&root)
            .unwrap_or_else(|| "main".to_owned()),
        uses_clove: with_clove.iter().any(|path| real(path) == root),
    };
    match repos.iter_mut().find(|r| r.path == repo.path) {
        Some(known) => *known = repo.clone(),
        None => repos.push(repo.clone()),
    }
    repos.sort_by_key(|r| r.title.to_lowercase());
    Ok(repo)
}

/// Forgets the repo at `path`.
pub fn remove(repos: &mut Vec<LocalRepo>, path: &Path) {
    let real = real(path);
    repos.retain(|repo| Path::new(&repo.path) != real && Path::new(&repo.path) != path);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Says a folder is a repo when it has a `.git` folder; no process runs.
    struct ByFolder;

    impl RepoProbe for ByFolder {
        fn root(&self, folder: &Path) -> Option<PathBuf> {
            folder.join(".git").is_dir().then(|| folder.to_owned())
        }
        fn default_branch(&self, _: &Path) -> Option<String> {
            Some("trunk".to_owned())
        }
    }

    // LocalRepoStoreTests
    #[test]
    fn persistence_symlink_deduplication_and_non_git_refusal() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("not-a-repo");
        std::fs::create_dir(&plain).unwrap();
        let repo = dir.path().join("sample-app");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let link = dir.path().join("sample-link");
        std::os::unix::fs::symlink(&repo, &link).unwrap();

        let mut repos = Vec::new();
        assert_eq!(register(&mut repos, &plain, &[], &ByFolder), Err(NotARepo));
        let first = register(&mut repos, &repo, &[], &ByFolder).unwrap();
        let clove = [PathBuf::from(&first.path)];
        let second = register(&mut repos, &link, &clove, &ByFolder).unwrap();
        assert_eq!(first.path, second.path);
        assert!(!first.uses_clove && second.uses_clove);
        let place = RexWorkspace::from(&second);
        assert_eq!(place.repo_path, second.path);
        assert_eq!(
            (place.repo_title.as_str(), place.base_branch.as_str()),
            ("sample-app", "trunk")
        );
        assert!(place.use_clove);

        let json = serde_json::to_string(&repos).unwrap();
        let loaded: Vec<LocalRepo> = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, [second]);
        assert_eq!(
            (loaded[0].title.as_str(), loaded[0].default_branch.as_str()),
            ("sample-app", "trunk")
        );

        remove(&mut repos, &link);
        assert!(repos.is_empty());
    }
}
