//! What git, Clove, `gh` and `du` print about worktrees.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use clawban_domain::time::Timestamp;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::process::Output;

/// A worktree in `git worktree list --porcelain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GitWorktree {
    pub path: PathBuf,
    pub head: Option<String>,
    pub branch: Option<String>,
    /// Somebody locked it, and maybe said why.
    pub locked: Option<String>,
}

pub(super) fn git_worktrees(output: &str) -> Vec<GitWorktree> {
    let mut worktrees: Vec<GitWorktree> = Vec::new();
    for line in output.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            worktrees.push(GitWorktree {
                path: value.into(),
                ..GitWorktree::default()
            });
        }
        let Some(current) = worktrees.last_mut() else {
            continue;
        };
        match key {
            "HEAD" => current.head = Some(value.trim().to_owned()),
            "branch" => {
                let branch = value.trim();
                let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
                current.branch = Some(branch.to_owned());
            }
            "locked" => current.locked = Some(value.trim().to_owned()),
            _ => {}
        }
    }
    worktrees
}

/// What `git status --porcelain -z --ignored` lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Status {
    /// How many files are changed or new.
    pub changed: usize,
    /// Files, and folders git ignores as a whole.
    pub ignored: Vec<PathBuf>,
}

pub(super) fn status(output: &[u8]) -> Status {
    let mut status = Status::default();
    let mut entries = output.split(|byte| *byte == 0);
    while let Some(entry) = entries.next() {
        if entry.is_empty() {
            continue;
        }
        if let Some(path) = entry.strip_prefix(b"!! ") {
            status.ignored.push(OsStr::from_bytes(path).into());
            continue;
        }
        status.changed += 1;
        // The old name of a renamed or copied file comes after it.
        if entry.iter().take(2).any(|how| b"RC".contains(how)) {
            entries.next();
        }
    }
    status
}

/// What `git ls-files -v --stage -z` says about tracked files that isn't plain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Index {
    /// Files git was told to assume unchanged or to skip.
    pub hidden: Vec<PathBuf>,
    pub submodules: Vec<PathBuf>,
}

/// `None` when it isn't the list it should be. An entry is `H 100644 <id> 0<tab><path>`.
pub(super) fn index(output: &[u8]) -> Option<Index> {
    let mut index = Index::default();
    for entry in output.split(|byte| *byte == 0).filter(|e| !e.is_empty()) {
        let tab = entry.iter().position(|byte| *byte == b'\t')?;
        let (about, path) = (std::str::from_utf8(&entry[..tab]).ok()?, &entry[tab + 1..]);
        let (tag, rest) = about.split_once(' ')?;
        let path = PathBuf::from(OsStr::from_bytes(path));
        // Lower case is for assume-unchanged, whatever else the file is.
        if tag == "S" || tag.chars().any(|tag| tag.is_ascii_lowercase()) {
            index.hidden.push(path.clone());
        }
        if rest.split_once(' ')?.0 == "160000" {
            index.submodules.push(path);
        }
    }
    Some(index)
}

/// A clone or repo Clove lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClovePath {
    pub path: String,
    pub branch: Option<String>,
}

/// Reads a list `clove … --json` prints: paths, or objects that hold one under a name in `keys`. The list is the whole
/// answer or under a name in `lists`.
pub(crate) fn clove_paths(json: &[u8], lists: &[&str], keys: &[&str]) -> Vec<ClovePath> {
    let items = match serde_json::from_slice(json) {
        Ok(Value::Array(items)) => items,
        Ok(Value::Object(mut answer)) => {
            let list = lists.iter().find_map(|key| match answer.remove(*key) {
                Some(Value::Array(items)) => Some(items),
                _ => None,
            });
            list.unwrap_or_default()
        }
        _ => Vec::new(),
    };
    items
        .iter()
        .filter_map(|item| match item {
            Value::String(path) => Some((path.clone(), None)),
            Value::Object(item) => {
                Some((path_in(item, keys)?, text(item, &["branch", "head_branch"])))
            }
            _ => None,
        })
        .filter(|(path, _)| !path.is_empty())
        .map(|(path, branch)| ClovePath { path, branch })
        .collect()
}

pub(super) const CLONE_PATHS: [&str; 3] = ["path", "worktree_path", "dir"];

/// A repo's clones in `clove ls --json`.
pub(super) fn clones(json: &[u8]) -> Vec<ClovePath> {
    clove_paths(json, &["clones", "worktrees", "items"], &CLONE_PATHS)
}

/// Where `clove new --json` says the new clone is.
pub(super) fn created_path(json: &[u8]) -> Option<String> {
    let answer: Map<String, Value> = serde_json::from_slice(json).ok()?;
    path_in(&answer, &CLONE_PATHS).filter(|path| !path.is_empty())
}

fn path_in(object: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    text(object, keys).or_else(|| text(object.get("clone")?.as_object()?, &["path"]))
}

fn text(object: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| Some(object.get(*key)?.as_str()?.to_owned()))
}

fn says(output: &Output, words: &[&str]) -> bool {
    let said = format!("{}\n{}", output.stderr_text(), output.stdout_text()).to_lowercase();
    words.iter().any(|word| said.contains(word))
}

