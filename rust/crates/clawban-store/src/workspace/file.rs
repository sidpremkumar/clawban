//! `workspace.json`: `{ "schema": 3, "minor": 0, "boards": [], "missions": { "<board id>": [] }, "cards": [],
//! "sections": [], "linearSync": { "<board id>": {} }, "origin": "importedFromReal" }`. Without `origin`, the boards are
//! the user's own.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clawban_domain::board::{Board, BoardSection};
use clawban_domain::card::Card;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::model::Mission;
use clawban_domain::time::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::linear::{AgreedIssues, LinearSnapshots};
use super::unknown::{Unknown, restore};
use super::{Origin, Workspace};
use crate::atomic::{self, ReadError, WriteError};
use crate::decode::{self, Decoded, Misfit};
use crate::migrate::{self, CURRENT, Context, Document, Schema, UpgradeError};
use crate::paths::DataRoot;
use crate::report::{Notes, Reason};

/// Why a workspace can't be opened. The file is where it was and as it was in every case.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error(
        "these boards were saved by a newer Clawban (schema {found}; this one reads up to {}). Update Clawban to open them",
        CURRENT.major
    )]
    Newer { found: u32 },
    /// `part` names the field that didn't read, if it got that far; never what's in it.
    #[error("the boards file can't be read ({part}). A copy was kept beside it")]
    Unreadable { part: String, copy: PathBuf },
    #[error(transparent)]
    Read(#[from] ReadError),
    /// The copy of an unreadable or older file couldn't be made.
    #[error(transparent)]
    Copy(#[from] WriteError),
}

/// A workspace couldn't be saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("can't encode the boards: {0}")]
    Encode(#[from] serde_json::Error),
    #[error(transparent)]
    Write(#[from] WriteError),
    /// What it said may quote the boards, so it isn't in here: [`Store::on_panic`](crate::store::Store::on_panic) gets it.
    #[error("saving the boards panicked")]
    Panicked,
}

/// A workspace read from disk.
#[derive(Debug)]
pub struct Loaded {
    pub workspace: Workspace,
    /// The schema of the file, when it was older than this build's.
    pub migrated_from: Option<Schema>,
}

/// Reads the workspace in `root`; `None` when there is none yet.
pub fn load(root: &DataRoot, mut context: Context) -> Result<Option<Loaded>, LoadError> {
    let path = root.workspace();
    let Some(bytes) = atomic::read(&path)? else {
        return Ok(None);
    };
    let now = context.now;
    let unreadable = |part: String| -> LoadError {
        match keep_copy(root, "workspace.unreadable", &bytes, now) {
            Ok(copy) => LoadError::Unreadable { part, copy },
            Err(error) => LoadError::Copy(error),
        }
    };
    let mut document = Document::parse(&bytes).map_err(|e| unreadable(e.to_string()))?;
    let had = match migrate::upgrade(&mut document, &mut context) {
        Ok(had) => had,
        Err(UpgradeError::Newer { found }) => return Err(LoadError::Newer { found }),
        Err(error) => return Err(unreadable(error.to_string())),
    };
    let workspace = from_document(document, None).map_err(|Misfit(part)| unreadable(part))?;
    let migrated_from = (had.major < CURRENT.major).then_some(had);
    if migrated_from.is_some() {
        // The next save replaces the older file for good.
        keep_copy(root, &format!("workspace.schema{}", had.major), &bytes, now)?;
    }
    Ok(Some(Loaded {
        workspace,
        migrated_from,
    }))
}

/// Replaces the workspace in `root`.
pub fn save(root: &DataRoot, workspace: &Workspace) -> Result<(), SaveError> {
    Ok(atomic::write(&root.workspace(), &encode(workspace)?)?)
}

/// Copies `bytes` to `<stem>-<time>.json`, unless an earlier copy already has them: an app that is opened again and
/// again on the same broken file makes one copy.
pub(crate) fn keep_copy(
    root: &DataRoot,
    stem: &str,
    bytes: &[u8],
    now: Timestamp,
) -> Result<PathBuf, WriteError> {
    let start = format!("{stem}-");
    let entries = std::fs::read_dir(root.path()).into_iter().flatten();
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&start)
            && atomic::read(&entry.path()).ok().flatten().as_deref() == Some(bytes)
        {
            return Ok(entry.path());
        }
    }
    let copy = root.dated(stem, now);
    atomic::write(&copy, bytes)?;
    Ok(copy)
}

