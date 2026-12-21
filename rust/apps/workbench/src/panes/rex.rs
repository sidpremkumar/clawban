//! Rex sessions, panes and hook state.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("rex", "Rex", &[("rex", |w| w.open("rex"))]);
