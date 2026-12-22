//! Loading and saving the workspace: boards, cards, missions and inbox.

mod boards;
mod cards;
pub mod file;
pub mod linear;
mod shared;
mod unknown;

use std::collections::BTreeMap;

use clawban_domain::board::BoardSection;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::model::Mission;

use linear::LinearSnapshots;
use serde::{Deserialize, Serialize};

pub use boards::Boards;
pub use cards::{Cards, Place};
pub use shared::Shared;
pub use unknown::Unknown;

/// Where a workspace's boards came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// Made here, or a demo.
    #[default]
    Own,
    /// A copy of the boards the user works with in the Swift app, whose agents and issues are real.
    ImportedFromReal,
}

/// Everything on the user's boards. An inbox is part of its board.
///
/// Copies share what is the same in them, board by board: copying a workspace is cheap, and changing one card copies the
/// cards of its board and nothing else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Workspace {
    pub boards: Boards,
    /// Each board's missions, in its order.
    pub missions: BTreeMap<BoardId, Shared<Vec<Mission>>>,
    pub cards: Cards,
    /// The sidebar's groups of boards.
    pub sections: Vec<BoardSection>,
    /// What the boards and Linear agreed on last.
    pub linear_sync: LinearSnapshots,
    pub origin: Origin,
    /// What a newer build wrote that this one can't read. Saved back as it was.
    pub(crate) unknown: Shared<Unknown>,
}

impl Workspace {
    /// The missions of a board; none for a board that has none.
    pub fn missions_on(&self, board: BoardId) -> &[Mission] {
        self.missions.get(&board).map_or(&[], |m| m.as_slice())
    }

    /// The fields kept for a newer build.
    pub fn unknown(&self) -> &Unknown {
        &self.unknown
    }
}

#[cfg(test)]
mod tests;
