//! The data folder: loading, saving and importing.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("store", "Store", &[("store", |w| w.open("store"))]);
