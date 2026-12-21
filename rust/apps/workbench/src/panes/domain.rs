//! The types and rules in `clawban-domain`.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("domain", "Domain", &[("domain", |w| w.open("domain"))]);
