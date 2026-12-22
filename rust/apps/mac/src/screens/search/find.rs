//! What a search finds. The ranking is the domain's.

use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::search::mentions::{self, BoardMatch};

use crate::shell::state::AppState;

/// Cards without an agent, and boards, are only a few below the agents.
const CARDS: usize = 12;
const BOARDS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// A card whose agent opens.
    Agent(CardId),
    Card(CardId),
    Board(BoardId),
}

impl Found {
    pub fn key(self) -> String {
        match self {
            Self::Agent(id) | Self::Card(id) => format!("found-{id}"),
            Self::Board(id) => format!("found-board-{id}"),
        }
    }
}

/// Agents, then cards without one, then boards. Without a query, only the agents.
pub fn find(app: &AppState, query: &str) -> Vec<Found> {
    let Some(view) = app.view() else {
        return Vec::new();
    };
    let agents = view.search_agents(query, app.seen());
    let mut found: Vec<_> = agents.iter().map(|card| Found::Agent(card.id)).collect();
    if query.trim().is_empty() {
        return found;
    }
    // The board on show first, as in a mention.
    let mut boards = view.boards();
    boards.sort_by_key(|board| Some(board.id) != app.selected);
    let cards = boards.iter().flat_map(|board| {
        let cards = view.workspace().cards.on(board.id);
        let all = std::slice::from_ref(*board);
        mentions::cards(cards, all, query, Some(board.id), |_| None, CARDS)
    });
    let cards = cards.map(|found| found.card).filter(|c| c.agent.is_none());
    found.extend(cards.take(CARDS).map(|card| Found::Card(card.id)));

    let hits = view.workspace().boards.iter();
    let hits = hits.flat_map(|board| {
        let one = std::slice::from_ref(board);
        mentions::boards(one, query, None, 1)
    });
    let hits = hits.filter_map(|hit| match hit {
        BoardMatch::Board(board) => Some(Found::Board(board.id)),
        BoardMatch::Canvas(..) => None,
    });
    found.extend(hits.take(BOARDS));
    found
}
