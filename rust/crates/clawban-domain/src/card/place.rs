//! Where a card sits: its place in a column, and moving it to another column or board.

use super::{Card, CardMove, Rehome};
use crate::board::Board;
use crate::board::column::{Column, ColumnRole};
use crate::ids::{CardId, ColumnId};
use crate::time::Timestamp;

/// Why a card can't move to another board.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MoveError {
    #[error("That card is being deleted.")]
    BeingDeleted,
    #[error("This card syncs with {issue} on \"{board}\", so it can't move to another board.")]
    Synced { issue: String, board: String },
    #[error("{issue} already syncs on another board (card \"{card}\").")]
    SyncsElsewhere { issue: String, card: String },
    #[error("Board \"{0}\" has no columns yet.")]
    NoColumns(String),
}

/// Where in a column a card goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Above the others: how a card arrives that nobody placed by hand.
    #[default]
    Top,
    /// Just before this card, or last if it isn't there.
    Before(CardId),
    Bottom,
}

/// The cards of a column that are on show, in order.
pub fn in_column<'c>(cards: impl IntoIterator<Item = &'c Card>, column: ColumnId) -> Vec<&'c Card> {
    let mut out: Vec<_> = cards
        .into_iter()
        .filter(|c| c.column_id == column && !c.pending_archive)
        .collect();
    // Stable, so cards with the same place keep the order they were made in.
    out.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
    out
}

/// The sort order that puts a card above the others in `column`.
pub fn top<'c>(
    cards: impl IntoIterator<Item = &'c Card>,
    column: ColumnId,
    without: Option<CardId>,
) -> f64 {
    let first = in_column(cards, column)
        .into_iter()
        .find(|c| Some(c.id) != without);
    first.map_or(0.0, |c| c.sort_order - 1.0)
}

/// The sort order that puts a card below the others in `column`.
pub fn bottom<'c>(cards: impl IntoIterator<Item = &'c Card>, column: ColumnId) -> f64 {
    in_column(cards, column)
        .last()
        .map_or(0.0, |c| c.sort_order + 1.0)
}

/// The column's cards in their new order, with `card` at `place` among them.
pub fn order_with<'c>(
    cards: impl IntoIterator<Item = &'c Card>,
    column: ColumnId,
    card: CardId,
    before: Option<CardId>,
) -> Vec<CardId> {
    let mut ids: Vec<_> = in_column(cards, column).into_iter().map(|c| c.id).collect();
    ids.retain(|id| *id != card);
    let at = before
        .and_then(|b| ids.iter().position(|id| *id == b))
        .unwrap_or(ids.len());
    ids.insert(at, card);
    ids
}

impl Card {
    /// Linear and the card are kept the same: it's on a Linear board and isn't local-only.
    pub const fn syncs_on(&self, board: &Board) -> bool {
        board.linear.is_some() && !self.local_only
    }

