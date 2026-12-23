//! The number on the app's icon: what waits on the Bridge, unless the user doesn't want it there.

use std::sync::{Mutex, PoisonError};

use crate::engine::Engine;
use crate::query::Seen;

/// Keeps the app's badge at what the Bridge lists.
#[derive(Default)]
pub struct Badge {
    shown: Mutex<Option<usize>>,
}

impl Badge {
    /// Counts again, and says so when it isn't the number that shows.
    pub fn update(&self, engine: &Engine) {
        // Held while counting, so that the newest count is the one that stays.
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        let count = if engine.settings().app.dock_badge {
            engine.view().bridge(Seen::at(engine.now())).len()
        } else {
            0
        };
        if shown.replace(count) != Some(count) {
            engine.ports().notifier.set_badge(count);
        }
    }
}
