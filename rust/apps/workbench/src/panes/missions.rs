//! Mission phases, stages and plans.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub(
    "missions",
    "Missions",
    &[("missions", |w| w.open("missions"))],
);
