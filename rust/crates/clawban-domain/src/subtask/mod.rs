//! Subtasks: cards that are parts of other cards.
//!
//! Counts are `usize`, and canceled subtasks are left out of every one but their own.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::board::Board;
use crate::board::column::ColumnRole;
use crate::card::Card;
use crate::ids::CardId;

/// Where a card's subtasks stand, from the columns they are in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rollup {
    /// Subtasks that aren't canceled.
    pub total: usize,
    pub done: usize,
    /// In an In Progress or In Review column.
    pub in_progress: usize,
    pub canceled: usize,
}

impl Rollup {
    /// There are subtasks, and all are done.
    pub const fn is_complete(&self) -> bool {
        self.total > 0 && self.done == self.total
    }

    /// Work on at least one has begun.
    pub const fn is_started(&self) -> bool {
        self.done > 0 || self.in_progress > 0
    }

    /// "3 subtasks · 1 done".
    pub fn summary(&self) -> String {
        match (self.total, self.canceled) {
            (0, 0) => return "no subtasks".to_owned(),
            (0, n) => return format!("{n} canceled"),
            _ => {}
        }
        let s = if self.total == 1 { "" } else { "s" };
        let done = if self.is_complete() {
            "all done".to_owned()
        } else {
            format!("{} done", self.done)
        };
        format!("{} subtask{s} · {done}", self.total)
    }

    /// The column role a parent that follows its subtasks should have, or `None` for no opinion.
    pub const fn implied_role(&self) -> Option<ColumnRole> {
        if self.is_complete() {
            Some(ColumnRole::Done)
        } else if self.is_started() {
            Some(ColumnRole::InProgress)
        } else {
            None
        }
    }

    fn add(&mut self, role: Option<ColumnRole>) {
        if role == Some(ColumnRole::Canceled) {
            self.canceled += 1;
            return;
        }
        self.total += 1;
        match role {
            Some(ColumnRole::Done) => self.done += 1,
            Some(ColumnRole::InProgress | ColumnRole::Review) => self.in_progress += 1,
            _ => {}
        }
    }
}

/// A card's parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parent {
    /// A card on the same board.
    Card {
        id: CardId,
        identifier: Option<String>,
        title: String,
    },
    /// An issue that isn't on the board, known only by its Linear identifier.
    OffBoard { identifier: String },
}

impl Parent {
    /// The parent's card, when it's on the board.
    pub const fn card_id(&self) -> Option<CardId> {
        match self {
            Self::Card { id, .. } => Some(*id),
            Self::OffBoard { .. } => None,
        }
    }

    /// The parent's Linear identifier.
    pub fn identifier(&self) -> Option<&str> {
        match self {
            Self::Card { identifier, .. } => identifier.as_deref(),
            Self::OffBoard { identifier } => Some(identifier),
        }
    }

    /// What to call it: its identifier, else its title.
    pub fn label(&self) -> &str {
        match self {
            Self::Card {
                identifier, title, ..
            } => identifier.as_ref().unwrap_or(title),
            Self::OffBoard { identifier } => identifier,
        }
    }
}

/// How one card sits among a board's parents and subtasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relations {
    pub parent: Option<Parent>,
    /// The subtasks on the board, in column order then card order.
    pub children: Vec<CardId>,
    pub rollup: Rollup,
}

/// The relations among `board`'s cards; cards with neither a parent nor subtasks have none. A card's parent is the one
/// its `parent_card_id` names, else the one whose Linear identifier it names. A card is never its own parent.
pub fn relations(cards: &[Card], board: &Board) -> BTreeMap<CardId, Relations> {
    let on_board: Vec<&Card> = cards
        .iter()
        .filter(|c| c.board_id == board.id && !c.pending_archive)
        .collect();
    let by_id: HashMap<CardId, &Card> = on_board.iter().map(|c| (c.id, *c)).collect();
    let identifier = |c: &Card| c.linear_issue().map(|l| l.identifier.clone());
    let by_identifier: HashMap<String, &Card> = on_board
        .iter()
        .filter_map(|c| Some((identifier(c)?.to_uppercase(), *c)))
        .collect();
    let mut out: BTreeMap<CardId, Relations> = BTreeMap::new();
    let mut children: HashMap<CardId, Vec<&Card>> = HashMap::new();
    for card in on_board {
        let named = card.parent_identifier.as_ref().map(|i| i.to_uppercase());
        let parent = card
            .parent_card_id
            .and_then(|id| by_id.get(&id))
            .or_else(|| named.as_ref().and_then(|i| by_identifier.get(i)))
            .filter(|p| p.id != card.id);
        let parent = if let Some(p) = parent {
            children.entry(p.id).or_default().push(card);
            Parent::Card {
                id: p.id,
                identifier: identifier(p),
                title: p.title.clone(),
            }
        } else {
            match &card.parent_identifier {
                Some(i) if named != identifier(card).map(|own| own.to_uppercase()) => {
                    Parent::OffBoard {
                        identifier: i.clone(),
                    }
                }
                _ => continue,
            }
        };
        out.entry(card.id).or_default().parent = Some(parent);
    }
    let place = |c: &Card| board.columns.iter().position(|col| col.id == c.column_id);
    for (parent, mut kids) in children {
        kids.sort_by(|a, b| {
            place(a)
                .unwrap_or(0)
                .cmp(&place(b).unwrap_or(0))
                .then(a.sort_order.total_cmp(&b.sort_order))
        });
        let entry = out.entry(parent).or_default();
        for kid in &kids {
            entry.rollup.add(place(kid).map(|i| board.columns[i].role));
        }
        entry.children = kids.iter().map(|k| k.id).collect();
    }
    out
}

/// Whether making `parent` the parent of `child` would put a card under itself.
pub fn would_loop(child: CardId, parent: CardId, relations: &BTreeMap<CardId, Relations>) -> bool {
    let mut seen = HashSet::new();
    let mut cursor = Some(parent);
    while let Some(id) = cursor.filter(|id| seen.insert(*id)) {
        if id == child {
            return true;
        }
        cursor = relations
            .get(&id)
            .and_then(|r| r.parent.as_ref())
            .and_then(Parent::card_id);
    }
    false
}

#[cfg(test)]
mod tests;
