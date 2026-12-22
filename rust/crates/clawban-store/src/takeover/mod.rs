//! The first start of the shipped app in the folder the Swift app left: a backup, then an import where the data is.
//!
//! The Swift app's own files stay as they are, byte for byte, so either app can open the folder until this one has
//! changed something they share. The backup holds those, and the way back is written beside it.

use std::path::{Path, PathBuf};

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
/// Written last: a backup without it was cut short.
const WAY_BACK: &str = "How to go back.txt";
const REPORT: &str = "What was imported.txt";

/// The files this app made in the Swift app's folder that would be read again instead of the Swift app's. Going back
/// takes them away, so that a later update imports what the Swift app has then.
pub const MADE_HERE: [&str; 3] = ["workspace.json", "settings.json", "ui-state.json"];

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
    pub backup: PathBuf,
}

/// Whether the Swift app's boards are here and this app hasn't taken them over yet.
pub fn is_due(root: &DataRoot) -> bool {
    root.swift_store().is_file() && root.workspace().symlink_metadata().is_err()
}

/// The newest finished backup, if a takeover made one.
pub fn backup(root: &DataRoot) -> Option<PathBuf> {
    let start = format!("{BACKUP}-");
    let entries = std::fs::read_dir(root.path()).ok()?.flatten();
    let named = entries.filter(|e| e.file_name().to_string_lossy().starts_with(&start));
    named
        .map(|entry| entry.path())
        .filter(|folder| folder.join(WAY_BACK).is_file())
        .max()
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
    bring_t3_token(root)?;
    let report = report(&imported.report, preferences.as_ref());
    atomic::write(&backup.join(REPORT), report.as_bytes())?;
    atomic::write(&backup.join(WAY_BACK), way_back(root, &backup).as_bytes())?;
    file::save(root, &imported.workspace)?;
    Ok(Takeover {
        boards: imported.report,
        preferences,
        backup,
    })
}

/// Everything of the Swift app's that this app may change from here on, and its preferences. Keys and tokens aren't
/// copied: both apps read the same files, in the same form.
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

/// The Swift app keeps the token for T3's server beside its store. Its file stays for the way back.
fn bring_t3_token(root: &DataRoot) -> Result<(), TakeoverError> {
    let to = root.t3_token();
    if let (Some(token), None) = (
        atomic::read(&root.path().join("t3-token"))?,
        atomic::read(&to)?,
    ) {
        if let Some(folder) = to.parent() {
            atomic::create_inner_dir(folder)?;
        }
        atomic::write(&to, &token)?;
    }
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

fn way_back(root: &DataRoot, backup: &Path) -> String {
    let (root, backup) = (root.path().display(), backup.display());
    let made = MADE_HERE.map(|name| format!("     {name}")).join("\n");
    format!(
        "This folder holds your boards and preferences as they were before the new Clawban first opened them.\n\
         Boards, cards and settings you changed since then are not in it.\n\
         \n\
         To go back to the Clawban you had:\n\
         \n\
         1. Quit Clawban.\n\
         2. Move these files out of {root}, to somewhere you can find them again:\n\
         {made}\n\
         3. Copy these from {backup} into {root}, replacing what is there:\n\
         \x20    store.json, outbox.json, canvases, icons, digests (those that are here)\n\
         4. Put the earlier Clawban.app back in Applications and open it.\n\
         \n\
         Your preferences were read and not changed, so there is nothing to restore. {PREFERENCES} is a copy of them,\n\
         in case you want it: defaults import com.sidpremkumar.clawban \"{backup}/{PREFERENCES}\"\n\
         \n\
         Keys and tokens are not in this folder. Both versions of Clawban read the same ones.\n"
    )
}

#[cfg(test)]
mod tests;
