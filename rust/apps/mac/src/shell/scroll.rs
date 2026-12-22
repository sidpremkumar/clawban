//! How far each board is scrolled sideways, so it opens where it was left.
//!
//! The offsets are part of the engine's view state, which is written once a burst of changes is over.

use clawban_domain::ids::BoardId;
use clawban_engine::command::UiCommand;
use clawban_store::settings::ui_state::UiState;

/// `x` within what can be scrolled.
pub fn clamp(x: f64, content: f64, viewport: f64) -> f64 {
    if x.is_nan() {
        return 0.0;
    }
    x.clamp(0.0, (content - viewport).max(0.0))
}

/// Whether the columns are laid out far enough to scroll to `x`. Until then a restore would land short.
pub fn is_reachable(x: f64, content: f64, viewport: f64) -> bool {
    x <= (content - viewport).max(0.0) + 0.5
}

/// Where a board was left; 0 for one that was never scrolled, or whose saved value makes no sense.
pub fn offset(ui: &UiState, board: BoardId) -> f64 {
    let saved = ui.boards.scroll_x.get(&board).copied();
    saved.filter(|x| x.is_finite() && *x > 0.0).unwrap_or(0.0)
}

/// Remembers that a board is scrolled to `x`; `None` when that is known.
pub fn moved(ui: &UiState, board: BoardId, x: f64) -> Option<UiCommand> {
    let x = if x.is_finite() { x.max(0.0) } else { 0.0 };
    ((x - offset(ui, board)).abs() > f64::EPSILON).then_some(UiCommand::ScrollX { board, x })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use clawban_engine::services::{self, Config};

    use super::*;
    use crate::testing::{Demo, demo_engine};

    #[test]
    fn an_offset_stays_within_the_content() {
        assert_eq!(clamp(300.0, 2000.0, 800.0), 300.0);
        assert_eq!(clamp(5000.0, 2000.0, 800.0), 1200.0);
        assert_eq!(clamp(-20.0, 2000.0, 800.0), 0.0);
        assert_eq!(clamp(300.0, 500.0, 800.0), 0.0);
        assert_eq!(clamp(f64::NAN, 2000.0, 800.0), 0.0);
    }

    #[test]
    fn an_offset_is_reachable_once_the_content_is_wide_enough() {
        assert!(!is_reachable(900.0, 1000.0, 800.0));
        assert!(is_reachable(200.0, 1000.0, 800.0));
    }

    #[test]
    fn a_saved_offset_that_makes_no_sense_reads_as_none() {
        let [a, b, c] = [1, 2, 3].map(|n| BoardId::from_bytes([n; 16]));
        let mut ui = UiState::default();
        ui.boards.scroll_x = [(a, 420.5), (b, -3.0), (c, f64::NAN)].into();
        assert_eq!([a, b, c].map(|id| offset(&ui, id)), [420.5, 0.0, 0.0]);
        assert_eq!(moved(&ui, a, 420.5), None);
        assert_eq!(moved(&ui, b, -10.0), None);
        assert_eq!(
            moved(&ui, b, 8.0),
            Some(UiCommand::ScrollX { board: b, x: 8.0 })
        );
    }

    /// The view state as it is on disk, if it is.
    fn saved(demo: &Demo) -> Option<UiState> {
        let bytes = fs::read(demo.root.ui_state()).ok()?;
        Some(serde_json::from_slice(&bytes).unwrap())
    }

    fn scroll(demo: &Demo, board: BoardId, x: f64) {
        let command = moved(&demo.engine.ui_state(), board, x).unwrap();
        demo.engine.apply(command).unwrap();
    }

    #[test]
    fn an_offset_is_there_after_a_restart() {
        let demo = demo_engine();
        let board = demo.board("Trailhead");
        assert_eq!(offset(&demo.engine.ui_state(), board), 0.0);
        scroll(&demo, board, 640.0);
        assert_eq!(offset(&demo.engine.ui_state(), board), 640.0);
        demo.engine.save_now().unwrap();
        assert_eq!(offset(&saved(&demo).unwrap(), board), 640.0);
    }

    #[test]
    fn a_drag_is_saved_once_with_its_last_offset() {
        let demo = demo_engine();
        let board = demo.board("Trailhead");
        let running = services::start(&demo.engine, Config::default()).unwrap();
        for step in 1..=60 {
            scroll(&demo, board, f64::from(step) * 10.0);
        }
        assert!(saved(&demo).is_none(), "nothing is written while it moves");
        // Stopping writes what is left at once.
        running.stop();
        assert_eq!(offset(&saved(&demo).unwrap(), board), 600.0);
    }
}
