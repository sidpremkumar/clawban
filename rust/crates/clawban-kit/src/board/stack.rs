//! Where the cards of one column sit, from their heights alone.
//!
//! Positions are in the column's content: 0 is the top of the first card, before scrolling. Nothing here asks which
//! cards are built, which is what lets a 2,000-card column find a drop position in a binary search.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::metrics::CARD_GAP;
use super::model::BoardCard;

#[derive(Clone, Debug, Default)]
pub(crate) struct Stack {
    cards: Rc<[BoardCard]>,
    /// The top of each card, then where the next one would go.
    tops: Rc<[f32]>,
    /// Changes when a card comes, goes, moves or grows, so that Rune scans a long column again only when it has
    /// changed itself, and not when any card on the board has.
    version: u64,
}

/// Unique across boards: another board shown in this one's place must not pass for it.
fn next_version() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The held card's old place in this column, for positions that leave it out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hole {
    pub index: usize,
}

impl Stack {
    pub fn new(cards: Rc<[BoardCard]>) -> Self {
        let mut top = 0.0;
        let mut tops = Vec::with_capacity(cards.len() + 1);
        tops.push(top);
        for card in &*cards {
            top += card.height + CARD_GAP;
            tops.push(top);
        }
        Self {
            cards,
            tops: tops.into(),
            version: next_version(),
        }
    }

    /// This column with new data: the same version if every card is where it was and as tall.
    pub fn updated(&self, cards: Rc<[BoardCard]>) -> Self {
        let same = |(a, b): (&BoardCard, &BoardCard)| a.id == b.id && a.height == b.height;
        let unchanged = Rc::ptr_eq(&self.cards, &cards)
            || self.cards.len() == cards.len() && self.cards.iter().zip(&*cards).all(same);
        if unchanged {
            return Self {
                cards,
                ..self.clone()
            };
        }
        Self::new(cards)
    }

    pub const fn version(&self) -> u64 {
        self.version
    }

    pub fn len(&self) -> usize {
        self.tops.len().saturating_sub(1)
    }

    /// A card's top and height.
    pub fn card(&self, index: usize) -> Option<(f32, f32)> {
        let (top, next) = (*self.tops.get(index)?, *self.tops.get(index + 1)?);
        Some((top, next - top - CARD_GAP))
    }

    /// The room `hole` and the gap under it take, 0 without one.
    fn pitch(&self, hole: Option<Hole>) -> f32 {
        hole.and_then(|hole| self.card(hole.index))
            .map_or(0.0, |(_, height)| height + CARD_GAP)
    }

    /// The height of every card and the gap under each, without the hole.
    pub fn height(&self, hole: Option<Hole>) -> f32 {
        self.tops.last().copied().unwrap_or(0.0) - self.pitch(hole)
    }

    /// How many cards sit in the column besides the hole.
    pub fn others(&self, hole: Option<Hole>) -> usize {
        self.len() - usize::from(hole.is_some_and(|hole| hole.index < self.len()))
    }

    /// Where a card dropped at `index` lands, counting the other cards only.
    pub fn slot_top(&self, index: usize, hole: Option<Hole>) -> f32 {
        let index = index.min(self.others(hole));
        match hole {
            Some(hole) if index > hole.index => self.tops[index + 1] - self.pitch(Some(hole)),
            _ => self.tops.get(index).copied().unwrap_or(0.0),
        }
    }

    /// The slot for a card whose middle is at `y`: under every other card whose middle is above it. Measured without
    /// the gap that is open now, so opening one never moves the answer.
    pub fn slot_at(&self, y: f32, hole: Option<Hole>) -> usize {
        let pitch = self.pitch(hole);
        let (mut low, mut high) = (0, self.others(hole));
        while low < high {
            let other = usize::midpoint(low, high);
            let after_hole = hole.is_some_and(|hole| other >= hole.index);
            let Some((top, height)) = self.card(other + usize::from(after_hole)) else {
                break;
            };
            let middle = top + height / 2.0 - if after_hole { pitch } else { 0.0 };
            if y > middle {
                low = other + 1
            } else {
                high = other
            }
        }
        low
    }

    /// How far the card at `index` slides to close the hole and open the gap.
    pub fn shift(index: usize, hole: Option<Hole>, gap: Option<usize>, pitch: f32) -> f32 {
        let after_hole = hole.is_some_and(|hole| index > hole.index);
        let other = index - usize::from(after_hole);
        let under_gap = gap.is_some_and(|gap| other >= gap);
        pitch * (f32::from(u8::from(under_gap)) - f32::from(u8::from(after_hole)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(heights: &[f32]) -> Stack {
        let cards: Vec<BoardCard> = heights
            .iter()
            .map(|height| BoardCard {
                id: "".into(),
                title: "".into(),
                height: *height,
            })
            .collect();
        Stack::new(cards.into())
    }

    #[test]
    fn a_slot_opens_under_every_card_whose_middle_is_above() {
        // Tops 0, 108, 166; middles 50, 133, 191.
        let stack = stack(&[100.0, 50.0, 50.0]);
        let at = |y| stack.slot_at(y, None);
        assert_eq!(
            [at(-20.0), at(50.0), at(51.0), at(134.0), at(999.0)],
            [0, 0, 1, 2, 3]
        );
        assert_eq!(stack.slot_top(1, None), 108.0);
        assert_eq!(stack.slot_top(9, None), 224.0, "past the end is the end");
    }

    #[test]
    fn the_held_card_takes_no_room_in_its_own_column() {
        let stack = stack(&[100.0, 50.0, 50.0]);
        let hole = Some(Hole { index: 0 });
        // Without the first card: tops 0, 58; middles 25, 83.
        assert_eq!(stack.others(hole), 2);
        assert_eq!(
            [
                stack.slot_at(20.0, hole),
                stack.slot_at(26.0, hole),
                stack.slot_at(84.0, hole)
            ],
            [0, 1, 2]
        );
        assert_eq!(
            [0, 1, 2].map(|i| stack.slot_top(i, hole)),
            [0.0, 58.0, 116.0]
        );
        assert_eq!(stack.height(hole), 116.0);
    }

    #[test]
    fn the_slot_agrees_with_a_card_by_card_scan() {
        let heights: Vec<f32> = (0..200).map(|i| 40.0 + (i * 37 % 90) as f32).collect();
        let stack = stack(&heights);
        for hole in [None, Some(0), Some(73), Some(199)].map(|i| i.map(|index| Hole { index })) {
            for y in (0..25_000).step_by(311) {
                let y = y as f32;
                let (mut top, mut slot) = (0.0, 0);
                for (i, height) in heights.iter().enumerate() {
                    if hole == Some(Hole { index: i }) {
                        continue;
                    }
                    slot += usize::from(y > top + height / 2.0);
                    top += height + CARD_GAP;
                }
                assert_eq!(stack.slot_at(y, hole), slot, "at {y} without {hole:?}");
            }
        }
    }

    #[test]
    fn cards_slide_to_where_the_drop_will_put_them() {
        let stack = stack(&[50.0; 4]);
        let hole = Some(Hole { index: 1 });
        let tops =
            |gap| [0, 2, 3].map(|i| stack.card(i).unwrap().0 + Stack::shift(i, hole, gap, 58.0));
        assert_eq!(tops(Some(1)), [0.0, 116.0, 174.0], "home: nothing moves");
        assert_eq!(tops(Some(3)), [0.0, 58.0, 116.0]);
        assert_eq!(tops(Some(0)), [58.0, 116.0, 174.0]);
        assert_eq!(
            tops(None),
            [0.0, 58.0, 116.0],
            "over another column: the hole closes"
        );
    }
}
