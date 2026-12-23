//! The first start of the shipped app in the folder the Swift app left: a backup, then an import where the data is.
//!
//! Until the import is done, the Swift app's own files stay as they are, byte for byte, so one that is cut short can start
//! over. After it, this app works in the folders beside `store.json` too. The backup is a copy of the user's data from
//! before that. It is made without a word, and no later start reads it.

use std::path::Path;

use clawban_domain::time::Timestamp;

use crate::atomic::{self, ReadError, WriteError};
use crate::import_v1::{self, ImportError, ImportReport, side_files};
use crate::lock::LockedRoot;
use crate::paths::DataRoot;
use crate::seed::Seed;
use crate::settings::prefs::{self, ExportedFile, PrefsError, PrefsExporter, PrefsReport};
use crate::workspace::file::{self, SaveError};

const BACKUP: &str = "swift-backup";
const PREFERENCES: &str = "preferences.plist";
const REPORT: &str = "What was imported.txt";

/// Why the folder couldn't be taken over. The Swift app's files are untouched in every case, and trying again starts over.
#[derive(Debug, thiserror::Error)]
pub enum TakeoverError {
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error("Clawban's data couldn't be backed up, so nothing was changed: {0}")]
    Read(#[from] ReadError),
    #[error("Clawban's data couldn't be backed up, so nothing was changed: {0}")]
    Write(#[from] WriteError),
    #[error(transparent)]
    Preferences(#[from] PrefsError),
    #[error("can't save what was imported: {0}")]
    Save(#[from] SaveError),
}

/// What was done.
#[derive(Clone, Debug)]
pub struct Takeover {
    pub boards: ImportReport,
    /// `None` when an attempt before this one had already brought the preferences over.
    pub preferences: Option<PrefsReport>,
}

/// Whether the Swift app's boards are here and this app hasn't taken them over yet.
pub fn is_due(root: &DataRoot) -> bool {
    root.swift_store().is_file() && root.workspace().symlink_metadata().is_err()
}

/// Backs the Swift app's data up and imports it. One seed is for the boards, the other for the preferences. The workspace is written last, so one that is cut short is due again.
pub fn run(
    locked: &LockedRoot,
    preferences: &dyn PrefsExporter,
    now: Timestamp,
    [for_boards, for_preferences]: [Seed; 2],
) -> Result<Takeover, TakeoverError> {
    let root = locked.root();
    // Read first: boards that can't be imported need no backup.
    let imported = import_v1::in_place(root, now, for_boards)?;
    let backup = root.dated_with(BACKUP, now, "");
    back_up(root, preferences, &backup)?;
    let kept = ExportedFile(backup.join(PREFERENCES));
    let preferences = match prefs::import(locked, &kept, now, for_preferences) {
        Ok(imported) => Some(imported.report),
        Err(PrefsError::AlreadyThere) => None,
        Err(why) => return Err(why.into()),
    };
    let report = report(&imported.report, preferences.as_ref());
    atomic::write(&backup.join(REPORT), report.as_bytes())?;
    file::save(root, &imported.workspace)?;
    Ok(Takeover {
        boards: imported.report,
        preferences,
    })
}

/// Everything of the Swift app's that this app may change from here on, and its preferences. Keys and tokens aren't
/// copied: this app goes on with the same files.
fn back_up(
    root: &DataRoot,
    preferences: &dyn PrefsExporter,
    backup: &Path,
) -> Result<(), TakeoverError> {
    atomic::create_inner_dir(backup)?;
    if let Some(store) = atomic::read(&root.swift_store())? {
        atomic::write(&backup.join("store.json"), &store)?;
    }
    side_files::copy_to(root.path(), backup)?;
    let file = backup.join(PREFERENCES);
    atomic::write(&file, b"")?;
    preferences.export(&file).map_err(PrefsError::Export)?;
    Ok(())
}

/// Counts and names of fields only.
fn report(boards: &ImportReport, preferences: Option<&PrefsReport>) -> String {
    let preferences = preferences.map_or_else(
        || "Preferences: imported by an earlier attempt".to_owned(),
        ToString::to_string,
    );
    format!("{boards}\n\n{preferences}\n")
}

#[cfg(test)]
mod tests;
