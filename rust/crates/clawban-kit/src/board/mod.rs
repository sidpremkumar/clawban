//! The board view: columns side by side, cards dragged within and across them, long columns virtualised.
//!
//! The kit owns the interaction, not the data. An app keeps a [`BoardState`] in its own state, gives it plain
//! [`BoardColumn`]s, and shows it with [`Board`]; a finished move comes back as a [`CardMove`].
//!
//! - `model`: the plain inputs, and applying a move to them.
//! - `stack`: where the cards of one column sit, from their heights alone.
//! - `frames`: where the board and its columns are on screen.
//! - `drag`: the drag as a state machine.
//! - `swing`: how far a carried card leans, and how fast an edge scrolls.
//! - `state`: ties those together for the view's handlers.
//! - `view`: the elements.
//!
//! rust/docs/spikes/board-drag.md says why this isn't Rune's `SortableList`; `sortable_probe` holds the evidence.

mod drag;
mod frames;
mod model;
mod stack;
mod state;
mod swing;
mod view;

#[cfg(test)]
mod sortable_probe;
#[cfg(test)]
mod view_tests;

pub use drag::{Announcement, DragEffect, DragEvent, DragState, Held, step};
pub use frames::{BoardFrames, Rect};
pub use model::{BoardCard, BoardColumn, CardMove, Id, Slot, apply_move};
pub use state::BoardState;
pub use view::Board;

/// The sizes of today's Swift board (`BoardView.swift`, `BoardCanvas.swift`), in points.
pub(crate) mod metrics {
    pub const COLUMN_WIDTH: f32 = 292.0;
    pub const COLUMN_GAP: f32 = 10.0;
    pub const CARD_INSET: f32 = 8.0;
    pub const CARD_WIDTH: f32 = COLUMN_WIDTH - 2.0 * CARD_INSET;
    pub const CARD_GAP: f32 = 8.0;
    /// Room above the first card and under the last, inside the scroll view.
    pub const LIST_TOP: f32 = 4.0;
    pub const LIST_BOTTOM: f32 = 10.0;
}
