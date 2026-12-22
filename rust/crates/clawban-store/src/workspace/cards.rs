//! The cards, kept board by board. A board's cards are shared between copies of the workspace until one of them
//! changes.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Index;

use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId};

use super::shared::Shared;

/// One board's cards, in the order they are stored.
#[derive(Clone, Debug)]
struct Shelf {
    board: BoardId,
    cards: Vec<Card>,
    /// For each card, its number among all cards. It only goes up from one to the next.
    numbers: Vec<u64>,
}

/// Every board's cards. All of them together have an order too, the one they are saved in: a new card is the last.
#[derive(Clone, Debug, Default)]
pub struct Cards {
    shelves: Vec<Shared<Shelf>>,
    next: u64,
}

/// Where a card is, until the cards change. Places are ordered as the cards are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    number: u64,
    shelf: usize,
    at: usize,
}

impl Cards {
    pub fn len(&self) -> usize {
        self.shelves.iter().map(|s| s.cards.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.shelves.iter().all(|s| s.cards.is_empty())
    }

    /// Every card with its place, board by board.
    pub fn placed(&self) -> impl Iterator<Item = (Place, &Card)> {
        self.shelves.iter().enumerate().flat_map(|(shelf, on)| {
            let numbered = on.numbers.iter().zip(&on.cards).enumerate();
            numbered.map(move |(at, (number, card))| {
                let number = *number;
                (Place { number, shelf, at }, card)
            })
        })
    }

    /// Every card in the order they are stored. For one board's, [`Cards::on`] is cheaper.
    pub fn iter(&self) -> std::vec::IntoIter<&Card> {
        let mut all: Vec<_> = self.placed().collect();
        // Each board's cards are in order already, which this sort makes use of.
        all.sort_by_key(|(place, _)| place.number);
        let cards: Vec<_> = all.into_iter().map(|(_, card)| card).collect();
        cards.into_iter()
    }

    /// A board's cards in the order they are stored, those being deleted too.
    pub fn on(&self, board: BoardId) -> &[Card] {
        let shelf = self.shelves.iter().find(|s| s.board == board);
        shelf.map_or(&[], |s| &s.cards)
    }

    fn find(&self, id: CardId) -> Option<(usize, usize)> {
        self.shelves.iter().enumerate().find_map(|(shelf, on)| {
            let at = on.cards.iter().position(|c| c.id == id)?;
            Some((shelf, at))
        })
    }

    pub fn get(&self, id: CardId) -> Option<&Card> {
        let (shelf, at) = self.find(id)?;
        Some(&self.shelves[shelf].cards[at])
    }

    /// Changes a card, which may take it to another board; it keeps its place among all cards. `None` when there is no
    /// such card. The rest of its board is copied along if someone else holds it, so ask only when there is something
    /// to change.
    pub fn edit<T>(&mut self, id: CardId, change: impl FnOnce(&mut Card) -> T) -> Option<T> {
        let (shelf, at) = self.find(id)?;
        let on = self.shelves[shelf].edit();
        let result = change(&mut on.cards[at]);
        if on.cards[at].board_id != on.board {
            let (card, number) = (on.cards.remove(at), on.numbers.remove(at));
            self.shelve(card, number);
            self.drop_empty();
        }
        Some(result)
    }

    /// Puts an edited card in the place of the old one. One that isn't there stays away.
    pub fn put(&mut self, card: Card) {
        if self.get(card.id).is_some_and(|old| *old != card) {
            self.edit(card.id, |old| *old = card);
        }
    }

    pub fn push(&mut self, card: Card) {
        let number = self.next;
        self.shelve(card, number);
        self.next += 1;
    }

    fn shelve(&mut self, card: Card, number: u64) {
        let board = card.board_id;
        let place = self.shelves.iter().position(|s| s.board == board);
        let place = place.unwrap_or_else(|| {
            let empty = Shelf {
                board,
                cards: Vec::new(),
                numbers: Vec::new(),
            };
            self.shelves.push(empty.into());
            self.shelves.len() - 1
        });
        let shelf = self.shelves[place].edit();
        let at = shelf.numbers.partition_point(|n| *n < number);
        shelf.cards.insert(at, card);
        shelf.numbers.insert(at, number);
    }

    fn drop_empty(&mut self) {
        self.shelves.retain(|s| !s.cards.is_empty());
    }

    pub fn remove(&mut self, id: CardId) {
        if let Some((shelf, at)) = self.find(id) {
            let on = self.shelves[shelf].edit();
            on.cards.remove(at);
            on.numbers.remove(at);
            self.drop_empty();
        }
    }

    pub fn remove_board(&mut self, board: BoardId) {
        self.shelves.retain(|s| s.board != board);
    }

    /// Lets `change` work on a list of the cards that `takes` picks: it may change them, drop some and add new ones.
    /// Boards whose cards come back as they were stay shared.
    pub fn edit_some<T>(
        &mut self,
        takes: impl Fn(&Card) -> bool,
        change: impl FnOnce(&mut Vec<Card>) -> T,
    ) -> T {
        let mut list: Vec<Card> = self.iter().filter(|c| takes(c)).cloned().collect();
        let mut gone: BTreeSet<_> = list.iter().map(|c| c.id).collect();
        let result = change(&mut list);
        for card in list {
            if gone.remove(&card.id) {
                self.put(card);
            } else {
                self.push(card);
            }
        }
        for id in gone {
            self.remove(id);
        }
        result
    }

    /// The boards whose cards aren't the very same in `old`, with the cards they had and have: what a comparison has to
    /// look at.
    pub fn changed_since<'a>(&'a self, old: &'a Self) -> Vec<(&'a [Card], &'a [Card])> {
        let was: BTreeMap<_, _> = old.shelves.iter().map(|s| (s.board, s)).collect();
        let now: BTreeMap<_, _> = self.shelves.iter().map(|s| (s.board, s)).collect();
        let boards: BTreeSet<_> = was.keys().chain(now.keys()).collect();
        let cards = |shelf: Option<&&'a Shared<Shelf>>| shelf.map_or(&[][..], |s| &s.cards);
        let changed = boards.into_iter().filter_map(|board| {
            let (was, now) = (was.get(board), now.get(board));
            let is_same = matches!((was, now), (Some(was), Some(now)) if was.is_same(now));
            (!is_same).then(|| (cards(was), cards(now)))
        });
        changed.collect()
    }
}

