//! Reading and writing `settings.json` and `ui-state.json`. Unlike the boards, these can start over: a value that
//! doesn't read falls back to its default, and a copy of the file stays beside it.

use std::path::PathBuf;

use clawban_domain::time::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::Settings;
use super::ui_state::UiState;
use crate::atomic::{self, ReadError, WriteError};
use crate::decode;
use crate::migrate::{Document, Schema};
use crate::paths::DataRoot;
use crate::report::{Notes, Reason};
use crate::workspace::file::keep_copy;

/// Why settings can't be used. The file is as it was.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error(
        "{file} was saved by a newer Clawban (schema {found}; this one reads up to {supported})"
    )]
    Newer {
        file: &'static str,
        found: u32,
        supported: u32,
    },
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error(transparent)]
    Write(#[from] WriteError),
    #[error("can't encode the settings: {0}")]
    Encode(#[from] serde_json::Error),
}

/// Something kept in a file of its own, as groups of fields that are all always written.
pub trait Stored: Default + Serialize + DeserializeOwned {
    /// The file's name without `.json`.
    const STEM: &'static str;
    /// The file's name.
    const FILE: &'static str;
    /// Counted apart from the workspace's, by the same rules.
    const SCHEMA: Schema;

    fn path(root: &DataRoot) -> PathBuf;
}

impl Stored for Settings {
    const STEM: &'static str = "settings";
    const FILE: &'static str = "settings.json";
    const SCHEMA: Schema = Schema { major: 1, minor: 0 };

    fn path(root: &DataRoot) -> PathBuf {
        root.settings()
    }
}

impl Stored for UiState {
    const STEM: &'static str = "ui-state";
    const FILE: &'static str = "ui-state.json";
    const SCHEMA: Schema = Schema { major: 1, minor: 0 };

    fn path(root: &DataRoot) -> PathBuf {
        root.ui_state()
    }
}

/// A value and the file it is kept in.
#[derive(Clone, Debug)]
pub struct Saved<T> {
    pub value: T,
    root: DataRoot,
    /// The file as it was read, for the fields a newer build put there.
    raw: Map<String, Value>,
}

impl<T: Stored> Saved<T> {
    /// `value`, not yet in a file.
    pub fn new(root: &DataRoot, value: T) -> Self {
        Self {
            value,
            root: root.clone(),
            raw: Map::new(),
        }
    }

    /// Reads the file in `root`; the defaults when there is none.
    pub fn load(root: &DataRoot, now: Timestamp) -> Result<Self, SettingsError> {
        let Some(bytes) = atomic::read(&T::path(root))? else {
            return Ok(Self::new(root, T::default()));
        };
        let raw = Document::parse(&bytes).ok();
        let schema = raw.as_ref().and_then(Document::schema);
        if let Some(Schema { major: found, .. }) = schema
            && found > T::SCHEMA.major
        {
            return Err(SettingsError::Newer {
                file: T::FILE,
                found,
                supported: T::SCHEMA.major,
            });
        }
        let mut notes = Notes::default();
        let raw = raw.map(|document| document.0);
        let value = raw.as_ref().and_then(|raw| {
            // The numbers belong to the file, not to the value.
            let mut fields = raw.clone();
            fields.remove("schema");
            fields.remove("minor");
            decode::salvage::<T>(Value::Object(fields), T::STEM, &mut notes)
        });
        let lost = |(_, reason): &(String, Reason)| *reason != Reason::UnknownNested;
        if value.is_none() || notes.dropped.keys().any(lost) {
            keep_copy(root, &format!("{}.unreadable", T::STEM), &bytes, now)?;
        }
        Ok(Self {
            value: value.map(|decoded| decoded.value).unwrap_or_default(),
            root: root.clone(),
            raw: raw.unwrap_or_default(),
        })
    }

    /// Replaces the file, keeping the fields and groups a newer build put there.
    pub fn save(&self) -> Result<(), SettingsError> {
        let mut file = decode::to_object(&self.value)?;
        for (group, fields) in &self.raw {
            match (file.get_mut(group), fields) {
                (None, _) => {
                    file.insert(group.clone(), fields.clone());
                }
                (Some(Value::Object(known)), Value::Object(fields)) => {
                    for (key, value) in fields {
                        if !known.contains_key(key) {
                            known.insert(key.clone(), value.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        let minor = self.raw.get("minor").and_then(Value::as_u64);
        let minor = minor.and_then(|m| u32::try_from(m).ok()).unwrap_or(0);
        file.insert("schema".into(), T::SCHEMA.major.into());
        file.insert("minor".into(), T::SCHEMA.minor_after(minor).into());
        self.root.create()?;
        Ok(atomic::write(
            &T::path(&self.root),
            &serde_json::to_vec_pretty(&file)?,
        )?)
    }
}
