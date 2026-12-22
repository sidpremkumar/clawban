//! New data for a board that is on screen: cards that changed column are carried there by the claw.

use std::collections::HashMap;

use rune::Tx;

use super::flight;
use super::flights::{Carried, Relocation};
use super::frames::{BoardFrames, Rect};
use super::metrics::CARD_WIDTH;
use super::model::{BoardCard, BoardColumn, Id, Slot};
use super::stack::Stack;
use super::state::BoardState;

impl BoardState {
    /// [`set_columns`](Self::set_columns), and sends the claw for every card that is in another column now, at most six
    /// at a time. `travellers` came from another board or went to one: the claw brings them in from above and takes
    /// them out that way. Any other card that appears or disappears just does.
    ///
    /// Call [`poll`](Self::poll) from the app's own `poll` to keep the claws moving.
    pub fn update_columns(
        &mut self,
        columns: Vec<BoardColumn>,
        travellers: &[Id],
        reduced_motion: bool,
        tx: &mut Tx,
    ) {
        let moved = if reduced_motion {
            Vec::new()
        } else {
            self.relocations(&columns, travellers)
        };
        self.set_columns(columns);
        if moved.is_empty() {
            return;
        }
        // The rows are where they belong at once; what moves is the claw.
        tx.instant();
        let now = tx.clock();
        self.flights.send(moved, now);
        self.poll(now);
        self.arm(tx);
    }

    fn relocations(&mut self, new: &[BoardColumn], travellers: &[Id]) -> Vec<Relocation> {
        let ids = |columns: &[BoardColumn]| -> HashMap<Id, (Id, BoardCard)> {
            let cards = |column: &BoardColumn| {
                let id = column.id.clone();
                let cards = column.cards.to_vec();
                cards
                    .into_iter()
                    .map(move |card| (card.id.clone(), (id.clone(), card)))
            };
            columns.iter().flat_map(cards).collect()
        };
        let mut after = ids(new);
        let in_hand = self.floating().cloned();
        let mut moved = Vec::new();
        let mut dropped = Vec::new();
        for column in &self.columns {
            for (index, card) in column.cards.iter().enumerate() {
                let to = after.remove(&card.id);
                let destination = match &to {
                    Some((to, _)) if *to == column.id => continue,
                    Some((to, _)) => Some(to.clone()),
                    None if travellers.contains(&card.id) => None,
                    None => continue,
                };
                if in_hand.as_ref() == Some(&card.id) {
                    dropped.push(destination);
                    continue;
                }
                let slot = Slot::new(column.id.clone(), index);
                let from = flight::in_sight(self.card_rect(&slot), self.frames.column(&column.id));
                if from.is_none() && !self.is_drawn(destination.as_ref()) {
                    continue;
                }
                moved.push(Relocation {
                    card: to.map_or_else(|| card.clone(), |(_, card)| card),
                    source: Some(column.id.clone()),
                    following: column.cards[index + 1..]
                        .iter()
                        .map(|card| card.id.clone())
                        .collect(),
                    destination,
                    from: from.map(|rect| in_board(&self.frames, rect)),
                    width: from.map_or_else(|| self.card_width(), |[_, _, width, _]| width),
                });
            }
        }
        for id in travellers {
            if let Some((column, card)) = after.remove(id)
                && self.is_drawn(Some(&column))
            {
                moved.push(Relocation {
                    card,
                    source: None,
                    following: Vec::new(),
                    destination: Some(column),
                    from: None,
                    width: self.card_width(),
                });
            }
        }
        for column in dropped {
            self.flights.arrived(column.as_ref());
        }
        moved
    }

    fn is_drawn(&self, column: Option<&Id>) -> bool {
        column.is_some_and(|column| self.frames.column(column).is_some())
    }

    fn card_rect(&self, slot: &Slot) -> Option<Rect> {
        self.frames
            .card(&slot.column, self.stack(&slot.column)?, slot.index)
    }

    /// The width of the board's cards, as its columns are drawn.
    fn card_width(&self) -> f32 {
        self.columns
            .iter()
            .find_map(|column| self.frames.in_column(&column.id, 0.0, 0.0))
            .map_or(CARD_WIDTH, |[_, _, width, _]| width)
    }

    /// Moves the claws on. `true` when the board looks different. `now` is Rune's clock, as `AppSpec::poll` has it.
    pub fn poll(&mut self, now: f64) -> bool {
        let mut flights = std::mem::take(&mut self.flights);
        let changed = flights.poll(now, |column, card, size| {
            let index = self
                .columns
                .iter()
                .find(|each| *each.id == *column)?
                .cards
                .iter()
                .position(|each| each.id == *card);
            let local = |rect| in_board(&self.frames, rect);
            let stack: Option<&Stack> = self.stack(column);
            let card = index.and_then(|index| self.frames.card(column, stack?, index));
            flight::landing(card.map(local), self.frames.column(column).map(local), size)
        });
        self.flights = flights;
        changed
    }

    /// Shows the claw with a card on its way to where the data has it, for snapshots: the card's top left at `origin` in
    /// the board's space.
    pub fn pose_flight(&mut self, card: &str, origin: [f32; 2], degrees: f32) {
        let Some(destination) = self.find(card).map(|slot| slot.column) else {
            return;
        };
        let Some(shown) = self.shown(card).cloned() else {
            return;
        };
        let relocation = Relocation {
            card: shown,
            source: None,
            following: Vec::new(),
            destination: Some(destination),
            from: None,
            width: self.card_width(),
        };
        self.flights
            .pose(Carried::posed(relocation, origin, degrees));
    }

    /// When [`poll`](Self::poll) next has something to do.
    pub fn next_due(&self) -> Option<f64> {
        self.flights.next_due()
    }

    /// Has Rune call the app's `poll` at [`next_due`](Self::next_due). Do this after each poll.
    pub fn arm(&self, tx: &mut Tx) {
        if let Some(due) = self.next_due() {
            tx.wake_at(due);
        }
    }

    /// The board goes off screen: every card is simply where it belongs, and nothing is being typed.
    pub fn leave_screen(&mut self) {
        self.flights.cancel();
        self.cancel_editing();
    }

    /// Shows a column as a narrow strip, or whole again.
    pub fn set_collapsed(&mut self, column: &str, collapsed: bool) {
        self.frames.set_collapsed(column, collapsed);
    }

    pub fn is_collapsed(&self, column: &str) -> bool {
        self.frames.is_collapsed(column)
    }
}

fn in_board(frames: &BoardFrames, [x, y, width, height]: Rect) -> Rect {
    let [left, top, ..] = frames.board.get();
    [x - left, y - top, width, height]
}
