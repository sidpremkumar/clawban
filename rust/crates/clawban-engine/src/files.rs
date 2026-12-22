//! The JSON files the engine keeps beside the workspace. One that can't be read is an error, and stays byte for byte as
//! it is: only a missing file counts as empty.

use std::path::{Path, PathBuf};

use clawban_store::atomic::{self, ReadError, WriteError};
use serde::{Deserialize, Serialize};

/// Why a file couldn't be read or saved. It is as it was.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error(transparent)]
    Read(#[from] ReadError),
    /// Says only where, since the parser's own message can quote a line.
    #[error("{} isn't valid at line {line}, column {column}. Correct it or delete it.", path.display())]
    Malformed {
        path: PathBuf,
        line: usize,
        column: usize,
    },
    #[error("{} is from another version of Clawban ({version}).", path.display())]
    OtherVersion { path: PathBuf, version: u32 },
    #[error(transparent)]
    Write(#[from] WriteError),
}

pub(crate) fn parse<'a, T: Deserialize<'a>>(path: &Path, bytes: &'a [u8]) -> Result<T, FileError> {
    serde_json::from_slice(bytes).map_err(|error| FileError::Malformed {
        path: path.to_owned(),
        line: error.line(),
        column: error.column(),
    })
}

/// The version a file says it is of. `None` when it says none.
pub(crate) fn version(path: &Path, bytes: &[u8]) -> Result<Option<u32>, FileError> {
    #[derive(Deserialize)]
    struct Probe {
        version: Option<u32>,
    }
    parse::<Probe>(path, bytes).map(|probe| probe.version)
}

pub(crate) fn write(path: &Path, content: &impl Serialize) -> Result<(), FileError> {
    let bytes = serde_json::to_vec(content).map_err(|error| WriteError {
        path: path.to_owned(),
        source: error.into(),
    })?;
    Ok(atomic::write(path, &bytes)?)
}
