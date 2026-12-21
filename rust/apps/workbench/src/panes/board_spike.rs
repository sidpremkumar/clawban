//! The board on Rune: columns, cards and dragging.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub(
    "board_spike",
    "Board spike",
    &[("board_spike", |w| w.open("board_spike"))],
);