pub(super) fn says_branch_exists(output: &Output) -> bool {
    says(output, &["already exists", "branch_already_exists"])
}

pub(super) fn says_forked(output: &Output) -> bool {
    says(output, &["--keep-forks", "forked", "has forks"])
}

/// A pull request in `gh pr list --json state,headRefOid,mergedAt,url,headRepository,headRepositoryOwner`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GhPr {
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub head_ref_oid: Option<String>,
    #[serde(default)]
    pub merged_at: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    /// `null` once it was deleted, like its owner.
    #[serde(default)]
    pub head_repository: Option<GhRepo>,
    #[serde(default)]
    pub head_repository_owner: Option<GhOwner>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct GhRepo {
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct GhOwner {
    #[serde(default)]
    pub login: String,
}

impl GhPr {
    /// The `owner/name` its branch is in.
    pub fn head_repo(&self) -> Option<String> {
        let owner = self.head_repository_owner.as_ref()?.login.trim();
        let name = self.head_repository.as_ref()?.name.trim();
        (!owner.is_empty() && !name.is_empty()).then(|| format!("{owner}/{name}"))
    }

    /// The `owner/name` it was opened in, from its address. `gh` lists only those of the project's.
    fn base_repo(&self) -> Option<String> {
        let mut parts = self.url.as_deref()?.trim().rsplit('/');
        parts.next()?.parse::<u64>().ok()?;
        let (pull, name, owner) = (parts.next()?, parts.next()?, parts.next()?);
        let is_whole = pull == "pull" && !name.is_empty() && !owner.is_empty();
        is_whole.then(|| format!("{owner}/{name}"))
    }

    /// Whether its branch is in the project's repository, not in a fork. `false` when GitHub doesn't say.
    pub fn is_from_own_repo(&self) -> bool {
        let both = self.head_repo().zip(self.base_repo());
        both.is_some_and(|(head, base)| head.eq_ignore_ascii_case(&base))
    }

    pub fn merged_at(&self) -> Option<Timestamp> {
        self.merged_at.as_deref()?.trim().parse().ok()
    }
}

/// `None` when it isn't the list it should be.
pub(super) fn gh_prs(json: &[u8]) -> Option<Vec<GhPr>> {
    serde_json::from_slice(json).ok()
}

/// The size `du -sk` prints, in bytes.
pub(super) fn du_bytes(output: &str) -> Option<u64> {
    let kilobytes: u64 = output.split_whitespace().next()?.parse().ok()?;
    kilobytes.checked_mul(1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_lists_worktrees_with_spaces_and_locks() {
        let list = "worktree /dev/app\nHEAD 1111\nbranch refs/heads/main\n\n\
                    worktree /dev/app.worktrees/a b\nHEAD 2222\ndetached\nlocked on a USB disk\n\n\
                    worktree /dev/app.worktrees/c\nHEAD 3333\nbranch refs/heads/feat/c\nlocked\nprunable gone\n";
        let worktrees = git_worktrees(list);
        assert_eq!(worktrees.len(), 3);
        assert_eq!(worktrees[1].path, PathBuf::from("/dev/app.worktrees/a b"));
        assert_eq!(
            (&worktrees[1].branch, worktrees[1].locked.as_deref()),
            (&None, Some("on a USB disk"))
        );
        assert_eq!(worktrees[2].branch.as_deref(), Some("feat/c"));
        assert_eq!(worktrees[2].locked.as_deref(), Some(""));
        assert_eq!(
            (worktrees[0].head.as_deref(), &worktrees[0].locked),
            (Some("1111"), &None)
        );
    }

    #[test]
    fn git_lists_changed_and_ignored_files() {
        let list = b"R  new name\0old name\0 M a\nb\0?? c\0!! .env\0!! data/\0";
        let ignored = vec![PathBuf::from(".env"), PathBuf::from("data/")];
        assert_eq!(
            status(list),
            Status {
                changed: 3,
                ignored
            }
        );
        assert_eq!(status(b""), Status::default());
    }

    #[test]
    fn clove_lists_clones_in_every_shape() {
        let paths = |json: &str| -> Vec<_> {
            let clones = clones(json.as_bytes()).into_iter();
            clones
                .map(|clone| (clone.path, clone.branch.unwrap_or_default()))
                .collect()
        };
        assert_eq!(paths(r#"["/a", ""]"#), [("/a".into(), String::new())]);
        assert_eq!(
            paths(
                r#"{"clones":[{"path":"/a","branch":"x"},{"clone":{"path":"/b"},"head_branch":"y"},{"name":"z"}]}"#
            ),
            [("/a".into(), "x".into()), ("/b".into(), "y".to_owned())]
        );
        assert!(paths("{}").is_empty() && paths("nope").is_empty());
        assert_eq!(
            created_path(br#"{"worktree_path":"/c"}"#).as_deref(),
            Some("/c")
        );
        assert_eq!(created_path(br#"{"path":""}"#), None);
    }

    #[test]
    fn sizes_are_in_bytes() {
        assert_eq!(du_bytes("12\t/dev/app"), Some(12 * 1024));
        assert_eq!(du_bytes("du: no such file"), None);
    }
}
