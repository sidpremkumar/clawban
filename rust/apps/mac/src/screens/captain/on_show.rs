//! Tells triage what the user looks at while a chat is on show: an item isn't notified about while the captain raises it
//! there.

use rune::{El, el};

use crate::shell::state::AppState;

/// Nothing to see. It is another element whenever what is on show changes, and then says so. The board does the same;
/// where the captain has the window to itself there is no board to do it.
pub fn teller(app: &AppState) -> El {
    el().key(format!("chat-on-show-{:?}", app.on_show()))
        .a11y_hidden()
        .on_mount(|app: &mut AppState, _| app.note_on_show())
        .on_unmount(|app: &mut AppState, _| app.note_on_show())
}
