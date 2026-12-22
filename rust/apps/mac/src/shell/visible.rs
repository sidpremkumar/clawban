//! Whether the window can be seen. What only the window shows isn't read while it can't: covered by others, minimized,
//! closed, on another space, or on a display that sleeps. The engine doesn't know of it, so its monitor, notifications,
//! syncs and the MCP server go on.

use rune::Tx;

use super::state::AppState;
use crate::screens::diagnostics;

impl AppState {
    /// Tells everything that polls for the window. What was due while it couldn't be seen is done once, now that it can.
    pub fn show_window(&mut self, is_visible: bool, tx: &mut Tx) {
        if self.is_visible == is_visible {
            return;
        }
        self.is_visible = is_visible;
        if let Some(chats) = self.chats() {
            chats.show(is_visible);
        }
        diagnostics::show(self, is_visible);
        if is_visible {
            self.integrations_shown();
            self.reviews_shown(tx);
        }
    }
}
