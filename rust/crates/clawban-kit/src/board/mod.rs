//! The board view: columns side by side, cards dragged within and across them, long columns virtualised.
//!
//! The kit owns the interaction, not the data. An app keeps a [`BoardState`] in its own state, gives it plain
//! [`BoardColumn`]s, and shows it with [`Board`]; a finished move comes back as a [`CardMove`].
//!
//! - `model`: the plain inputs, and applying a move to them.
//! - `stack`: where the cards of one column sit, from their heights alone.
//! - `frames`: where the board and its columns are on screen.
//! - `drag`: the drag as a state machine.
//! - `swing`: how far a carried card leans.
//! - `state`: ties those together for the view's handlers; `editing`: what is being typed; `updates`: new data.
//! - `view`, `column`, `floating`: the elements; `moving`: columns that make room for one in hand.
//! - `face`, `pr`: what a card says, as plain values; `height`: how tall that makes it; `card_view`: drawing it.
//! - `next_bar`, `health_pills`: what stands over the board, as plain values and elements.
//! - `claw`, `dent`: the claw that holds a carried card.
//! - `flight`: a card carried by the app instead of a hand, as a state machine; `flights` runs them.
//!
//! rust/docs/spikes/board-drag.md says why this isn't Rune's `SortableList`; `sortable_probe` holds the evidence.

mod card_view;
pub(crate) mod claw;
mod column;
mod dent;
mod drag;
mod editing;
mod face;
mod flight;
mod flights;
mod floating;
mod frames;
mod health_pills;
mod height;
mod model;
mod moving;
mod next_bar;
mod pr;
mod stack;
mod state;
mod swing;
mod updates;
mod view;

#[cfg(test)]
mod card_tests;
#[cfg(test)]
mod column_tests;
#[cfg(test)]
mod moving_tests;
#[cfg(test)]
mod sortable_probe;
#[cfg(test)]
mod touch_tests;
#[cfg(test)]
mod view_tests;

pub use card_view::CardView;
pub use claw::{
    GRIP as CLAW_GRIP, Grip, PIVOT_ABOVE as CLAW_PIVOT, agent_claw, card_in_claw, carrying_claw,
    dent_shade,
};
pub use dent::surface as dented;
pub use drag::{Announcement, DragEffect, DragEvent, DragState, Held, step};
pub use face::{
    AgentActions, AgentApp, Assignee, CardAction, CardFace, CardMeta, CardPress, CardStatus, Due,
    Issue, ParentLink, Priority, StuckLoop, Subtasks, Sync,
};
pub use frames::{BoardFrames, Rect};
pub use health_pills::{
    ContextPressure, Digest, Obligation, ObligationKind, Obligations, ObligationsPress,
    PressureLevel, PressurePress, Recycling,
};
pub use height::{card_height, card_width, column_width};
pub use metrics::CARD_INSET;
pub use model::{
    BoardCard, BoardColumn, BoardEvent, CardMove, ColumnLook, ColumnPress, Id, MovingColumn, Slot,
    apply_move,
};
pub use next_bar::{LinearNote, MissionFilter, NextBar, NextBarTier, NextPress, WaitingCard};
pub use pr::{CardPr, PrSignal, PrState, pr_label};
pub use state::BoardState;
pub use view::Board;

/// The sizes of today's Swift board (`BoardView.swift`, `BoardCanvas.swift`), in points.
pub(crate) mod metrics {
    pub const COLUMN_WIDTH: f32 = 292.0;
    pub const COLUMN_GAP: f32 = 10.0;
    /// Between a column's side and its cards.
    pub const CARD_INSET: f32 = 8.0;
    pub const CARD_WIDTH: f32 = COLUMN_WIDTH - 2.0 * CARD_INSET;
    pub const CARD_GAP: f32 = 8.0;
    /// Room above the first card and under the last, inside the scroll view.
    pub const LIST_TOP: f32 = 4.0;
    pub const LIST_BOTTOM: f32 = 10.0;
}