    /// The Linear column a card with auto-move off is pinned away from, when Linear has it somewhere else.
    pub fn pinned_linear_column<'b>(&self, board: &'b Board) -> Option<&'b Column> {
        let state = self
            .linear
            .as_ref()
            .filter(|_| !self.moves_with_agent)?
            .pinned_state_id
            .as_ref()?;
        let column = board
            .columns
            .iter()
            .find(|c| c.linear_state_id.as_ref() == Some(state))?;
        (column.id != self.column_id).then_some(column)
    }

    /// Puts the card in `column`, noting who did it. Returns the moves log line, or `None` when it was there already.
    pub fn enter(
        &mut self,
        column: ColumnId,
        board: &Board,
        by: &str,
        now: Timestamp,
    ) -> Option<String> {
        if self.column_id == column {
            return None;
        }
        let name = |id| {
            let found = board.columns.iter().find(|c| c.id == id);
            found.map_or("?", |c| &c.name).to_owned()
        };
        let (from, to) = (name(self.column_id), name(column));
        let label = match &self.linear {
            Some(issue) => issue.identifier.clone(),
            None => format!("“{}”", self.title.chars().take(60).collect::<String>()),
        };
        let line = format!("{}: {label} {from} → {to} by {by}", board.name);
        self.last_move = Some(CardMove {
            from,
            to,
            by: by.to_owned(),
            at: now,
        });
        self.column_id = column;
        self.updated_at = now;
        Some(line)
    }

    /// The user took the card from `old` back into an open column: its agent no longer moves it, so it isn't pulled
    /// back to Done.
    pub fn stop_auto_move_if_reopened(&mut self, old: ColumnId, board: &Board) {
        if self.agent.is_some()
            && self.moves_with_agent
            && board.is_closed_column(old)
            && !board.is_closed_column(self.column_id)
        {
            self.moves_with_agent = false;
            self.auto_move_off_by_move = true;
        }
    }

    /// The card on board `to`: in the column with the same role (else To Do, else the first shown), at its top. Its
    /// agent keeps the project it was started in, and on a Linear board the card arrives local-only, so the move alone
    /// never makes an issue. Refuses a card that syncs with an issue.
    pub fn moved<'c>(
        &self,
        from: &Board,
        to: &Board,
        cards: impl IntoIterator<Item = &'c Self>,
        now: Timestamp,
    ) -> Result<Self, MoveError> {
        if self.board_id != from.id || from.id == to.id {
            return Ok(self.clone());
        }
        if self.pending_archive {
            return Err(MoveError::BeingDeleted);
        }
        if let Some(issue) = &self.linear {
            return Err(MoveError::Synced {
                issue: issue.identifier.clone(),
                board: from.name.clone(),
            });
        }
        let role = from
            .columns
            .iter()
            .find(|c| c.id == self.column_id)
            .map(|c| c.role);
        let mut shown = to.columns.iter().filter(|c| !c.hidden);
        let column = shown
            .clone()
            .find(|c| Some(c.role) == role)
            .or_else(|| to.column_for(ColumnRole::Todo))
            .or_else(|| shown.next())
            .or_else(|| to.columns.first())
            .ok_or_else(|| MoveError::NoColumns(to.name.clone()))?;
        let mut card = self.clone();
        card.keep_workspace_of(from, to);
        card.sort_order = top(cards, column.id, Some(self.id));
        card.board_id = to.id;
        card.column_id = column.id;
        // A mission belongs to one board.
        card.mission_id = None;
        card.local_only = to.linear.is_some();
        card.dirty = false;
        card.updated_at = now;
        Ok(card)
    }

    /// A card with an agent that worked in the old board's project gets that project as its own.
    fn keep_workspace_of(&mut self, from: &Board, to: &Board) {
        let Some(agent) = &self.agent else { return };
        if agent.effective_runtime() == crate::agent_runtime::RuntimeKind::Rex {
            let there = to.rex.as_ref().map(|r| &r.repo_path);
            let old = from
                .rex
                .as_ref()
                .filter(|r| Some(&r.repo_path) != there)
                .cloned();
            self.rex = self.rex.take().or(old);
        } else {
            let there = to.t3.as_ref().map(|t| &t.project_id);
            let old = from
                .t3
                .as_ref()
                .filter(|t| Some(&t.project_id) != there)
                .cloned();
            self.t3 = self.t3.take().or(old);
        }
    }

    /// "Move to Board": like [`Card::moved`], and its Linear side follows. To a Linear board the card takes its issue
    /// along, or gets a new one; to a personal board it keeps the issue only as a reference. `cards` are every board's.
    pub fn moved_to_board<'c>(
        &self,
        from: &Board,
        to: &Board,
        cards: impl IntoIterator<Item = &'c Self> + Clone,
        now: Timestamp,
    ) -> Result<Self, MoveError> {
        if self.board_id != from.id || from.id == to.id {
            return Ok(self.clone());
        }
        let issue = self.linear_issue().cloned();
        let syncs = |c: &&Self| {
            let theirs = c.linear.as_ref().map(|l| &l.issue_id);
            c.id != self.id && theirs.is_some() && theirs == issue.as_ref().map(|i| &i.issue_id)
        };
        if let (Some(link), Some(_), Some(other)) =
            (&issue, &to.linear, cards.clone().into_iter().find(syncs))
        {
            return Err(MoveError::SyncsElsewhere {
                issue: link.identifier.clone(),
                card: other.title.clone(),
            });
        }
        let unlinked = Self {
            linear: None,
            ..self.clone()
        };
        let mut card = unlinked.moved(from, to, cards, now)?;
        card.parent_card_id = None;
        let Some(target) = &to.linear else {
            card.imported_from = issue;
            card.rehome = None;
            return Ok(card);
        };
        card.local_only = false;
        card.dirty = true;
        let Some(mut issue) = issue else {
            return Ok(card);
        };
        // The old board's milestone means nothing here; the next pull reads what Linear says.
        issue.milestone_id = None;
        card.linear = Some(issue);
        card.imported_from = None;
        let changes_team = from
            .linear
            .as_ref()
            .is_some_and(|l| l.team_id != target.team_id);
        let first = self.rehome.as_ref();
        card.rehome = Some(Rehome {
            from_board_id: first.map_or(from.id, |r| r.from_board_id),
            from_column_id: first.map_or(self.column_id, |r| r.from_column_id),
            clear_project: changes_team && target.project_id.is_none(),
        });
        Ok(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::fixtures::{T0, after, card_in, issue, personal_board, project_board};

    fn at(board: &Board, title: &str, order: f64) -> Card {
        let mut card = card_in(board, ColumnRole::Todo, title);
        card.sort_order = order;
        card
    }

    #[test]
    fn a_card_is_put_above_below_and_between_the_others() {
        let board = personal_board("B");
        let cards = [
            at(&board, "b", 5.0),
            at(&board, "a", -2.0),
            at(&board, "c", 7.0),
        ];
        let column = cards[0].column_id;
        assert!((top(&cards, column, None) - -3.0).abs() < f64::EPSILON);
        let without = top(&cards, column, Some(cards[1].id));
        assert!((without - 4.0).abs() < f64::EPSILON);
        assert!((bottom(&cards, column) - 8.0).abs() < f64::EPSILON);
        let [b, a, c] = [cards[0].id, cards[1].id, cards[2].id];
        assert_eq!(order_with(&cards, column, c, Some(b)), [a, c, b]);
        assert_eq!(order_with(&cards, column, a, None), [b, c, a]);
        assert_eq!(order_with(&cards, column, a, Some(a)), [b, c, a]);
    }

    #[test]
    fn entering_a_column_is_noted_and_told() {
        let board = personal_board("Chores");
        let mut card = card_in(&board, ColumnRole::Todo, "Water plants");
        assert_eq!(card.enter(card.column_id, &board, "you", after(1)), None);
        assert_eq!((card.updated_at, &card.last_move), (T0, &None));
        let done = board.column_for(ColumnRole::Done).unwrap().id;
        let line = card.enter(done, &board, "you", after(1)).unwrap();
        assert_eq!(line, "Chores: “Water plants” To Do → Done by you");
        let moved = card.last_move.clone().unwrap();
        assert_eq!(
            (moved.from.as_str(), moved.to.as_str(), moved.by.as_str()),
            ("To Do", "Done", "you")
        );
        card.linear = Some(issue("ENG-1"));
        let todo = board.column_for(ColumnRole::Todo).unwrap().id;
        let line = card.enter(todo, &board, "Linear", after(2)).unwrap();
        assert_eq!(line, "Chores: ENG-1 Done → To Do by Linear");
    }

    #[test]
    fn a_card_that_syncs_or_is_going_stays_on_its_board() {
        let (from, to) = (project_board("From"), personal_board("To"));
        let mut card = card_in(&from, ColumnRole::Review, "C");
        let moved = card.moved(&from, &to, &[], T0).unwrap();
        assert_eq!(
            moved.column_id,
            to.column_for(ColumnRole::Todo).unwrap().id,
            "no In Review there"
        );
        card.linear = Some(issue("ENG-1"));
        assert_eq!(
            card.moved(&from, &to, &[], T0).unwrap_err().to_string(),
            "This card syncs with ENG-1 on \"From\", so it can't move to another board."
        );
        card.pending_archive = true;
        assert_eq!(
            card.moved(&from, &to, &[], T0),
            Err(MoveError::BeingDeleted)
        );
        let empty = Board {
            columns: Vec::new(),
            ..personal_board("Empty")
        };
        let plain = card_in(&from, ColumnRole::Todo, "C");
        assert_eq!(
            plain.moved(&from, &empty, &[], T0),
            Err(MoveError::NoColumns("Empty".to_owned()))
        );
    }
}