/// Turns a current document into a workspace: all of it, or with `notes`, whatever of it can be read.
pub(crate) fn from_document(
    Document(mut file): Document,
    mut notes: Option<&mut Notes>,
) -> Result<Workspace, Misfit> {
    let minor = file.remove("minor").and_then(|m| m.as_u64());
    file.remove("schema");
    let mut unknown = Unknown {
        minor: minor.and_then(|m| u32::try_from(m).ok()).unwrap_or(0),
        ..Unknown::default()
    };
    let Some(Value::Array(boards)) = file.remove("boards") else {
        return Err(Misfit("boards".to_owned()));
    };
    let Some(Value::Array(cards)) = file.remove("cards") else {
        return Err(Misfit("cards".to_owned()));
    };
    let mut sections = Vec::new();
    match file.remove("sections") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) => sections = list,
        Some(_) => misfit("sections", notes.as_deref_mut())?,
    }
    let mut mission_lists = Map::new();
    match file.remove("missions") {
        None | Some(Value::Null) => {}
        Some(Value::Object(lists)) => mission_lists = lists,
        Some(_) => misfit("missions", notes.as_deref_mut())?,
    }

    let boards = list(
        boards,
        "board",
        |b: &Board| b.id,
        &mut unknown.boards,
        &mut notes,
    )?;
    let cards = list(
        cards,
        "card",
        |c: &Card| c.id,
        &mut unknown.cards,
        &mut notes,
    )?;
    let sections = list(
        sections,
        "section",
        |s: &BoardSection| s.id,
        &mut unknown.sections,
        &mut notes,
    )?;
    let mut missions = BTreeMap::new();
    for (board, found) in mission_lists {
        let (Ok(board), Value::Array(found)) = (board.parse::<BoardId>(), found) else {
            misfit("missions", notes.as_deref_mut())?;
            continue;
        };
        let found = list(
            found,
            "mission",
            |m: &Mission| m.id,
            &mut unknown.missions,
            &mut notes,
        )?;
        missions.insert(board, found.into());
    }
    let linear_sync = match file.remove("linearSync") {
        None | Some(Value::Null) => LinearSnapshots::new(),
        Some(snapshots) => {
            match serde_json::from_value::<BTreeMap<BoardId, AgreedIssues>>(snapshots) {
                Ok(snapshots) => snapshots.into_iter().map(|(b, s)| (b, s.into())).collect(),
                Err(_) => {
                    misfit("linearSync", notes.as_deref_mut())?;
                    LinearSnapshots::new()
                }
            }
        }
    };
    let origin = match file.remove("origin") {
        None | Some(Value::Null) => Origin::Own,
        Some(origin) => match serde_json::from_value(origin) {
            Ok(origin) => origin,
            Err(_) => {
                misfit("origin", notes)?;
                Origin::Own
            }
        },
    };
    file.retain(|_, value| !value.is_null());
    unknown.top = file;
    Ok(Workspace {
        boards: boards.into(),
        missions,
        cards: cards.into(),
        sections,
        linear_sync,
        origin,
        unknown: unknown.into(),
    })
}

/// A part of the file with the wrong shape: noted, or the end of it.
fn misfit(part: &str, notes: Option<&mut Notes>) -> Result<(), Misfit> {
    let notes = notes.ok_or_else(|| Misfit(part.to_owned()))?;
    notes.drop(format!("file.{part}"), Reason::Unreadable);
    Ok(())
}

fn list<T: DeserializeOwned, Id: Ord>(
    items: Vec<Value>,
    kind: &str,
    id: impl Fn(&T) -> Id,
    unknown: &mut BTreeMap<Id, Map<String, Value>>,
    notes: &mut Option<&mut Notes>,
) -> Result<Vec<T>, Misfit> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let decoded = match notes {
            Some(notes) => decode::salvage(item, kind, notes),
            None => Some(
                decode::strict(&item).map_err(|Misfit(part)| Misfit(format!("{kind}.{part}")))?,
            ),
        };
        if let Some(Decoded {
            value,
            unknown: fields,
        }) = decoded
        {
            if !fields.is_empty() {
                unknown.insert(id(&value), fields);
            }
            out.push(value);
        }
    }
    Ok(out)
}

/// The bytes of a workspace file.
pub(crate) fn encode(workspace: &Workspace) -> Result<Vec<u8>, serde_json::Error> {
    let unknown = workspace.unknown();
    let mut missions = Map::new();
    for (board, list) in &workspace.missions {
        if !list.is_empty() {
            let list = encode_list(&**list, |m: &Mission| unknown.missions.get(&m.id))?;
            missions.insert(board.to_string(), list);
        }
    }
    let boards = encode_list(&workspace.boards, |b: &Board| unknown.boards.get(&b.id))?;
    let cards = encode_list(&workspace.cards, |c: &Card| unknown.cards.get(&c.id))?;
    let sections = encode_list(&workspace.sections, |s: &BoardSection| {
        unknown.sections.get(&s.id)
    })?;
    let linear_sync: BTreeMap<_, &AgreedIssues> = workspace
        .linear_sync
        .iter()
        .map(|(b, s)| (b, &**s))
        .collect();
    let mut file = Map::from_iter([
        ("schema".to_owned(), CURRENT.major.into()),
        (
            "minor".to_owned(),
            CURRENT.minor_after(unknown.minor).into(),
        ),
        ("boards".to_owned(), boards),
        ("missions".to_owned(), missions.into()),
        ("cards".to_owned(), cards),
        ("sections".to_owned(), sections),
        ("linearSync".to_owned(), serde_json::to_value(linear_sync)?),
    ]);
    if workspace.origin != Origin::Own {
        let origin = serde_json::to_value(workspace.origin)?;
        file.insert("origin".to_owned(), origin);
    }
    restore(&mut file, Some(&unknown.top));
    serde_json::to_vec_pretty(&file)
}

fn encode_list<'a, 'k, T: Serialize + 'a>(
    items: impl IntoIterator<Item = &'a T>,
    kept: impl Fn(&T) -> Option<&'k Map<String, Value>>,
) -> Result<Value, serde_json::Error> {
    let encoded = items.into_iter().map(|item| {
        let mut object = decode::to_object(item)?;
        restore(&mut object, kept(item));
        Ok(Value::Object(object))
    });
    encoded.collect()
}
