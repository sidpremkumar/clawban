//! Clove (<https://clove.fast>) makes worktrees as copy-on-write clones of a warmed checkout of the base branch:
//! dependencies installed, build caches warm, `.env` files in place.
//!
//! T3 Code makes its worktree threads' folders itself, so Clove is switched on per repo there: a `worktreeLayout` in the
//! repo's t3.json makes T3 run `clove new` for each. T3 runs those commands only once someone has approved their exact
//! text in T3. For Rex boards, [`crate::worktree`] runs Clove directly and never touches t3.json.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::process::{Invocation, ProcessError, ProcessRunner, Tool};
use crate::rex::hooks::json_edit::{self, Node, quoted};

pub const PROJECT_FILE: &str = "t3.json";
pub const INSTALL_COMMAND: &str = "brew install pierre-borckmans/tap/clove";
pub const DOCS_URL: &str = "https://clove.fast/docs/";
const SCHEMA_URL: &str = "https://t3.codes/schema/t3.json";
const LAYOUT: &str = "worktreeLayout";

/// The commands Clove's docs give.
const CREATE: &str = r#"clove new "$T3_WORKTREE_BRANCH" --base "$T3_WORKTREE_BASE" --path "$T3_WORKTREE_PROJECT_PATH" --json"#;
/// `--force`: T3 doesn't warn about uncommitted work, and Clove keeps a removed clone's changes in its trash. The branch
/// is kept when the thread has none.
const REMOVE: &str = r#"clove rm --force $([ -z "$T3_WORKTREE_BRANCH" ] && echo --keep-branch) "$T3_WORKTREE_PROJECT_PATH""#;

/// How a repo's t3.json lays out worktree threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// No t3.json, or no `worktreeLayout`: T3's own `git worktree add`.
    None,
    /// A `worktreeLayout` whose create command runs `clove`.
    Clove,
    /// The repo's own `worktreeLayout`, which Clawban leaves alone.
    Other,
    /// t3.json can't be read or isn't a JSON object.
    Invalid,
}

/// Why a repo's t3.json wasn't changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CloveError {
    #[error("This repo's t3.json already lays out worktrees with its own command.")]
    OtherLayout,
    #[error("This repo's t3.json isn't a valid JSON object, so Clawban can't change it.")]
    Invalid,
    #[error("Couldn't read or write this repo's t3.json: {0}")]
    File(String),
}

/// How the text of a t3.json lays out worktrees. `None` is a missing file.
pub fn layout(text: Option<&str>) -> Layout {
    let Some(text) = text else {
        return Layout::None;
    };
    match json_edit::parse(text) {
        Ok(root) if root.is_object() => layout_in(&root),
        _ => Layout::Invalid,
    }
}

fn layout_in(root: &Node) -> Layout {
    let Some(layout) = root.get(LAYOUT) else {
        return Layout::None;
    };
    let create = layout.get("create").and_then(Node::text);
    match create.unwrap_or_default().split_whitespace().next() {
        Some("clove") => Layout::Clove,
        _ => Layout::Other,
    }
}

/// `text` with Clove's `worktreeLayout` added and every other byte as it was. A missing file becomes a new one.
pub fn enabling(text: Option<&str>) -> Result<String, CloveError> {
    let block = |indent: &str| {
        format!(
            "\"{LAYOUT}\": {{\n{indent}{indent}\"create\": {},\n{indent}{indent}\"remove\": {}\n{indent}}}",
            quoted(CREATE),
            quoted(REMOVE)
        )
    };
    let Some(text) = text else {
        let schema = quoted(SCHEMA_URL);
        return Ok(format!(
            "{{\n  \"$schema\": {schema},\n  {}\n}}\n",
            block("  ")
        ));
    };
    let root = json_edit::parse(text).map_err(|_| CloveError::Invalid)?;
    if !root.is_object() {
        return Err(CloveError::Invalid);
    }
    match layout_in(&root) {
        Layout::Clove => return Ok(text.to_owned()),
        Layout::Other => return Err(CloveError::OtherLayout),
        Layout::Invalid => return Err(CloveError::Invalid),
        Layout::None => {}
    }
    Ok(match (root.members().first(), root.members().last()) {
        (Some(first), Some(last)) => {
            let indent = json_edit::indentation(text, first.span.start)
                .filter(|indent| !indent.is_empty())
                .unwrap_or("  ");
            let added = format!(",\n{indent}{}", block(indent));
            json_edit::replace(text, last.span.end..last.span.end, &added)
        }
        _ => {
            let inside = root.span.start + 1..root.span.end - 1;
            json_edit::replace(text, inside, &format!("\n  {}\n", block("  ")))
        }
    })
}

