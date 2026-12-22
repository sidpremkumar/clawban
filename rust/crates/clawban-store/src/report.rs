//! What became of data on its way into the new format: field names and counts, never what the fields hold.

use std::collections::BTreeMap;

use serde::Serialize;

/// Why something was left out or replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// A value of the wrong kind, or one of a fixed set that Clawban doesn't have.
    Unreadable,
    /// It lacks something it can't be without.
    Incomplete,
    /// A key Clawban doesn't know, nested where no build has kept those.
    UnknownNested,
}

impl Reason {
    /// The reason in words.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Unreadable => "not a value Clawban can read",
            Self::Incomplete => "a required part is missing",
            Self::UnknownNested => {
                "unknown key inside another field, which the Swift app drops too"
            }
        }
    }
}

/// What happened, by field name (`board.columns`, `mission.stages.size`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Notes {
    /// Left out, and why.
    pub dropped: BTreeMap<(String, Reason), usize>,
    /// Absent in the file, so given a new id or the time of the import, as the Swift app does on every read.
    pub filled: BTreeMap<String, usize>,
}

impl Notes {
    pub(crate) fn drop(&mut self, field: impl Into<String>, reason: Reason) {
        *self.dropped.entry((field.into(), reason)).or_default() += 1;
    }

    pub(crate) fn fill(&mut self, field: impl Into<String>) {
        *self.filled.entry(field.into()).or_default() += 1;
    }
}
