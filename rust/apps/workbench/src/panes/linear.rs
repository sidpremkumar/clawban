//! Linear sign-in, issues and projects.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("linear", "Linear", &[("linear", |w| w.open("linear"))]);
