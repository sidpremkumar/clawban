//! Read-only import of the Swift app's data into the workspace format. It runs once, when there is no workspace yet;
//! the Swift app's files are only ever read, and stay as they are.

mod report;
pub(crate) mod side_files;

use std::path::Path;

use clawban_domain::mission::model::Mission;
use clawban_domain::time::Timestamp;
use serde_json::{Map, Value};

pub use report::{Count, ImportReport};
pub use side_files::SideFiles;

use crate::atomic::WriteError;
use crate::decode::{self, Misfit};
use crate::lock::LockedRoot;
use crate::migrate::{self, Context, Document, NotAnObject, UpgradeError};
use crate::paths::DataRoot;
use crate::report::{Notes, Reason};
use crate::seed::Seed;
use crate::workspace::file::{self, SaveError};
use crate::workspace::{Origin, Workspace};

/// The schema of the Swift app's `store.json`.
const V1: u32 = 1;

/// Why nothing was imported. The Swift app's file is untouched in every case, and a later import can still succeed.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("there are boards here already, so nothing was imported over them")]
    AlreadyThere,
    #[error("there is no file to import")]
    NoSource,
    #[error("can't read the file to import: {0}")]
    Read(#[source] std::io::Error),
    #[error("the file to import can't be read: {0}")]
    Unreadable(#[from] NotAnObject),
    /// It has no list of boards or cards.
    #[error("the file to import has no readable `{part}`")]
    NotAStore { part: String },
    #[error(
        "the file has schema {found}, and only schema {V1}, the Swift app's store.json, can be imported"
    )]
    WrongSchema { found: u32 },
    #[error("the file doesn't say which schema it has")]
    NoSchema,
    #[error("can't save what was imported: {0}")]
    Save(#[from] SaveError),
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// What an import makes of a file.
#[derive(Debug)]
pub struct Imported {
    pub workspace: Workspace,
    pub report: ImportReport,
}

/// Reads the Swift app's `store.json` and the folders beside it, and writes nothing.
pub fn dry_run(store_json: &Path, now: Timestamp, seed: Seed) -> Result<Imported, ImportError> {
    let mut imported = convert(&read(store_json)?, now, seed)?;
    imported.report.side_files = side_files::count(folder_of(store_json));
    Ok(imported)
}

/// Imports the Swift app's `store.json` and the folders beside it into the locked folder. The new workspace is written
/// last, so an import that is cut short starts over the next time. `origin` says whether these are boards the user
/// really works with.
pub fn import(
    into: &LockedRoot,
    store_json: &Path,
    now: Timestamp,
    seed: Seed,
    origin: Origin,
) -> Result<Imported, ImportError> {
    let root = into.root();
    if root.workspace().symlink_metadata().is_ok() {
        return Err(ImportError::AlreadyThere);
    }
    let bytes = read(store_json)?;
    let mut imported = convert(&bytes, now, seed)?;
    imported.workspace.origin = origin;
    file::keep_copy(root, "store.v1-backup", &bytes, now)?;
    imported.report.side_files = side_files::copy(folder_of(store_json), root)?;
    file::save(root, &imported.workspace)?;
    Ok(imported)
}

/// What the Swift app's own folder holds, read where it is. Nothing is copied: the folders beside the store are already
/// in their place.
pub(crate) fn in_place(
    root: &DataRoot,
    now: Timestamp,
    seed: Seed,
) -> Result<Imported, ImportError> {
    if root.workspace().symlink_metadata().is_ok() {
        return Err(ImportError::AlreadyThere);
    }
    dry_run(&root.swift_store(), now, seed)
}

fn read(store_json: &Path) -> Result<Vec<u8>, ImportError> {
    std::fs::read(store_json).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => ImportError::NoSource,
        _ => ImportError::Read(error),
    })
}

