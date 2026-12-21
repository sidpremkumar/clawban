//! T3 Code's server, threads and database.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("t3", "T3 Code", &[("t3", |w| w.open("t3"))]);
