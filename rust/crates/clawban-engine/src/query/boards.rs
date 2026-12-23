//! Boards: the sidebar's list, what a row shows, a board's columns, its canvases and the Inbox.

use std::collections::{BTreeMap, HashSet};

use clawban_domain::board::canvas::{Canvas, LinkedCanvas};
use clawban_domain::board::column::Column;
use clawban_domain::board::completion::sidebar_icon;
use clawban_domain::board::{Board, BoardIcon, BoardSection};
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, ColumnId, InboxItemId, LinearProjectId, MissionId};
use clawban_domain::inbox::InboxItem;
use clawban_domain::mission::model::{Progress, progress};
use clawban_domain::pr::PullRequestRef;
use clawban_domain::subtask::{Relations, relations};

use super::{Seen, View, scans};

/// The sidebar's boards, each group in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardList {
    /// Open boards in no section that aren't linked to Linear.
    pub personal: Vec<BoardId>,
    /// Open boards in no section that are.
    pub linked: Vec<BoardId>,
    pub sections: Vec<(clawban_domain::ids::SectionId, Vec<BoardId>)>,
    /// From every section, the latest first.
    pub completed: Vec<BoardId>,
}

/// What a board's row, its toolbar and its "next" bar show.
#[derive(Clone, Debug)]
pub struct BoardSummary<'v> {
    pub board: &'v Board,
    /// A green check while the board is completed.
    pub icon: Option<BoardIcon>,
    /// Cards that aren't in Done or Canceled.
    pub open: usize,
    /// Cards that wait on the user: failed first, then a question, then "your turn".
    pub needing_user: Vec<CardId>,
    /// Inbox items that do.
    pub inbox_needing_user: usize,
    /// Cards whose agent is running.
    pub active: Vec<CardId>,
    /// A card has an agent or a workspace of its own.
    pub has_agents: bool,
    /// Where "Open in Linear" goes.
    pub linear_url: Option<&'v str>,
    pub pull_requests: Vec<(CardId, &'v PullRequestRef)>,
    pub missions: BTreeMap<MissionId, Progress>,
}

/// A board as the canvas draws it.
#[derive(Clone, Debug)]
pub struct BoardColumns<'v> {
    pub board: &'v Board,
    /// Every column, hidden and folded ones too.
    pub columns: Vec<ColumnCards<'v>>,
    /// Parents, subtasks and how far they are, for the cards that have any.
    pub relations: BTreeMap<CardId, Relations>,
}

#[derive(Clone, Debug)]
pub struct ColumnCards<'v> {
    pub column: &'v Column,
    pub cards: Vec<&'v Card>,
}

/// An item of a board's Inbox.
#[derive(Clone, Copy, Debug)]
pub struct InboxRow<'v> {
    pub board: &'v Board,
    pub item: &'v InboxItem,
    /// Counts for the user: a decision or an action the captain isn't still looking at or holding.
    pub needs_user: bool,
}

/// A board's canvases.
#[derive(Clone, Debug)]
pub struct CanvasList<'v> {
    /// Favourites first, then the newest.
    pub canvases: Vec<&'v Canvas>,
    /// The one the board opens on. A mission's canvas never is.
    pub main: Option<&'v Canvas>,
    pub linked: &'v [LinkedCanvas],
}

impl View {
    /// Every board in the user's order.
    pub fn boards(&self) -> Vec<&Board> {
        scans::workspace();
        let mut boards: Vec<_> = self.work.boards.iter().collect();
        boards.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
        boards
    }

    pub fn sections(&self) -> Vec<&BoardSection> {
        let mut sections: Vec<_> = self.work.sections.iter().collect();
        sections.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
        sections
    }

    pub fn board_list(&self) -> BoardList {
        let mut out = BoardList {
            sections: self.sections().iter().map(|s| (s.id, vec![])).collect(),
            ..BoardList::default()
        };
        let mut completed = Vec::new();
        for board in self.boards() {
            let section = out
                .sections
                .iter_mut()
                .find(|(id, _)| Some(*id) == board.section_id);
            if let Some(at) = board.completed_at {
                completed.push((at, board.id));
            } else if let Some((_, boards)) = section {
                boards.push(board.id);
            } else if board.linear.is_some() {
                out.linked.push(board.id);
            } else {
                out.personal.push(board.id);
            }
        }
        completed.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        out.completed = completed.into_iter().map(|(_, id)| id).collect();
        out
    }

    pub fn has_linear_boards(&self) -> bool {
        self.work.boards.iter().any(|b| b.linear.is_some())
    }

    /// The Linear projects that have a board.
    pub fn linked_projects(&self) -> HashSet<&LinearProjectId> {
        let links = self.work.boards.iter().filter_map(|b| b.linear.as_ref());
        links.filter_map(|l| l.project_id.as_ref()).collect()
    }

