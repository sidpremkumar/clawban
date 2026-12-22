//! Where things are in the workspace, so a lookup doesn't walk it. Cards that are being deleted are only in the index by
//! id.

use std::collections::HashMap;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::{AgentId, BoardId, CardId, ColumnId, MissionId, RexBlockId, ThreadId};
use clawban_store::workspace::{Place, Workspace};

/// Places in `boards` and `cards`. Lists of cards are in the order the cards are stored, unless they say otherwise.
#[derive(Debug, Default)]
pub(super) struct Indexes {
    pub boards: HashMap<BoardId, usize>,
    pub missions: HashMap<MissionId, BoardId>,
    pub cards: HashMap<CardId, Place>,
    pub by_board: HashMap<BoardId, Vec<Place>>,
    /// In the order they have in the column.
    pub by_column: HashMap<ColumnId, Vec<Place>>,
    pub with_agent: Vec<Place>,
    pub by_t3_thread: HashMap<ThreadId, Place>,
    pub by_rex_block: HashMap<RexBlockId, Place>,
    pub by_rex_agent: HashMap<AgentId, Place>,
    pub by_pr: HashMap<String, Vec<Place>>,
}

impl Indexes {
    pub(super) fn new(work: &Workspace) -> Self {
        let boards = work.boards.iter().zip(0..);
        let mut out = Self {
            boards: boards.map(|(b, i)| (b.id, i)).collect(),
            ..Self::default()
        };
        for (board, missions) in &work.missions {
            out.missions.extend(missions.iter().map(|m| (m.id, *board)));
        }
        // The last of two cards with one thread wins, so the order matters.
        let mut placed: Vec<_> = work.cards.placed().collect();
        placed.sort_by_key(|(place, _)| *place);
        for (i, card) in placed {
            out.cards.insert(card.id, i);
            if card.pending_archive {
                continue;
            }
            out.by_board.entry(card.board_id).or_default().push(i);
            out.by_column.entry(card.column_id).or_default().push(i);
            let Some(agent) = &card.agent else { continue };
            out.with_agent.push(i);
            for pr in &agent.pull_requests {
                let cards = out.by_pr.entry(pr.url.clone()).or_default();
                // An agent can report one twice.
                if cards.last() != Some(&i) {
                    cards.push(i);
                }
            }
            match &agent.rex {
                Some(pane) if agent.effective_runtime() == RuntimeKind::Rex => {
                    out.by_rex_block.insert(pane.block_id.clone(), i);
                    out.by_rex_agent.insert(pane.agent_id.clone(), i);
                }
                _ => {
                    out.by_t3_thread.insert(agent.thread_id.clone(), i);
                }
            }
        }
        for cards in out.by_column.values_mut() {
            let order = |i: &Place| work.cards[*i].sort_order;
            cards.sort_by(|a, b| order(a).total_cmp(&order(b)));
        }
        out
    }
}
