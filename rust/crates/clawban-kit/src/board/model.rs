//! The board's plain inputs, and what a finished move does to them.

use std::rc::Rc;

use rune::Color;

use super::face::CardPress;
use crate::theme::ThemeColor;

/// A card's or column's id. Any string; unique on the board.
pub type Id = Rc<str>;

/// One card, as the board needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardCard {
    pub id: Id,
    pub title: Rc<str>,
    /// Its height in points. The board lays cards out and finds drop positions from these, so a card that isn't
    /// built (it is scrolled out of a long column) still has a place.
    pub height: f32,
}

/// One column and its cards, top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardColumn {
    pub id: Id,
    pub title: Rc<str>,
    pub color: Color,
    pub cards: Rc<[BoardCard]>,
}

/// A place in a column. While a card is held, `index` counts the other cards only, so it is also the index the card
/// has once it lands there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub column: Id,
    pub index: usize,
}

impl Slot {
    pub fn new(column: impl Into<Id>, index: usize) -> Self {
        Self {
            column: column.into(),
            index,
        }
    }
}

/// A card the user moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardMove {
    pub card: Id,
    pub from: Slot,
    pub to: Slot,
}

/// A column in hand. The app hears the drag and says where the column is; the board makes room for it.
#[derive(Clone, Debug, PartialEq)]
pub struct MovingColumn {
    pub column: Id,
    /// Where the gap is open, counting the other columns only: also the index the column has once it lands there.
    pub gap: usize,
    /// The column's left edge in the board's space, which it follows at once.
    pub left: f32,
    /// It was let go of: it springs into the gap, whatever `left` says.
    pub landing: bool,
}

/// How a column looks, besides its name and colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColumnLook {
    /// Cards that arrive here are done: its dot throws a spark for each.
    pub done: bool,
    /// Washes the column and its cards in this colour ("Color by status").
    pub tint: Option<ThemeColor>,
    /// Its name is the user's to change. A Linear board's names come from Linear.
    pub renames: bool,
    /// Offers to import cards from Linear.
    pub imports: bool,
}

/// A control in a column's header or foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnPress {
    /// The dot: its colour. The button's key is `"{column}-color"`, for a popover to stand under.
    Color,
    /// The plus: what to put in the column. The button's key is `"{column}-add"`.
    Add,
    Import,
    /// The board shows it already.
    Collapse(bool),
}

/// What someone did on a board besides moving a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    Card {
        card: Id,
        press: CardPress,
    },
    CardNamed {
        card: Id,
        title: String,
    },
    Column {
        column: Id,
        press: ColumnPress,
    },
    ColumnNamed {
        column: Id,
        name: String,
    },
    /// A new card's title, typed at the end of the column.
    CardAdded {
        column: Id,
        title: String,
    },
}

/// Moves the card. Returns `false`, changing nothing, when the card isn't at `from` or the target column is gone.
pub fn apply_move(columns: &mut [BoardColumn], mv: &CardMove) -> bool {
    let find = |id: &Id| columns.iter().position(|column| column.id == *id);
    let (Some(from), Some(to)) = (find(&mv.from.column), find(&mv.to.column)) else {
        return false;
    };
    let mut cards = columns[from].cards.to_vec();
    if cards.get(mv.from.index).map(|card| &card.id) != Some(&mv.card) {
        return false;
    }
    let card = cards.remove(mv.from.index);
    if from != to {
        columns[from].cards = cards.into();
        cards = columns[to].cards.to_vec();
    }
    cards.insert(mv.to.index.min(cards.len()), card);
    columns[to].cards = cards.into();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Vec<BoardColumn> {
        let column = |id: &str, cards: &[&str]| BoardColumn {
            id: id.into(),
            title: id.into(),
            color: Color::WHITE,
            cards: cards
                .iter()
                .map(|id| BoardCard {
                    id: (*id).into(),
                    title: (*id).into(),
                    height: 50.0,
                })
                .collect(),
        };
        vec![column("a", &["1", "2", "3"]), column("b", &[])]
    }

    fn ids(column: &BoardColumn) -> Vec<&str> {
        column.cards.iter().map(|card| &*card.id).collect()
    }

    fn mv(card: &str, from: (&str, usize), to: (&str, usize)) -> CardMove {
        CardMove {
            card: card.into(),
            from: Slot::new(from.0, from.1),
            to: Slot::new(to.0, to.1),
        }
    }

    #[test]
    fn moves_within_a_column_and_into_an_empty_one() {
        let mut columns = board();
        assert!(apply_move(&mut columns, &mv("1", ("a", 0), ("a", 2))));
        assert_eq!(ids(&columns[0]), ["2", "3", "1"]);
        assert!(apply_move(&mut columns, &mv("3", ("a", 1), ("b", 0))));
        assert_eq!(
            (ids(&columns[0]), ids(&columns[1])),
            (vec!["2", "1"], vec!["3"])
        );
    }

    #[test]
    fn a_stale_move_changes_nothing() {
        let mut columns = board();
        assert!(!apply_move(&mut columns, &mv("2", ("a", 0), ("b", 0))));
        assert!(!apply_move(&mut columns, &mv("1", ("a", 0), ("gone", 0))));
        assert_eq!(columns, board());
    }
}