fn folder_of(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

fn convert(bytes: &[u8], now: Timestamp, seed: Seed) -> Result<Imported, ImportError> {
    let mut document = Document::parse(bytes)?;
    // The step below takes any schema this build knows; only the Swift app's belongs here.
    match document.schema() {
        None => return Err(ImportError::NoSchema),
        Some(schema) if schema.major != V1 => {
            return Err(ImportError::WrongSchema {
                found: schema.major,
            });
        }
        Some(_) => {}
    }
    let found = Found::in_v1(&document.0);
    let mut context = Context::new(now, seed);
    migrate::upgrade(&mut document, &mut context).map_err(|error| match error {
        UpgradeError::NoSchema => ImportError::NoSchema,
        UpgradeError::Newer { found } | UpgradeError::TooOld { found } => {
            ImportError::WrongSchema { found }
        }
    })?;
    let mut notes = context.notes;
    let missions = document.0.get("missions").cloned().unwrap_or_default();
    let workspace = file::from_document(document, Some(&mut notes))
        .map_err(|Misfit(part)| ImportError::NotAStore { part })?;
    note_flattened(&missions, &workspace, &mut notes);
    let count = |found, imported| Count { found, imported };
    let report = ImportReport {
        boards: count(found.boards, workspace.boards.len()),
        cards: count(found.cards, workspace.cards.len()),
        missions: count(
            found.missions,
            workspace.missions.values().map(|m| m.len()).sum(),
        ),
        inbox_items: count(
            found.inbox_items,
            workspace.boards.iter().map(|b| b.inbox.len()).sum(),
        ),
        sections: count(found.sections, workspace.sections.len()),
        unknown_kept: workspace.unknown().names(),
        notes,
        side_files: SideFiles::default(),
    };
    Ok(Imported { workspace, report })
}

/// How much a v1 file holds, counted before anything is made of it.
struct Found {
    boards: usize,
    cards: usize,
    missions: usize,
    inbox_items: usize,
    sections: usize,
}

impl Found {
    fn in_v1(file: &Map<String, Value>) -> Self {
        fn items(value: Option<&Value>) -> &[Value] {
            value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
        }
        let boards = items(file.get("boards"));
        let on_boards = |key: &str| boards.iter().map(|b| items(b.get(key)).len()).sum();
        Self {
            boards: boards.len(),
            cards: items(file.get("cards")).len(),
            missions: on_boards("missions"),
            inbox_items: on_boards("inbox"),
            sections: items(file.get("sections")).len(),
        }
    }
}

/// A mission's mate and its stages take in fields from a nested type, and serde then doesn't say which keys it didn't
/// know. Those are found by looking for what doesn't come back.
fn note_flattened(before: &Value, after: &Workspace, notes: &mut Notes) {
    let before: Vec<&Value> = before
        .as_object()
        .into_iter()
        .flat_map(Map::values)
        .filter_map(Value::as_array)
        .flatten()
        .collect();
    for mission in after.missions.values().flat_map(|m| m.iter()) {
        let id = mission.id.to_string();
        let same_id = |v: &&&Value| {
            let theirs = v.get("id").and_then(Value::as_str);
            theirs.is_some_and(|t| t.eq_ignore_ascii_case(&id))
        };
        if let Some(before) = before.iter().find(same_id) {
            note_flattened_in(before, mission, notes);
        }
    }
}

fn note_flattened_in(before: &Value, mission: &Mission, notes: &mut Notes) {
    let mut compare = |field: &str, before: &Value, after: &Map<String, Value>| {
        for (key, value) in before.as_object().into_iter().flatten() {
            let empty = value.is_null() || value == &Value::Bool(false);
            let field = format!("mission.{field}.{key}");
            // Known, but cut out for its value.
            let cut = (field.clone(), Reason::Unreadable);
            if !empty && !after.contains_key(key) && !notes.dropped.contains_key(&cut) {
                notes.drop(field, Reason::UnknownNested);
            }
        }
    };
    if let (Some(before), Some(after)) = (before.get("mate"), &mission.mate)
        && let Ok(after) = decode::to_object(after)
    {
        compare("mate", before, &after);
    }
    for stage in &mission.stages {
        let id = stage.id.to_string();
        let stages = before.get("stages").and_then(Value::as_array);
        let before = stages.into_iter().flatten().find(|s| {
            let theirs = s.get("id").and_then(Value::as_str);
            theirs.is_some_and(|t| t.eq_ignore_ascii_case(&id))
        });
        if let (Some(before), Ok(after)) = (before, decode::to_object(stage)) {
            compare("stages", before, &after);
        }
    }
}

#[cfg(test)]
mod tests;
