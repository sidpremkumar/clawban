//! The sample database in `fixtures/t3`: invented threads, for tests and the Workbench.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clawban_domain::time::Timestamp;
use rusqlite::Connection;
use tempfile::TempDir;

use crate::t3::paths::T3Paths;

const SAMPLE: &str = include_str!("../../../../../../fixtures/t3/build-sample-db.sql");
const DRIFT: &str = include_str!("../../../../../../fixtures/t3/drift.sql");

/// Just after the last thing that happens in the sample: `2026-12-07T17:05:00Z`.
pub const SAMPLE_NOW: Timestamp = Timestamp::from_unix(1_796_663_100);

/// Which sample to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// The one the queries expect.
    Current,
    /// One T3 has changed: a column and a table are gone.
    Drifted,
}

/// Why the sample couldn't be built.
#[derive(Debug, thiserror::Error)]
pub enum SampleError {
    #[error("the sample's folder can't be written: {0}")]
    Folder(#[from] io::Error),
    #[error("the sample's SQL doesn't run: {0}")]
    Sql(#[from] rusqlite::Error),
}

/// A T3 home folder that holds the sample database. It is deleted with this value.
#[derive(Debug)]
pub struct SampleHome {
    folder: TempDir,
}

impl SampleHome {
    pub fn build(layout: Layout) -> Result<Self, SampleError> {
        let sample = Self {
            folder: tempfile::tempdir()?,
        };
        let path = sample.paths().database();
        create(&path, SAMPLE)?;
        if layout == Layout::Drifted {
            Connection::open(&path)?.execute_batch(DRIFT)?;
        }
        Ok(sample)
    }

    pub fn paths(&self) -> T3Paths {
        T3Paths::new(self.folder.path())
    }

    pub fn database(&self) -> PathBuf {
        self.paths().database()
    }
}

fn create(path: &Path, sql: &str) -> Result<(), SampleError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    Ok(Connection::open(path)?.execute_batch(sql)?)
}

/// The sample's tables without its rows, at `path`.
#[cfg(test)]
pub(in crate::t3) fn create_empty(path: &Path) {
    let (tables, _) = SAMPLE.split_once("-- Rows").unwrap();
    create(path, tables).unwrap();
}
