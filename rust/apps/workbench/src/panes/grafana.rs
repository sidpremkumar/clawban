//! Grafana data sources and queries.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub("grafana", "Grafana", &[("grafana", |w| w.open("grafana"))]);
