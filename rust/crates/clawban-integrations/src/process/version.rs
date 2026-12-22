//! Whether the installed Rex and Clove are new enough.

use serde::Deserialize;

use super::{Invocation, Output, ProcessError, ProcessRunner, Tool};

/// The oldest Rex API revision Clawban works with.
pub const MINIMUM_REX_API: u32 = 37;
/// The oldest Clove version Clawban works with.
pub const MINIMUM_CLOVE: (u32, u32, u32) = (0, 1, 48);

/// What `rex version --json` says.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RexVersion {
    #[serde(rename = "rex_version")]
    pub version: String,
    pub api_revision: u32,
}

/// Why a tool can't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VersionError {
    #[error(transparent)]
    Process(#[from] ProcessError),
    /// The version command failed; holds what it printed, or its status.
    #[error("{0}")]
    Failed(String),
    #[error("Unexpected output from `rex version --json`.")]
    UnreadableRex,
    #[error("Couldn't parse Clove version from \"{0}\".")]
    UnreadableClove(String),
    #[error("Rex API revision {0} is older than required minimum {MINIMUM_REX_API}. Update Rex.")]
    OldRex(u32),
    #[error("Clove {0} is older than required minimum 0.1.48. Update Clove.")]
    OldClove(String),
}

/// The installed Rex's version, when it is new enough.
pub fn rex(runner: &dyn ProcessRunner) -> Result<RexVersion, VersionError> {
    parse_rex(&succeeded(
        runner.run(&Invocation::new(Tool::Rex, ["version", "--json"]))?,
        "rex version --json",
    )?)
}

/// The installed Clove's version, when it is new enough.
pub fn clove(runner: &dyn ProcessRunner) -> Result<String, VersionError> {
    parse_clove(&succeeded(
        runner.run(&Invocation::new(Tool::Clove, ["--version"]))?,
        "clove --version",
    )?)
}

fn succeeded(output: Output, command: &str) -> Result<String, VersionError> {
    if output.is_success() {
        return Ok(output.stdout_text());
    }
    let said = output.stderr_text().trim().to_owned();
    Err(VersionError::Failed(if said.is_empty() {
        let status = output.status.map_or("signal".to_owned(), |s| s.to_string());
        format!("`{command}` failed (exit {status}).")
    } else {
        said
    }))
}

pub(super) fn parse_rex(json: &str) -> Result<RexVersion, VersionError> {
    let version: RexVersion =
        serde_json::from_str(json).map_err(|_| VersionError::UnreadableRex)?;
    if version.version.is_empty() {
        return Err(VersionError::UnreadableRex);
    }
    if version.api_revision < MINIMUM_REX_API {
        return Err(VersionError::OldRex(version.api_revision));
    }
    Ok(version)
}

/// The first `1.2.3` in what `clove --version` printed.
pub(super) fn parse_clove(text: &str) -> Result<String, VersionError> {
    let found = text.split_whitespace().find_map(|word| {
        // "0.1.48-beta" counts as 0.1.48.
        let word = word.split(['-', '+']).next()?;
        let mut parts = word.split('.').map(|part| part.parse::<u32>().ok());
        let version = (parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some((version, word))
    });
    let Some((version, word)) = found else {
        return Err(VersionError::UnreadableClove(text.trim().to_owned()));
    };
    if version < MINIMUM_CLOVE {
        return Err(VersionError::OldClove(word.to_owned()));
    }
    Ok(word.to_owned())
}
