//! Pull requests, checks and labels.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("github", "GitHub", &[("github", |w| w.open("github"))]);
