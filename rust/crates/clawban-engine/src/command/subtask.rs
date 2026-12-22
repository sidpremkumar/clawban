//! Subtasks of local cards. A synced card's parent is its issue's, so only Linear changes that.

use clawban_domain::ids::CardId;
use clawban_domain::subtask::{relations, would_loop};

use super::{CommandError, Made};
use crate::engine::Draft;

/// What a card is a subtask of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParentRef {
    /// A card on the same board.
    Card(CardId),
    /// A Linear issue no card on the board has: "PLA-123".
    Issue(String),
}

#[derive(Clone, Debug)]
pub enum SubtaskCommand {
    /// Makes a card a subtask of another, or of nothing.
    SetParent {
        card: CardId,
        parent: Option<ParentRef>,
    },
}

impl SubtaskCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        let Self::SetParent { card: id, parent } = self;
        let card = draft.card(id)?;
        let board = draft.board(card.board_id)?;
        if card.linear.is_some() || card.syncs_on(board) {
            return Err(CommandError::ParentIsLinears(card.title.clone()));
        }
        let (parent, identifier) = match parent {
            Some(ParentRef::Card(parent)) => {
                let other = draft.card(parent)?;
                if other.board_id != card.board_id {
                    return Err(CommandError::ParentElsewhere);
                }
                if would_loop(id, parent, &relations(draft.work.cards.on(board.id), board)) {
                    return Err(CommandError::ParentLoop {
                        parent: other.title.clone(),
                        card: card.title.clone(),
                    });
                }
                (Some(parent), None)
            }
            Some(ParentRef::Issue(name)) => (None, Some(name.trim().to_uppercase())),
            None => (None, None),
        };
        let now = draft.now;
        if (&card.parent_card_id, &card.parent_identifier) != (&parent, &identifier) {
            draft.edit_card(id, |card| {
                card.parent_card_id = parent;
                card.parent_identifier = identifier;
                card.updated_at = now;
            })?;
        }
        Ok(Made::Nothing)
    }
}
