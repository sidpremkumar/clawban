//! What the screens and the MCP tools read: a [`View`] of the workspace at one moment, with indexes, and the models
//! built from it.
//!
//! A view never changes and never waits. What a query needs besides the workspace (the time, pull requests as last
//! read) comes in as [`Seen`]. The one thing that has to be read from disk, a canvas's page, comes back as a
//! [`Loadable`].

mod agents;
mod boards;
mod cards;
mod indexes;
mod missions;
mod pages;
mod panel;
pub mod scans;
#[cfg(test)]
mod tests;

pub use agents::{AgentCards, WaitingCount};
pub use boards::{BoardColumns, BoardList, BoardSummary, CanvasList, ColumnCards, InboxRow};
pub use cards::CardDetail;
pub use missions::{MissionState, StageState};
pub use pages::Loadable;
pub(crate) use pages::{Pages, read as read_page};
pub use panel::{
    PanelPage, captain_chat_shows, captain_width, mission_filter, shows_shipping_yard,
};

use std::sync::Arc;

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::mission_facts::MissionFacts;
use clawban_domain::board::{Board, BoardSection};
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::Mission;
use clawban_domain::mission::dispatch::MaxParallel;
use clawban_domain::mission::site::Site;
use clawban_domain::mission::validator::NoRepo;
use clawban_domain::pr::PrDetails;
use clawban_domain::time::Timestamp;
use clawban_store::workspace::{Cards, Place, Workspace};

use indexes::Indexes;

/// The workspace at one moment. Take a new one ([`crate::engine::Engine::view`]) after a change.
#[derive(Debug)]
pub struct View {
    work: Arc<Workspace>,
    indexes: Indexes,
}

/// What is known besides the workspace when a query is made.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub now: Timestamp,
    /// Pull requests as they were last read. Without them, a mission goes by what its cards say.
    pub pulls: &'a [PrDetails],
    /// Cards whose agent is being started right now.
    pub starting: &'a [CardId],
}

impl Seen<'_> {
    /// Nothing but the time.
    pub const fn at(now: Timestamp) -> Self {
        Self {
            now,
            pulls: &[],
            starting: &[],
        }
    }
}

/// What a mission's rules look at on a board, for questions about how it stands. Nothing is started from it.
pub(crate) fn site<'a>(work: &'a Workspace, board: &'a Board, seen: Seen<'a>) -> Site<'a> {
    Site {
        board,
        cards: work.cards.on(board.id),
        pulls: seen.pulls,
        starting: seen.starting,
        // Neither of these has a part in how a mission stands.
        max_parallel: MaxParallel::default(),
        seed: [0; 16],
        repo: &NoRepo,
        now: seen.now,
    }
}

/// What the rest of a board asks about its missions.
pub(crate) fn facts(work: &Workspace, board: &Board, seen: Seen<'_>) -> Vec<MissionFacts> {
    let site = site(work, board, seen);
    let missions = work.missions_on(board.id).iter();
    missions.map(|m| m.facts(&site)).collect()
}

impl View {
    pub fn new(work: Arc<Workspace>) -> Self {
        Self {
            indexes: Indexes::new(&work),
            work,
        }
    }

    /// Whether it still shows `workspace`.
    pub fn is_of(&self, workspace: &Arc<Workspace>) -> bool {
        Arc::ptr_eq(&self.work, workspace)
    }

    pub fn workspace(&self) -> &Workspace {
        &self.work
    }

    /// Every board's cards, those being deleted too.
    pub fn all_cards(&self) -> &Cards {
        &self.work.cards
    }

    pub fn board(&self, id: BoardId) -> Option<&Board> {
        Some(&self.work.boards[*self.indexes.boards.get(&id)?])
    }

    /// Any card, one that is being deleted too.
    pub fn card(&self, id: CardId) -> Option<&Card> {
        Some(&self.work.cards[*self.indexes.cards.get(&id)?])
    }

    pub fn mission(&self, id: MissionId) -> Option<(&Board, &Mission)> {
        let board = *self.indexes.missions.get(&id)?;
        let mut missions = self.work.missions_on(board).iter();
        Some((self.board(board)?, missions.find(|m| m.id == id)?))
    }

    /// Whether what a link names is still there.
    pub fn has_link(&self, link: DeepLink) -> bool {
        match link {
            DeepLink::Board(id) | DeepLink::Captain(id) | DeepLink::Inbox(id) => {
                self.board(id).is_some()
            }
            DeepLink::Card(id) | DeepLink::AgentChat(id) => self.card(id).is_some(),
            DeepLink::Mission(id) => self.mission(id).is_some(),
        }
    }

    pub fn missions_on(&self, board: BoardId) -> &[Mission] {
        self.work.missions_on(board)
    }

    pub fn section(&self, id: clawban_domain::ids::SectionId) -> Option<&BoardSection> {
        self.work.sections.iter().find(|s| s.id == id)
    }

    /// What a board's rules ask about its missions.
    pub fn facts(&self, board: &Board, seen: Seen<'_>) -> Vec<MissionFacts> {
        scans::board();
        facts(&self.work, board, seen)
    }

    fn at(&self, places: Option<&Vec<Place>>) -> impl Iterator<Item = &Card> {
        let places = places.map_or(&[][..], Vec::as_slice);
        places.iter().map(|i| &self.work.cards[*i])
    }
}