/// `text` without Clove's `worktreeLayout` and every other byte as it was. `None` when nothing but `$schema` is left, so
/// the file can go. A layout that isn't Clove's stays.
pub fn disabling(text: &str) -> Option<String> {
    let root = json_edit::parse(text).ok();
    let Some(root) = root.filter(|root| layout_in(root) == Layout::Clove) else {
        return Some(text.to_owned());
    };
    let members = root.members();
    let is_layout = |key: &str| key == LAYOUT;
    if members
        .iter()
        .all(|m| is_layout(&m.key) || m.key == "$schema")
    {
        return None;
    }
    let index = members.iter().position(|m| is_layout(&m.key))?;
    Some(json_edit::remove(text, &root, index))
}

/// The repo's t3.json, or `None` when it has none. One that can't be read is an error, so it's never taken for a missing
/// file and written over.
pub fn read(root: &Path) -> Result<Option<String>, CloveError> {
    match fs::read_to_string(root.join(PROJECT_FILE)) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(CloveError::File(error.to_string())),
    }
}

/// How the repo at `root` lays out worktrees.
pub fn layout_of_repo(root: &Path) -> Layout {
    read(root).map_or(Layout::Invalid, |text| layout(text.as_deref()))
}

/// Turns Clove on or off for the repo at `root` by editing, creating or deleting its t3.json.
pub fn set_enabled(is_on: bool, root: &Path) -> Result<(), CloveError> {
    let text = read(root)?;
    let new = match (&text, is_on) {
        (text, true) => Some(enabling(text.as_deref())?),
        (Some(text), false) => disabling(text),
        (None, false) => return Ok(()),
    };
    let file = root.join(PROJECT_FILE);
    let done = match new {
        Some(new) if Some(&new) == text.as_ref() => Ok(()),
        Some(new) => write(&file, &new, File::sync_all),
        None => fs::remove_file(&file),
    };
    done.map_err(|error| CloveError::File(error.to_string()))
}

/// Replaces `file` and keeps its permissions. A link stays one: the file it leads to is replaced.
///
/// Writes beside it, syncs, renames, then syncs the folder, as `rex::private_files` does: whoever reads it, even after a
/// crash, sees all of the old file or all of the new. That module's files are private and never links, so this can't go
/// through it. `sync` is `File::sync_all`, except in tests.
fn write(file: &Path, text: &str, sync: impl Fn(&File) -> io::Result<()>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let file = fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    let permissions = fs::metadata(&file).map_or_else(
        |_| fs::Permissions::from_mode(0o644),
        |there| there.permissions(),
    );
    let folder = file.parent().unwrap_or(Path::new("."));
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    new.write_all(text.as_bytes())?;
    new.as_file().set_permissions(permissions)?;
    sync(new.as_file())?;
    new.persist(&file)?;
    // The rename itself has to reach the disk too. The content is safe either way, so a file system that can't sync a
    // folder is no reason to report a failed change.
    let _ = File::open(folder).and_then(|folder| sync(&folder));
    Ok(())
}

/// The repos `clove init` has been run in, as canonical paths. None when `clove` can't say.
pub fn initialized_repos(
    runner: &dyn ProcessRunner,
    home: &Path,
) -> Result<BTreeSet<PathBuf>, ProcessError> {
    let run = Invocation::new(Tool::Clove, ["repos", "--json"]).timeout(Duration::from_secs(5));
    let output = runner.run(&run)?;
    Ok(match output.is_success() {
        true => parse_repos(&output.stdout, home),
        false => BTreeSet::new(),
    })
}

/// Reads `clove repos --json`: paths, or objects that hold one, in a list or under `repos`.
fn parse_repos(json: &[u8], home: &Path) -> BTreeSet<PathBuf> {
    let paths = crate::worktree::clove_paths(json, &["repos"], &["path", "repo_path", "root"]);
    paths
        .into_iter()
        .map(|entry| crate::worktree::canonical_or(&entry.path, home))
        .collect()
}

#[cfg(test)]
mod tests;
