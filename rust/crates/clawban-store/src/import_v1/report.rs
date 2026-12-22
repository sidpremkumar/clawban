//! What an import did: counts and field names only, so it can be shown, logged or pasted anywhere.

use std::collections::BTreeMap;
use std::fmt;

use super::side_files::SideFiles;
use crate::report::Notes;

/// How many of something the file has, and how many came across.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub found: usize,
    pub imported: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub boards: Count,
    pub cards: Count,
    pub missions: Count,
    pub inbox_items: Count,
    pub sections: Count,
    /// Fields Clawban doesn't know and keeps for a build that does.
    pub unknown_kept: BTreeMap<String, usize>,
    pub notes: Notes,
    /// What was copied (or for a dry run, would be).
    pub side_files: SideFiles,
}

impl ImportReport {
    /// The counts, by what they count.
    pub const fn counts(&self) -> [(&'static str, Count); 5] {
        [
            ("Boards", self.boards),
            ("Cards", self.cards),
            ("Missions", self.missions),
            ("Inbox items", self.inbox_items),
            ("Sections", self.sections),
        ]
    }

    /// How many values were left out.
    pub fn dropped(&self) -> usize {
        self.notes.dropped.values().sum()
    }
}

impl fmt::Display for ImportReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, Count { found, imported }) in self.counts() {
            writeln!(f, "{name}: {imported} of {found}")?;
        }
        writeln!(
            f,
            "Unknown fields kept: {}",
            self.unknown_kept.values().sum::<usize>()
        )?;
        for (field, count) in &self.unknown_kept {
            writeln!(f, "  {field}: {count}")?;
        }
        writeln!(
            f,
            "Ids and dates filled in: {}",
            self.notes.filled.values().sum::<usize>()
        )?;
        for (field, count) in &self.notes.filled {
            writeln!(f, "  {field}: {count}")?;
        }
        writeln!(f, "Dropped: {}", self.dropped())?;
        for ((field, reason), count) in &self.notes.dropped {
            writeln!(f, "  {field}: {count} ({})", reason.text())?;
        }
        write!(f, "{}", self.side_files)
    }
}