    /// The board's cards in the order they are stored, without those being deleted.
    pub fn cards_on(&self, board: BoardId) -> impl Iterator<Item = &Card> {
        self.at(self.indexes.by_board.get(&board))
    }

    /// A column's cards from top to bottom. With a mission, only its cards.
    pub fn cards_in(&self, column: ColumnId, mission: Option<MissionId>) -> Vec<&Card> {
        let cards = self.at(self.indexes.by_column.get(&column));
        cards
            .filter(|c| mission.is_none() || c.mission_id == mission)
            .collect()
    }

    pub fn board_summary(&self, id: BoardId, seen: Seen<'_>) -> Option<BoardSummary<'_>> {
        let board = self.board(id)?;
        let facts = self.facts(board, seen);
        let on = board.with(&facts);
        let cards: Vec<_> = self.cards_on(id).collect();
        let agents = cards.iter().filter_map(|c| Some((*c, c.agent.as_ref()?)));
        let missions = self.missions_on(id).iter();
        Some(BoardSummary {
            board,
            icon: sidebar_icon(board),
            open: cards
                .iter()
                .filter(|c| !board.is_closed_column(c.column_id))
                .count(),
            needing_user: self.needing_user_on(on, seen.now),
            inbox_needing_user: on.inbox_needs_user_count(),
            active: agents
                .clone()
                .filter(|(_, agent)| agent.status.is_active())
                .map(|(card, _)| card.id)
                .collect(),
            has_agents: cards
                .iter()
                .any(|c| c.agent.is_some() || c.t3.is_some() || c.rex.is_some()),
            linear_url: cards
                .iter()
                .find_map(|c| Some(c.linear.as_ref()?.url.as_str())),
            pull_requests: agents
                .flat_map(|(card, agent)| agent.pull_requests.iter().map(|pr| (card.id, pr)))
                .collect(),
            missions: missions
                .map(|m| (m.id, progress(m.id, self.work.cards.on(id), board)))
                .collect(),
        })
    }

    /// Every board's summary, in the user's order.
    pub fn board_summaries(&self, seen: Seen<'_>) -> Vec<BoardSummary<'_>> {
        let boards = self.boards();
        let all = boards.iter().map(|b| self.board_summary(b.id, seen));
        all.flatten().collect()
    }

    /// A board's columns and cards. With a mission, only its cards.
    pub fn board_columns(
        &self,
        id: BoardId,
        mission: Option<MissionId>,
    ) -> Option<BoardColumns<'_>> {
        let board = self.board(id)?;
        let columns = board.columns.iter().map(|column| ColumnCards {
            column,
            cards: self.cards_in(column.id, mission),
        });
        Some(BoardColumns {
            board,
            columns: columns.collect(),
            relations: self.relations(board),
        })
    }

    pub(super) fn relations(&self, board: &Board) -> BTreeMap<CardId, Relations> {
        // Most boards have no subtasks.
        let is_subtask = |c: &Card| c.parent_card_id.is_some() || c.parent_identifier.is_some();
        if self.cards_on(board.id).any(is_subtask) {
            relations(self.work.cards.on(board.id), board)
        } else {
            BTreeMap::new()
        }
    }

    pub fn canvases(&self, id: BoardId) -> Option<CanvasList<'_>> {
        let board = self.board(id)?;
        let missions = self.missions_on(id).iter();
        let drawn_for: Vec<_> = missions.filter_map(|m| m.canvas_id.as_ref()).collect();
        Some(CanvasList {
            canvases: Canvas::listed(&board.canvases),
            main: Canvas::main(&board.canvases, &drawn_for),
            linked: &board.linked_canvases,
        })
    }

    /// The open items of every open board, in the user's order of boards, the oldest first on each.
    pub fn inbox(&self) -> Vec<InboxRow<'_>> {
        let boards = self.boards().into_iter().filter(|b| !b.is_completed());
        let rows = boards.flat_map(|board| {
            board.open_inbox().map(move |item| InboxRow {
                board,
                item,
                needs_user: board.inbox_item_needs_user(item),
            })
        });
        rows.collect()
    }

    /// An item by the id someone typed: "IB-1A2B3C".
    pub fn inbox_item(&self, id: &str) -> Option<InboxRow<'_>> {
        let id = InboxItemId::new(id.trim().to_lowercase());
        self.work.boards.iter().find_map(|board| {
            let item = board.inbox.iter().find(|i| i.id == id)?;
            Some(InboxRow {
                board,
                item,
                needs_user: board.inbox_item_needs_user(item),
            })
        })
    }
}
