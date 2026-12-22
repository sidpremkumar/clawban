//! Fields this build doesn't know, kept so saving doesn't erase them. A user can go from a beta back to the stable
//! build, which then runs on a file with fields it has never heard of.
//!
//! Covered: keys at the top of the file, and on each board, mission, card and section, matched by id. What is deleted
//! takes its unknown keys with it. Keys nested deeper aren't covered, so a new one there is a new major schema.

use std::collections::BTreeMap;

use clawban_domain::ids::{BoardId, CardId, MissionId, SectionId};
use serde_json::{Map, Value};

type Fields = Map<String, Value>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unknown {
    /// The file's minor schema, which a save keeps when it is newer than this build's.
    pub(super) minor: u32,
    pub(super) top: Fields,
    pub(super) boards: BTreeMap<BoardId, Fields>,
    pub(super) missions: BTreeMap<MissionId, Fields>,
    pub(super) cards: BTreeMap<CardId, Fields>,
    pub(super) sections: BTreeMap<SectionId, Fields>,
}

impl Unknown {
    /// How often each unknown field was found, by name: `board.review`.
    pub fn names(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        let mut count = |kind: &str, fields: &Fields| {
            for key in fields.keys() {
                *out.entry(format!("{kind}.{key}")).or_default() += 1;
            }
        };
        count("file", &self.top);
        self.boards.values().for_each(|f| count("board", f));
        self.missions.values().for_each(|f| count("mission", f));
        self.cards.values().for_each(|f| count("card", f));
        self.sections.values().for_each(|f| count("section", f));
        out
    }

    pub fn is_empty(&self) -> bool {
        self.names().is_empty()
    }
}

/// Puts `kept` back into `object`. A field this build wrote is never overwritten.
pub(super) fn restore(object: &mut Fields, kept: Option<&Fields>) {
    for (key, value) in kept.into_iter().flatten() {
        if !object.contains_key(key) {
            object.insert(key.clone(), value.clone());
        }
    }
}
