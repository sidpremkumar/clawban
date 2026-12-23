//! The programs Clawban may start, where each is trusted to be, and the check a file has to pass.

use std::fmt;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use clawban_domain::agent_runtime::RexCli;
use rustix::fs::Access;

/// A program Clawban may start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Git,
    /// The GitHub CLI.
    Gh,
    Rex,
    Clove,
    /// Hex voice dictation and meeting transcripts (<https://anoma.ly/hex/>).
    Hex,
    /// The T3 Code CLI.
    T3,
    Claude,
    Codex,
    /// Antigravity.
    Agy,
    Lsof,
    Du,
    /// Gives out an app's preferences.
    Defaults,
    /// For the user's own review commands, which are shell text.
    Zsh,
}

/// Where tools the user installs may be. `~/` is the home folder.
const USER_INSTALLED: &[&str] = &[
    "~/.local/bin",
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "~/.cargo/bin",
    "/usr/bin",
];

/// Rex's own copy, for when it isn't linked into a folder above.
const REX_IN_APP: &str = "~/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS";
/// Hex's own copy inside Hex.app, for when `hex` isn't linked into a bin folder yet.
const HEX_IN_APP: &str = "/Applications/Hex.app/Contents/MacOS";
const USER_HEX_IN_APP: &str = "~/Applications/Hex.app/Contents/MacOS";

impl Tool {
    /// The file's name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::Gh => "gh",
            Self::Rex => "rex",
            Self::Clove => "clove",
            Self::Hex => "hex",
            Self::T3 => "t3",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
            Self::Lsof => "lsof",
            Self::Du => "du",
            Self::Defaults => "defaults",
            Self::Zsh => "zsh",
        }
    }

    /// The folders it may be in, in the order they are tried.
    fn folders(self) -> Vec<&'static str> {
        match self {
            Self::Git => vec!["/usr/bin", "/opt/homebrew/bin", "/usr/local/bin"],
            Self::Gh => vec!["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"],
            Self::Lsof => vec!["/usr/sbin", "/usr/bin"],
            Self::Du => vec!["/usr/bin", "/bin"],
            Self::Defaults => vec!["/usr/bin"],
            Self::Zsh => vec!["/bin"],
            Self::T3 => vec!["~/.t3/bin"],
            Self::Rex => [USER_INSTALLED, &[REX_IN_APP]].concat(),
            Self::Hex => [USER_INSTALLED, &[HEX_IN_APP, USER_HEX_IN_APP]].concat(),
            Self::Clove | Self::Claude | Self::Codex | Self::Agy => USER_INSTALLED.to_vec(),
        }
    }

    /// The canonical path of the first copy that passes [`validated`].
    pub(super) fn locate(self, home: &Path, user: u32) -> Option<PathBuf> {
        let folders = self
            .folders()
            .into_iter()
            .map(|folder| match folder.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => PathBuf::from(folder),
            });
        find(self.name(), folders, user)
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl From<RexCli> for Tool {
    fn from(cli: RexCli) -> Self {
        match cli {
            RexCli::Claude => Self::Claude,
            RexCli::Codex => Self::Codex,
            RexCli::Agy => Self::Agy,
        }
    }
}

/// `name` in the first of `folders` where it passes [`validated`].
pub(super) fn find(
    name: &str,
    folders: impl IntoIterator<Item = PathBuf>,
    user: u32,
) -> Option<PathBuf> {
    folders
        .into_iter()
        .find_map(|folder| validated(&folder.join(name), user))
}

/// The canonical path of `candidate` when nobody but `user` or root could have put it there or changed it: a link has a
/// trusted owner, and the file it leads to and the folder that holds it are owned by them and writable by no one else.
pub(super) fn validated(candidate: &Path, user: u32) -> Option<PathBuf> {
    if !candidate.is_absolute() {
        return None;
    }
    let owned = |meta: &Metadata| meta.uid() == user || meta.uid() == 0;
    let safe = |meta: &Metadata| owned(meta) && meta.mode() & 0o022 == 0;

    let resolved = fs::canonicalize(candidate).ok()?;
    if resolved != candidate && !owned(&fs::symlink_metadata(candidate).ok()?) {
        return None;
    }
    let file = fs::symlink_metadata(&resolved).ok()?;
    let folder = fs::symlink_metadata(resolved.parent()?).ok()?;
    let is_trusted = file.is_file() && safe(&file) && folder.is_dir() && safe(&folder);
    (is_trusted && rustix::fs::access(&resolved, Access::EXEC_OK).is_ok()).then_some(resolved)
}