impl Index<Place> for Cards {
    type Output = Card;

    fn index(&self, place: Place) -> &Card {
        &self.shelves[place.shelf].cards[place.at]
    }
}

/// The same cards in the same order, however they came to be there.
impl PartialEq for Cards {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        let mut is_numbered_alike = true;
        for shelf in &self.shelves {
            let there = other.shelves.iter().find(|s| s.board == shelf.board);
            match there {
                Some(there) if there.is_same(shelf) => {}
                Some(there) if there.cards == shelf.cards => {
                    is_numbered_alike &= there.numbers == shelf.numbers;
                }
                _ => return false,
            }
        }
        // Each board has the same cards; what is left is how the boards' cards go between each other.
        is_numbered_alike || self.iter().map(|c| c.id).eq(other.iter().map(|c| c.id))
    }
}

impl From<Vec<Card>> for Cards {
    fn from(cards: Vec<Card>) -> Self {
        cards.into_iter().collect()
    }
}

impl FromIterator<Card> for Cards {
    fn from_iter<I: IntoIterator<Item = Card>>(cards: I) -> Self {
        let mut out = Self::default();
        out.extend(cards);
        out
    }
}

impl Extend<Card> for Cards {
    fn extend<I: IntoIterator<Item = Card>>(&mut self, cards: I) {
        cards.into_iter().for_each(|card| self.push(card));
    }
}

impl<'a> IntoIterator for &'a Cards {
    type Item = &'a Card;
    type IntoIter = std::vec::IntoIter<&'a Card>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
