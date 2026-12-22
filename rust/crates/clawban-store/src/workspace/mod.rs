//! Loading and saving the workspace: boards, cards, missions and inbox.

pub mod file;
mod unknown;

use std::collections::BTreeMap;

use clawban_domain::board::{Board, BoardSection};
use clawban_domain::card::Card;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::model::Mission;

pub use unknown::Unknown;

/// Everything on the user's boards. An inbox is part of its board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Workspace {
    pub boards: Vec<Board>,
    /// Each board's missions, in its order.
    pub missions: BTreeMap<BoardId, Vec<Mission>>,
    pub cards: Vec<Card>,
    /// The sidebar's groups of boards.
    pub sections: Vec<BoardSection>,
    /// What a newer build wrote that this one can't read. Saved back as it was.
    pub(crate) unknown: Unknown,
}

impl Workspace {
    /// The missions of a board; none for a board that has none.
    pub fn missions_on(&self, board: BoardId) -> &[Mission] {
        self.missions.get(&board).map_or(&[], Vec::as_slice)
    }

    /// The fields kept for a newer build.
    pub const fn unknown(&self) -> &Unknown {
        &self.unknown
    }
}

#[cfg(test)]
mod tests;
