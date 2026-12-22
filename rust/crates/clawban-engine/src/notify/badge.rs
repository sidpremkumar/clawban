//! The number on the app's icon and in the menu bar: what waits on the user.

use std::sync::{Mutex, PoisonError};

use crate::engine::Engine;
use crate::query::Seen;

/// Keeps the app's badge at what waits on the user.
#[derive(Default)]
pub struct Badge {
    shown: Mutex<Option<usize>>,
}

impl Badge {
    /// Counts again, and says so when it isn't the number that shows.
    pub fn update(&self, engine: &Engine) {
        let count = engine.view().waiting_count(Seen::at(engine.now())).total();
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if shown.replace(count) != Some(count) {
            engine.ports().notifier.set_badge(count);
        }
    }
}
