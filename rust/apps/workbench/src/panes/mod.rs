//! The panes, in sidebar order. Every wave A pane is registered already: fill in its file, not this one.

mod about;
mod board_spike;
mod domain;
mod github;
mod grafana;
mod kit;
mod linear;
mod missions;
mod rex;
mod store;
mod t3;
mod webview_spike;

use rune::Tx;

use crate::pane::{Pane, Workbench};

/// Moves on what the panes animate or load by themselves. Returns whether anything changed.
pub fn poll(w: &mut Workbench, now: f64, tx: &mut Tx) -> bool {
    let kit = kit::poll(w, now, tx);
    board_spike::poll(w, now, tx) || kit
}

pub static ALL: &[Pane] = &[
    about::PANE,
    kit::PANE,
    board_spike::PANE,
    webview_spike::PANE,
    domain::PANE,
    missions::PANE,
    store::PANE,
    github::PANE,
    t3::PANE,
    linear::PANE,
    grafana::PANE,
    rex::PANE,
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_pane_opens_by_a_scene_of_its_own_name() {
        for pane in ALL {
            assert_eq!(
                pane.scenes.first().map(|scene| scene.0),
                Some(pane.id),
                "{}'s first scene",
                pane.id
            );
        }
    }

    #[test]
    fn scene_names_are_unique() {
        let mut seen = HashSet::new();
        for (name, _) in ALL.iter().flat_map(|pane| pane.scenes) {
            assert!(seen.insert(name), "two panes have a scene called `{name}`");
        }
    }
}
