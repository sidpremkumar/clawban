//! Moving a card to another column, the way everyone does it: the user, an agent's progress, Linear.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::place;
use clawban_domain::ids::{CardId, ColumnId};

use super::CommandError;
use crate::engine::Draft;
use crate::events::Errand;

/// Who moved a card. It shows on the card and in `moves.log`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum By {
    /// By hand. Taking a card with an agent out of Done or Canceled stops the agent from moving it, or it would be back
    /// there at once.
    User,
    #[default]
    Clawban,
    /// "its column was removed in Board Settings".
    Other(String),
}

impl By {
    fn text(&self) -> &str {
        match self {
            Self::User => "you",
            Self::Clawban => "Clawban",
            Self::Other(who) => who,
        }
    }
}

/// Where a card goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveTo {
    /// The top of a column: the latest arrival first. In the card's own column, the end.
    Column(ColumnId),
    /// Where the user dropped it: just before this card, or at the end.
    Place {
        column: ColumnId,
        before: Option<CardId>,
    },
    /// The top of the board's column with this role. Without one, it stays.
    Role(ColumnRole),
}

pub(super) fn shift(
    draft: &mut Draft<'_>,
    id: CardId,
    to: MoveTo,
    by: &By,
) -> Result<(), CommandError> {
    let mut card = draft.card(id)?.clone();
    let board = draft.board(card.board_id)?.clone();
    let (column, before) = match to {
        MoveTo::Column(column) if column == card.column_id => (column, Some(None)),
        MoveTo::Column(column) => (column, None),
        MoveTo::Place { column, before } => (column, Some(before)),
        MoveTo::Role(role) => match board.column_for(role) {
            Some(column) if column.id != card.column_id => (column.id, None),
            _ => return Ok(()),
        },
    };
    let target = board.columns.iter().find(|c| c.id == column);
    let target = target.ok_or(CommandError::ColumnGone)?;
    let cards = &mut draft.work.cards;
    match before {
        None => card.sort_order = place::top(cards.on(board.id), column, Some(id)),
        Some(before) => {
            let order = place::order_with(cards.on(board.id), column, id, before);
            for (n, placed) in (0_u32..).zip(order) {
                if placed == id {
                    card.sort_order = f64::from(n);
                } else {
                    cards.edit(placed, |other| other.sort_order = f64::from(n));
                }
            }
        }
    }
    let old = card.column_id;
    let Some(line) = card.enter(column, &board, by.text(), draft.now) else {
        draft.put(card);
        return Ok(());
    };
    draft.errands.push(Errand::LogMove(line));
    // The move goes to Linear, which then agrees with the card again.
    if let Some(issue) = &mut card.linear {
        issue.pinned_state_id = None;
    }
    if *by == By::User {
        card.stop_auto_move_if_reopened(old, &board);
    }
    if card.syncs_on(&board) {
        card.dirty = true;
    } else if board.linear.is_none()
        && card.linear.is_none()
        && let Some(issue) = &card.imported_from
    {
        draft.errands.push(Errand::MoveReferencedIssue {
            issue: issue.issue_id.clone(),
            role: target.role,
            column: target.name.clone(),
        });
    }
    draft.put(card);
    Ok(())
}
